#!/usr/bin/env python3
"""Checks for the MCP and HTTP variants and the sign-in wait, with a stand-in engine.

No browser, no shop and no database: python tests/plugin/test_surfaces.py
"""

from __future__ import annotations

import asyncio
import contextlib
import http.client
import importlib.util
import io
import json
import os
import sys
import threading
import unittest
from http.server import ThreadingHTTPServer
from pathlib import Path
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]


def load(name: str, relative: str):
    spec = importlib.util.spec_from_file_location(name, ROOT / relative)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


MCP = load("deal_hunter_mcp", "variants/mcp/deal_hunter_mcp.py")
HTTP = load("deal_hunter_http", "variants/http/deal_hunter_http.py")
BRIDGE = HTTP.BRIDGE_MODULE
TOKEN = "t" * 32


class Mcp(unittest.TestCase):
    def serve(self, *requests, env=None):
        calls = []

        def run(tool, arguments, engine_dir, overrides=None):
            print("engine table on stdout")
            calls.append((tool, arguments, overrides))
            return {"title": "Kúpeľňa"}

        lines = "".join((r if isinstance(r, str) else json.dumps(r)) + "\n" for r in requests)
        out = io.StringIO()
        with mock.patch.object(MCP, "load_bridge", lambda: BRIDGE), mock.patch.object(BRIDGE, "run", run), \
                mock.patch.object(sys, "stdin", io.StringIO(lines)), mock.patch.dict(os.environ, env or {}), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = MCP.main([])
        return code, [json.loads(line) for line in out.getvalue().splitlines()], calls

    def test_engine_output_stays_out_of_the_protocol(self):
        _, answers, calls = self.serve(
            {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
             "params": {"name": "deals_status", "arguments": {}}},
            env={"DEAL_HUNTER_OVERRIDES": '{"country": "CZ"}'})
        self.assertEqual(len(answers), 1)
        self.assertIn("Kúpeľňa", answers[0]["result"]["content"][0]["text"])
        self.assertEqual(calls, [("status", {}, {"country": "CZ"})])

    def test_notifications_get_no_reply_and_bad_lines_do_not_stop_the_server(self):
        _, answers, _ = self.serve(
            {"jsonrpc": "2.0", "method": "notifications/cancelled"}, "[]", "{broken",
            {"jsonrpc": "2.0", "id": 7, "method": "initialize"})
        self.assertEqual([a.get("error", {}).get("code") for a in answers], [-32600, -32700, None])
        manifest = json.loads((ROOT / "plugin/ghost.json").read_text(encoding="utf-8"))
        self.assertEqual(answers[2]["result"]["serverInfo"]["version"], manifest["version"])

    def test_unusable_overrides_are_reported(self):
        self.assertEqual(self.serve(env={"DEAL_HUNTER_OVERRIDES": "[1]"})[0], 2)


class Http(unittest.TestCase):
    def setUp(self):
        self.active = self.peak = 0

        def run(tool, arguments, engine_dir, overrides=None):
            self.active += 1
            self.peak = max(self.peak, self.active)
            threading.Event().wait(0.05)
            self.active -= 1
            return {"tool": tool}

        for patch in (mock.patch.object(BRIDGE, "run", run), mock.patch.object(HTTP.Handler, "token", TOKEN),
                      mock.patch.object(HTTP.Handler, "public_url", "https://deals.example"),
                      mock.patch.object(HTTP.Handler, "log_message", lambda *a: None)):
            patch.start()
            self.addCleanup(patch.stop)
        self.server = ThreadingHTTPServer(("127.0.0.1", 0), HTTP.Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)

    def ask(self, method, path, body=None, **headers):
        connection = http.client.HTTPConnection("127.0.0.1", self.server.server_address[1], timeout=10)
        self.addCleanup(connection.close)
        connection.request(method, path, body, {k.replace("_", "-"): v for k, v in headers.items()})
        response = connection.getresponse()
        return response, json.loads(response.read())

    def call(self, body="{}", **headers):
        return self.ask("POST", "/tools/deals_status", body, **{"Authorization": f"Bearer {TOKEN}", **headers})

    def test_token_and_body_limits(self):
        refused, _ = self.call(Authorization="Bearer wrong")
        self.assertEqual((refused.status, refused.will_close), (401, True))
        self.assertEqual(self.call()[0].status, 200)
        self.assertEqual(self.call(Content_Length=str(HTTP.MAX_BODY_BYTES + 1))[0].status, 413)
        self.assertEqual(self.call(Content_Length="-1")[0].status, 411)

    def test_paths_cannot_be_overridden_remotely(self):
        response, _ = self.call(X_Deal_Hunter_Overrides='{"output_dir": "C:/private"}')
        self.assertEqual(response.status, 403)
        self.assertEqual(self.call('{"cdp_endpoint": "http://10.0.0.1"}')[0].status, 403)
        self.assertEqual(self.call(X_Deal_Hunter_Overrides="[1]")[0].status, 400)

    def test_calls_never_overlap(self):
        threads = [threading.Thread(target=self.call) for _ in range(4)]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        self.assertEqual(self.peak, 1)

    def test_public_documents(self):
        self.assertEqual(self.ask("GET", "/openapi.json")[1]["servers"], [{"url": "https://deals.example"}])
        self.assertNotIn("engine", self.ask("GET", "/health")[1])


class SignIn(unittest.TestCase):
    def test_wait_reports_progress_and_keeps_cookies_when_the_window_closes(self):
        class Context:
            pages = ["page"]
            reads = 0

            async def cookies(self):
                self.reads += 1
                if self.reads == 3:
                    raise RuntimeError("browser closed")
                return [{"name": str(self.reads)}]

        with self.assertLogs(BRIDGE.logger, "INFO") as log:
            cookies = asyncio.run(BRIDGE._wait_for_sign_in(Context(), "ebay", 10, step=0.01))
        self.assertEqual(cookies, [{"name": "2"}])
        self.assertEqual(len(log.output), 2)


if __name__ == "__main__":
    unittest.main()

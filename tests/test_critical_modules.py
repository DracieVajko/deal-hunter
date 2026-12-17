"""Tests for previously untested core modules."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

from src.config.models import LocalCoordinationConfig, WebsiteConfig
from src.llm.model_monitor import LocalModelMonitor


def _load_script(name: str):
    path = Path(__file__).resolve().parents[1] / "scripts" / f"{name}.py"
    spec = importlib.util.spec_from_file_location(f"test_scripts_{name}", path)
    module = importlib.util.module_from_spec(spec)
    assert spec and spec.loader
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


# ---------------------------------------------------------------------------
# model_monitor
# ---------------------------------------------------------------------------


def test_monitor_status_reports_config_and_models():
    cfg = LocalCoordinationConfig(policy="wait", max_concurrent_models=2)
    monitor = LocalModelMonitor(cfg)
    monitor._loaded_ours.add("qwen3")
    monitor._count_loaded = lambda: 1
    status = monitor.status()
    assert status["our_models"] == ["qwen3"]
    assert status["loaded_count"] == 1
    assert status["config"]["max_concurrent_models"] == 2


@pytest.mark.asyncio
async def test_monitor_acquire_respects_disabled_and_never():
    disabled = LocalCoordinationConfig(enabled=False)
    assert await LocalModelMonitor(disabled).acquire("m") == (False, "monitor disabled")
    never = LocalCoordinationConfig(policy="never")
    assert await LocalModelMonitor(never).acquire("m") == (False, "monitor policy 'never'")


@pytest.mark.asyncio
async def test_monitor_acquire_returns_when_already_loaded():
    monitor = LocalModelMonitor(LocalCoordinationConfig(policy="wait"))
    monitor._is_our_model_loaded = lambda model, backend: True
    ok, reason = await monitor.acquire("qwen")
    assert ok is True
    assert reason == "already loaded"
    assert "qwen" in monitor._loaded_ours


@pytest.mark.asyncio
async def test_monitor_acquire_force_loads_and_tracks_model():
    monitor = LocalModelMonitor(LocalCoordinationConfig(policy="force"))

    async def fake_load(model, backend):
        assert (model, backend) == ("qwen", "lmstudio")
        return True

    monitor._load = fake_load
    ok, reason = await monitor.acquire("qwen")
    assert (ok, reason) == (True, "policy 'force'")
    assert "qwen" in monitor._loaded_ours


@pytest.mark.asyncio
async def test_monitor_acquire_times_out_when_slot_is_full():
    cfg = LocalCoordinationConfig(policy="wait", wait_timeout_seconds=0)
    monitor = LocalModelMonitor(cfg)
    monitor._is_our_model_loaded = lambda model, backend: False
    monitor._count_loaded = lambda: cfg.max_concurrent_models
    ok, reason = await monitor.acquire("qwen")
    assert ok is False
    assert "wait timeout" in reason


@pytest.mark.asyncio
async def test_monitor_load_llamacpp_needs_no_management():
    monitor = LocalModelMonitor(LocalCoordinationConfig(policy="force"))
    assert await monitor._load("m", "llamacpp") is True


@pytest.mark.asyncio
async def test_monitor_release_skips_unmanaged_and_discards_loaded():
    no_unload = LocalModelMonitor(LocalCoordinationConfig(unload_after_job=False))
    no_unload._loaded_ours.add("m")
    await no_unload.release("m", "llamacpp")
    assert "m" in no_unload._loaded_ours

    monitor = LocalModelMonitor(LocalCoordinationConfig(unload_after_job=True))
    monitor._loaded_ours.add("m")
    await monitor.release("m", "llamacpp")
    assert "m" not in monitor._loaded_ours


@pytest.mark.asyncio
async def test_monitor_preload_requires_flag_and_tracks_model():
    monitor = LocalModelMonitor(LocalCoordinationConfig(preload=False))
    assert await monitor.preload("m") is False

    monitor = LocalModelMonitor(LocalCoordinationConfig(preload=True))

    async def fake_load(model, backend):
        return True

    monitor._load = fake_load
    assert await monitor.preload("qwen") is True
    assert "qwen" in monitor._loaded_ours


# ---------------------------------------------------------------------------
# scripts/map_site.py
# ---------------------------------------------------------------------------


def test_map_site_selector_prefers_stable_attributes():
    map_site = _load_script("map_site")

    class FakeElement:
        def evaluate(self, expr):
            return "button"

        def get_attribute(self, name):
            return {"id": "search-btn", "class": "btn primary"}.get(name)

        def inner_text(self):
            return "Hľadať"

    assert map_site._selector(FakeElement()) == (
        'button | id="search-btn" | class="btn primary" | text="Hľadať"'
    )


def test_map_site_show_prints_recorded_events(tmp_path, capsys):
    map_site = _load_script("map_site")
    path = tmp_path / "flow.json"
    path.write_text(json.dumps({
        "url": "https://example.test",
        "recorded_at": "2026-01-01T00:00:00",
        "events": [
            {"type": "goto", "url": "https://example.test/search"},
            {"type": "click", "selector": "button | id=x"},
            {"type": "fill", "selector": "input | id=q", "value": "pc"},
            {"type": "request", "method": "GET", "url": "https://example.test/api"},
            {"type": "snapshot", "key": "01_home", "title": "Home"},
        ],
        "snapshots": {"01_home": "<html></html>"},
    }), encoding="utf-8")
    map_site.show(path)
    out = capsys.readouterr().out
    assert "events     : 5" in out
    assert "GOTO" in out and "CLICK" in out and "REQUEST" in out
    assert "value='pc'" in out


def test_map_site_html_dump_writes_snapshot_and_lists_labels(tmp_path, capsys):
    map_site = _load_script("map_site")
    path = tmp_path / "flow.json"
    path.write_text(json.dumps({
        "url": "https://example.test",
        "recorded_at": "2026-01-01T00:00:00",
        "events": [],
        "snapshots": {"01_home": "<html>home</html>", "02_results": "<html>res</html>"},
    }), encoding="utf-8")
    map_site.html_dump(path, "results")
    written = tmp_path / "flow_02_results.html"
    assert written.read_text(encoding="utf-8") == "<html>res</html>"
    map_site.html_dump(path, "missing")
    assert "available snapshots" in capsys.readouterr().out


def test_map_site_html_dump_missing_file_raises(tmp_path):
    map_site = _load_script("map_site")
    with pytest.raises(SystemExit):
        map_site.html_dump(tmp_path / "nope.json")


def test_map_site_replay_counts_steps_and_failures(tmp_path, monkeypatch, capsys):
    map_site = _load_script("map_site")
    calls = []

    class FakePage:
        def goto(self, url, **kwargs):
            calls.append(("goto", url))

        def fill(self, selector, value, timeout=0):
            calls.append(("fill", selector, value))

        def click(self, selector, timeout=0):
            calls.append(("click", selector))
            if selector == ".bad":
                raise RuntimeError("not clickable")

        def query_selector(self, selector):
            return None

    class FakeContext:
        pages = [FakePage()]

        def close(self):
            calls.append("closed")

    class FakePlaywright:
        class chromium:
            @staticmethod
            def launch_persistent_context(**kwargs):
                return FakeContext()

        def __enter__(self):
            return self

        def __exit__(self, *exc):
            return False

    monkeypatch.setattr(map_site, "sync_playwright", lambda: FakePlaywright())
    path = tmp_path / "flow.json"
    path.write_text(json.dumps({
        "url": "https://example.test",
        "recorded_at": "2026-01-01T00:00:00",
        "events": [
            {"type": "goto", "url": "https://example.test"},
            {"type": "fill", "selector": "input | id=q", "value": "pc"},
            {"type": "click", "selector": ".bad"},
            {"type": "request", "method": "GET", "url": "https://example.test/x"},
        ],
        "snapshots": {},
    }), encoding="utf-8")
    failed = map_site.replay(path)
    assert failed == 1
    out = capsys.readouterr().out
    assert "replayed 2 steps, 1 failed" in out
    assert ("fill", "input", "pc") in calls
    assert "closed" in calls


# ---------------------------------------------------------------------------
# scripts/_setup_helper.py
# ---------------------------------------------------------------------------


def test_setup_helper_python_version_reports(monkeypatch, capsys):
    helper = _load_script("_setup_helper")
    helper.python_version()
    assert "found" in capsys.readouterr().out


def test_setup_helper_set_browser_updates_and_inserts(tmp_path, monkeypatch, capsys):
    helper = _load_script("_setup_helper")
    config = tmp_path / "config.yaml"
    monkeypatch.setattr(helper, "CONFIG", config)

    assert helper.set_browser("brave") == 1
    assert "not found" in capsys.readouterr().out

    config.write_text("search:\n  max_sites: 0\n", encoding="utf-8")
    assert helper.set_browser("brave") == 0
    text = config.read_text(encoding="utf-8")
    assert "browser:" in text
    assert 'browser_id: "brave"' in text

    assert helper.set_browser("chrome") == 0
    text = config.read_text(encoding="utf-8")
    assert 'browser_id: "chrome"' in text
    assert text.count("browser_id:") == 1


def test_setup_helper_list_browsers_with_none_found(monkeypatch, capsys):
    helper = _load_script("_setup_helper")
    monkeypatch.setattr("src.browser.browsers.detect_all", lambda: [])
    helper.list_browsers()
    assert "none - Playwright's bundled Chromium will be used" in capsys.readouterr().out


def test_setup_helper_doctor_hint_lists_enabled_sites(monkeypatch, capsys):
    helper = _load_script("_setup_helper")
    sites = [
        WebsiteConfig(name="alza", base_url="https://www.alza.sk", enabled=True, adapter_class="alza"),
        WebsiteConfig(name="bazos", base_url="https://www.bazos.sk", enabled=False, adapter_class="bazos"),
    ]
    monkeypatch.setattr(helper, "_config_websites", lambda: sites)
    helper.doctor_hint()
    out = capsys.readouterr().out
    assert "alza" in out and "adapter=alza" in out
    assert "bazos" not in out.split("adapters available")[0]


# ---------------------------------------------------------------------------
# scripts/llm_bench.py validation helpers
# ---------------------------------------------------------------------------


def test_llm_bench_validate_extract_accepts_matching_payload():
    bench = _load_script("llm_bench")
    payload = {
        "min_price": 100.0,
        "max_price": 500.0,
        "condition": "new",
        "category": "electronics",
        "brand": "Lenovo",
        "location": "Bratislava",
        "extras": {"ram_gb": "32"},
    }
    reasons = bench.validate_extract(payload, {
        "condition": "new",
        "category": ["electronics", "appliances"],
        "brand": "lenovo",
        "location": "bratislava",
        "min_price": 100,
        "max_price": 500,
        "extras_contains": ["ram"],
    })
    assert reasons == []


def test_llm_bench_validate_extract_flags_bad_types_and_hallucinations():
    bench = _load_script("llm_bench")
    reasons = bench.validate_extract(
        {"min_price": "cheap", "max_price": 240, "extras": []},
        {"min_price_null": True, "forbidden_max_price": [240]},
    )
    text = "\n".join(reasons)
    assert "min_price is not numeric" in text
    assert "hallucinated min_price" in text
    assert "max_price took a non-price number" in text
    assert "extras is not an object" in text
    assert bench.validate_extract(["not", "dict"], {})[0].startswith("not a dict")


def test_llm_bench_classify_judge_and_query_validators():
    bench = _load_script("llm_bench")
    assert bench.validate_classify(
        {"c1": {"kind": "promo", "confidence": 0.9}},
        {"c1": {"kind": "promo", "confidence": 0.9}},
    ) == []
    bad = bench.validate_classify({"c1": {"kind": "regular"}}, {"c1": {"kind": "promo"}, "c2": {"kind": "promo"}})
    assert "c2 missing" in " ".join(bad) or "missing card c2" in " ".join(bad)

    assert bench.validate_judge({"keep": ["u1"]}, {"u1"}) == []
    judge_bad = bench.validate_judge({"keep": ["u2"]}, {"u1"})
    assert any("missing KEEP" in r for r in judge_bad)
    assert any("unexpected KEEP" in r for r in judge_bad)

    assert bench.validate_query("Lenovo laptop 32GB", ["lenovo"], max_words=5) == []
    assert any("too many words" in r for r in bench.validate_query("a b c d e f g", ["a"]))
    assert bench.validate_translate("gebrauchtes Fahrrad", "použité bicykel", [], ["fahrrad"]) == []


def test_llm_bench_rank_and_summary_helpers():
    bench = _load_script("llm_bench")
    deals = [SimpleNamespace(url="u1"), SimpleNamespace(url="u2")]
    assert bench.validate_rank(list(deals), deals, expected_top="u1") == []
    reasons = bench.validate_rank([deals[1], deals[0]], deals, expected_top="u1")
    assert any("top deal" in r for r in reasons)
    assert any("not a list" in r for r in bench.validate_rank("u1", deals, expected_top="u1"))

    results = [
        {"model": "m", "id": "a", "job": "judge", "passed": True, "elapsed": 1.0, "reasons": []},
        {"model": "m", "id": "b", "job": "judge", "passed": False, "elapsed": 3.0, "reasons": ["bad"]},
    ]
    summary = bench.summarize(results)
    assert "| m | 2 | 1/2 |" in summary
    assert "| judge | 1/2 |" in summary

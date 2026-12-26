# Install

Two parts: engine dependencies, and one of the agent surfaces. There is no model to install
or configure — the engine scrapes and the agent that called the tool judges.

## 1. Engine dependencies

The engine is Python, supported on 3.11–3.13 (this machine runs 3.12).

```bash
cd engine
python -m pip install -r requirements.txt
python -m playwright install chromium     # only if Chrome/Brave is not installed
cd ..
```

Verify without opening a browser:

```bash
python bridge/deal_hunter_bridge.py status
```

You want `"ok": true` and a deal count that matches `state/deals.db` (live data lives in
`state/`, outside the engine copy, so `engine/` stays replaceable).

## 2. No model

Nothing on the agent side calls a model and nothing needs an endpoint or a key. Every tool
surface runs the engine's deterministic path: the query and filters come from keyword
extraction, no model call is made, and the listings come back with their links in price order.
The chat that called the tool reads them, drops what is not the product and ranks the rest.
That is the whole design, not a fallback.

The engine also keeps a development Typer CLI and its own model chain for tests; that CLI is
not a supported standalone product surface. The plugin, MCP server, HTTP server and skill
never call a model.

Check that a search can run:

```bash
python bridge/deal_hunter_bridge.py health
```

It answers with `engine_ready`, `browser_ready` and the detected browsers. No model is probed,
so it returns immediately.

## 3a. Cindy plugin

**Ready-made file**: when a release is published, download `deal-hunter-<version>.cindy` from the
[Releases page](https://github.com/DracieVajko/deal-hunter/releases) and import it on Cindy's plugin
page. Python and the engine packages from step 1 are still needed.

From a checkout there are two ways, depending on whether Cindy's plugin-authoring tools are available.

**With Forge** (the official path): ask Cindy to pack and install

```
ghost_forge_pack({ dir: '<...>/DealHunter/plugin' })
ghost_forge_install({ dir: '<...>/DealHunter/plugin' })
```

The manifest ships its own icon (`plugin/assets/icon.png`); Forge reuses it.

**Without Forge** (what this repository ships): build the unsigned package and import it by hand.

```bash
python tools/build_package.py     # writes plugin/deal-hunter-<version>.cindy
```

The archive mirrors a Forge package exactly — `ghost.json` at the root — but it is not
signed or schema-validated by Cindy's packer. Import it from Cindy's plugin page (*Plugins → Import*,
or drag the file in). If the importer refuses an unsigned local package, use the Forge path above;
the source is identical.

Id: `deal-hunter`, command: `deals`; the version and `minCindyVersion` are in `plugin/ghost.json`.

After install, open the plugin's settings and:

- **Engine folder** — leave empty for the copy inside the plugin, or point it at your own
  checkout (must contain `src/cli/app.py`).
- **Python interpreter** — full path if `python` is not on PATH.
- **Engine config** — usually `config.yaml`.
- **Search time limit** — 1–15 minutes, default 15.

Then press **Check engine** (expect "Engine reachable") and **Check browser**.
Every other setting is documented in `docs/SETTINGS.md`; scheduled tasks in `docs/AUTOMATIONS.md`.

## 3b. MCP server (Codex, Claude Code)

```bash
python variants/mcp/deal_hunter_mcp.py --list
```

Register `variants/mcp/deal_hunter_mcp.py` as a stdio server. Copy-paste blocks for each host:
`docs/HOSTS.md`.

## 3d. HTTP + OpenAPI (ChatGPT Actions, n8n, Make)

```bash
set DEAL_HUNTER_TOKEN=some-long-secret
python variants/http/deal_hunter_http.py --port 8791
# for a tunnel: tailscale funnel 8791, and start the server with
#   --public-url https://<your-host>   so /openapi.json names the right address
```

Import `http://127.0.0.1:8791/openapi.json` (or the funnel URL) wherever the host accepts an
OpenAPI spec. Details and the timeout advice: `docs/HOSTS.md`.

## 3c. Skill (Claude Code, Codex)

Copy `variants/claude-skill/` into your skills directory. It documents the same 12 tools
and the bridge CLI, so it works with or without the MCP server.

## First search

```bash
python bridge/deal_hunter_bridge.py search --json '{"prompt": "Mini PC 32 GB RAM pod 500 eur", "max_sites": 2}'
```

Expect a minute or more. Ask for fewer shops on the first run: the whole point of `max_sites`
is to keep the first try short.

## Troubleshooting

| Symptom | Cause | Fix |
|---|---|---|
| `{"code": "PYTHON_IMPORT_ERROR"}` | engine packages missing | `pip install -r engine/requirements.txt` |
| `{"code": "PYTHON_NOT_FOUND"}` | no `python` on PATH | set the interpreter path in settings |
| `{"code": "ENGINE_NOT_FOUND"}` | engine folder moved | point `--engine-dir` / settings at it |
| `health` shows `browser_ready: false` | no Chrome/Brave/Edge installed, or the DevTools endpoint is dead | install a browser or set `cdp_endpoint`; `health` also lists what it found |
| A search runs for many minutes with no site logs | detail enrichment over many listings | run `health` first; set `max_sites`; set `detail_enrichment: off` |
| Empty result, `filtered_out_count` > 0 | the engine's deterministic gates dropped everything as the wrong product type | more concrete prompt |
| `deals_alerts` always empty | `price_history` has no rows yet | it fills as searches record sightings |
| A search ends with 0 deals in under a minute | the engine's gates rejected everything, or the shops returned nothing | read `candidates`: every listing the run saw is there with the reason it was dropped |
| A search takes many minutes | detail enrichment over many listings | set `detail_enrichment: off`, lower `max_sites`, or raise the time limit if it is genuinely slow |
| Old deals disappeared after a search | the engine prunes what a run did not see | restore from `state/backup/`; the bridge copies the database before every search |
| `UnicodeEncodeError` from the engine CLI | cp1252 console | use the bridge (it forces UTF-8) or set `PYTHONIOENCODING=utf-8` |

## Uninstall

Nothing is registered with the OS. Delete this folder, and the plugin from Cindy if you
installed it. The engine's browser profile (`engine/browser_profile/`) and database stay
inside the folder, so nothing is left behind elsewhere.

# Deal Hunter

Find out what a product actually costs right now across Slovak, Czech, German and Dutch
shops — and keep the answer, so next week you can see what moved.

Deal Hunter is an **integration-first** project: one search engine exposed as a **Cindy
plugin**, a **stdio MCP server**, a **local HTTP + OpenAPI server**, and an **agent skill**.
It is not a standalone desktop app, and it has no Rust CLI/desktop distribution.

A real browser opens real listings on Alza, Bazos, Nay, Amazon.de, NKON, Ecoprodukt, eBay
and more. Prices are normalised to EUR including shipping, and every listing comes back
with its link. The surfaces need no model of their own: the calling agent (Cindy chat, Claude,
Codex, ChatGPT, …) judges and ranks the listings.

The plugin version is the `version` in [`plugin/ghost.json`](plugin/ghost.json). The Cindy
marketplace can lag behind this repository.

## Surfaces

| Surface | Location | Works in | Auth |
|---|---|---|---|
| **Cindy plugin** | `plugin/` | Cindy | local `/kv` settings, no model key |
| **stdio MCP** | `variants/mcp/deal_hunter_mcp.py` | Claude Desktop / Claude Code, Codex, Cursor, Windsurf, Zed, Continue, Gemini CLI, Open WebUI, Unsloth | none (local process) |
| **HTTP + OpenAPI** | `variants/http/deal_hunter_http.py` | ChatGPT Actions, n8n, Make, any OpenAPI host | bearer token (generated on loopback) |
| **Agent skill** | `variants/claude-skill/` | Claude Code, Codex, any skills folder | none (runs the bridge CLI) |

All four call the same bridge and expose the same 12 tools (the Cindy plugin adds
`deals_configure` for its own settings store). Full host setup:
[`docs/HOSTS.md`](docs/HOSTS.md).

## Repository layout

```
DealHunter/
  engine/                     canonical Python search engine (Playwright + SQLite)
  bridge/
    deal_hunter_bridge.py     the only seam: one JSON in, one JSON out
    runtime_patches.py        in-memory deterministic/no-model behaviour layer
  plugin/                     Cindy plugin source (manifest, brain, worker, settings, skill)
  variants/mcp/               stdio MCP server
  variants/http/              HTTP + OpenAPI server
  variants/claude-skill/      agent skill
  tools/                      bridge, manifest and payload checks; package builder
  docs/                       install, hosts, settings, automations, plugin maintainer notes
  state/                      live database, backups, watchlist, reports (git-ignored)
```

`plugin/engine/` and `plugin/bridge/` are generated copies of the tracked engine/bridge
files, so a `.cindy` package is self-contained. Never edit them by hand; run
`python tools/sync_payload.py` after changing the source.

## Quick start

```bash
# 1. Engine dependencies (Python 3.11–3.13)
pip install -r engine/requirements.txt
# only if Chrome/Brave is not already installed
python -m playwright install chromium

# 2. Verify the bridge without a browser
python bridge/deal_hunter_bridge.py status
python bridge/deal_hunter_bridge.py health

# 3. Checks
node tests/plugin/smoke.mjs
python tests/plugin/check_manifest.py
python tests/plugin/test_surfaces.py
python tools/check_bridge.py
python tools/sync_payload.py --check
python tools/check_types.py
```

Install the plugin in Cindy (a `.cindy` file from the GitHub Releases page when one is
published, the Forge path `ghost_forge_pack` / `ghost_forge_install`, or
`python tools/build_package.py` for an unsigned `.cindy` import) — see
[`docs/INSTALL.md`](docs/INSTALL.md).

Register the MCP server with any stdio client:

```bash
python variants/mcp/deal_hunter_mcp.py --list
```

```json
{
  "mcpServers": {
    "deal-hunter": {
      "command": "python",
      "args": ["<abs>/DealHunter/variants/mcp/deal_hunter_mcp.py"]
    }
  }
}
```

## The bridge

One file, 12 verbs, one JSON object per run on stdout. Engine noise goes to stderr, so a
caller can always parse stdout with one `json.loads`. Failures carry a stable code
(`ENGINE_NOT_FOUND`, `PYTHON_IMPORT_ERROR`, `MISSING_PROMPT`, `DEAL_NOT_FOUND`, …).

| Tool | What it answers |
|---|---|
| `status` | engine path, enabled shops, stored counts, browsers — no network |
| `health` | whether the engine and a browser are ready; no model is probed |
| `sites` | marketplace catalogue with enabled state and profile readiness |
| `search` | one live search: listings with links, plus the written report paths |
| `history` | deals and runs already stored, with filters |
| `deal` | one stored deal with price history and trend |
| `alerts` | price drops, new lows, fake promos, alert rules, target proximity |
| `watchlist` | list / add / remove / trend / check watched listings |
| `reports` | list stored reports, or read one |
| `cache` | inspect or clear the scraped-page cache |
| `prices` | price-history size, and seed a baseline from stored deals |
| `login` | which shops need a sign-in, and open a visible browser to do it once |

```bash
python bridge/deal_hunter_bridge.py history --since-days 7 --limit 5 --sort price_asc
python bridge/deal_hunter_bridge.py search --json '{"prompt": "Mini PC 32 GB RAM", "max_sites": 2}'
python bridge/deal_hunter_bridge.py --engine-dir /other/checkout status
```

`--engine-dir` or `DEAL_HUNTER_ENGINE` point the bridge at another engine checkout;
`DEAL_HUNTER_CONFIG` changes the config file, and `DEAL_HUNTER_LOG=WARNING|INFO|DEBUG`
changes verbosity.

Settings live in the plugin (`/kv`) and are applied **in memory** on top of
`engine/config.yaml`, which the plugin never rewrites. `deals_configure` changes them and
`deals_status` reports what took effect. Every search backs up the deal database to
`state/backup/` first, and clears the scraped-page cache unless `fresh: false`.

## How it works

The split is deliberate: the engine collects facts, the agent has the model.

| Step | Done by | Notes |
|---|---|---|
| Turn a request into a query | Python keyword extraction | no model call; the prompt's own words are searched |
| Open shops, parse cards, prices, shipping, currency | Python + Playwright + regex | deterministic scraping |
| Reject impossible listings | Python rules | budget, accessory, wrong form factor |
| Judge the shortlist | the calling agent | drops wrong products and ranks by value |
| Order the shortlist | Python (cheapest first) | model-ranked order is not used |
| Write reports | Python | Markdown/JSON/CSV/XLSX; links are always included |

The bridge intercepts `LLMClient._chat` so no provider is contacted, and exposes the
engine's deterministic path. `bridge/runtime_patches.py` lists every patched symbol,
installs idempotently, and restores originals after each call, so long-lived MCP/HTTP
workers never leak one call's mode into the next. See
[`ARCHITECTURE.md`](ARCHITECTURE.md) and [`docs/AGENTS-plugin.md`](docs/AGENTS-plugin.md).

## Honest limits

- Markets are SK, CZ, DE and NL only; the engine has no adapters elsewhere.
- Login-gated shops (eBay, Facebook Marketplace) need a one-time sign-in in the engine's
  browser profile.
- Price drops and alerts only know what earlier runs recorded.
- Searches can take minutes across several shops; use `max_sites` / `pages_per_site` on
  first runs or HTTP webhooks.
- This runs native code (Python + Playwright) on the computer where it is installed;
  there is no hosted service.
- The engine's Typer CLI is a development surface for the engine and its tests, not a
  standalone product to install.

## Documentation

- [`docs/INSTALL.md`](docs/INSTALL.md) — dependencies, plugin import, first search
- [`docs/HOSTS.md`](docs/HOSTS.md) — Claude, Codex, Cursor, ChatGPT, n8n, MCP/HTTP setup
- [`docs/SETTINGS.md`](docs/SETTINGS.md) — every setting and what it overrides
- [`docs/AUTOMATIONS.md`](docs/AUTOMATIONS.md) — scheduled checks through Cindy or host schedulers
- [`docs/ENGINE.md`](docs/ENGINE.md) — engine internals, bridge contract and typing notes
- [`docs/UI.md`](docs/UI.md) — every UI and output surface, with screenshots
- [`docs/AGENTS-plugin.md`](docs/AGENTS-plugin.md) — plugin maintainer invariants
- [`SECURITY_AUDIT_REPORT.md`](SECURITY_AUDIT_REPORT.md) — security review of the connector surfaces

## Development

```bash
# Engine tests (from engine/)
cd engine
python -m pytest -q

# Connector checks (from repo root)
node tests/plugin/smoke.mjs
python tests/plugin/check_manifest.py
python tools/check_bridge.py
python tools/sync_payload.py --check
python tools/check_types.py
```

GitHub Actions runs `mypy src` and the engine test suite, then the connector checks
(`sync_payload --check`, `check_manifest`, `check_bridge`, the Node syntax checks and
`smoke.mjs`, `test_surfaces.py`). A pushed `v*` tag that matches the manifest version also
attaches the built `.cindy` file and its SHA-256 to a GitHub release. The multi-browser dashboard UI suite takes minutes and is run separately.
Dependabot keeps pip and GitHub Actions dependencies updated with a 7-day cooldown.

## Contributing, license, security

Contributions are welcome — see [`CONTRIBUTING.md`](CONTRIBUTING.md). Licensed under the MIT
License; see [`LICENSE`](LICENSE). For security reports see [`SECURITY.md`](SECURITY.md);
never commit `.env`, `state/`, saved sessions, browser profiles or flow recordings.

Support development on [GitHub Sponsors](https://github.com/sponsors/DracieVajko).


## Showcase

![Deal Hunter showcase](docs/assets/showcase.gif)

A short tour of the results dashboard, one run's detail and the plugin settings.
Every surface and its output format is documented with screenshots in
[`docs/UI.md`](docs/UI.md).

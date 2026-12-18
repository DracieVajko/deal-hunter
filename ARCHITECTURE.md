# Architecture

Deal Hunter is an integration-first project: a single Python search engine exposed to AI
agents through a Cindy plugin, a stdio MCP server, a local HTTP + OpenAPI server and an
agent skill. The previous standalone app (Rust CLI/desktop crates and root Windows/macOS/Linux
launchers) has been removed; the repository ships no desktop application.

## Canonical engine: `engine/`

The Python package under `engine/src/` is the single source of truth for search behaviour:

- prompt parsing and filter resolution (`src/searcher/filters.py`, `src/llm/`)
- site catalogue and YAML profiles (`src/domain/site_registry.py`,
  `src/searcher/site_profiles/`)
- adapters, Playwright scraping, anti-bot handling and price extraction
  (`src/searcher/adapters/`, `src/searcher/playwright_searcher.py`)
- deterministic deal strategy, ranking and report pipeline
  (`src/searcher/deal_strategy.py`, `src/cli/search_service.py`, `src/output/`)
- storage, price history, alerts and scheduling (`src/storage/`,
  `src/intelligence/`, `src/scheduler/`)

New search features, bug fixes and adapter work are implemented here first. The engine can
still be run through its Typer CLI for development and its own test suite, but that CLI is
not a supported standalone product surface.

## Agent surfaces: `plugin/` and `variants/`

- `plugin/` — Cindy plugin: `main.js` (brain), `node/worker.cjs` (spawns Python), `ghost.json`
  (manifest/tools), settings UI, bundled skill. The plugin carries copies of the engine and
  bridge inside the package; `tools/sync_payload.py` keeps them in sync.
- `variants/mcp/deal_hunter_mcp.py` — stdio MCP server for Claude, Codex, Cursor and other
  MCP clients. Tool definitions are read from `plugin/ghost.json`.
- `variants/http/deal_hunter_http.py` — local HTTP + OpenAPI surface for ChatGPT Actions,
  n8n and other OpenAPI hosts. Loopback by default, always bearer-token protected.
- `variants/claude-skill/` — the same tools as an agent skill.

## The bridge seam: `bridge/`

`bridge/deal_hunter_bridge.py` is the only interface between the engine and the agent
surfaces. It:

- resolves the engine directory, loads `engine/config.yaml` and applies plugin overrides in
  memory;
- exposes 12 tools, each returning one JSON object on stdout (the Cindy manifest
  adds `deals_configure`, a plugin-local settings tool, for 13);
- runs searches in deterministic no-model mode: `runtime_patches.py` intercepts
  `LLMClient._chat`, keeps keyword filters and price order, and returns every listing the
  run saw in `candidates` with links;
- backs up the database before a search and records price sightings so alerts have history.

`runtime_patches.py` owns every in-memory engine patch in one auditable table
(`PATCHED_SYMBOLS`), installs idempotently and restores originals after each call.

## Data and state

Live state lives under `state/` beside `engine/` (git-ignored): `state/deals.db`,
`state/reports/`, `state/backup/`, `state/watchlist.json`, `state/sessions/`. The packaged
plugin rewrites engine paths so its writable state lands in the plugin install root, outside
the package, and survives updates. `engine/config.yaml` is a tracked template with
state-relative paths; `engine/.env` stays local and ignored.

## Ownership boundary

1. Python is the single search implementation; the bridge and surfaces do not fork it.
2. Agent-facing shape and overrides belong in `bridge/`; engine changes belong in `engine/`.
3. Adding a tool is a manifest/brain/bridge change validated by `plugin/tests/check_manifest.py`,
   not a second implementation.
4. All useful engine and connector changes are merged into this repository; there is one
   engine and one codebase.

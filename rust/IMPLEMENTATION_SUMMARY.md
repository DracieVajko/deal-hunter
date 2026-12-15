# Implementation summary

State of the Rust implementation (workspace version 0.2.0).

## Crates

### deal-hunter-core (library)

| Module | What it does | Status |
|---|---|---|
| `models.rs` | Deals, filters, requests/responses, site configs, scheduler and watchlist types | complete |
| `config.rs` | `AppConfig` from YAML/env, default marketplace catalogue | complete |
| `storage.rs` | SQLite (sqlx): deals, runs, price history, watchlist, alerts, backups | complete |
| `search.rs` | Orchestration: site selection, concurrent search, ranking, reports | complete |
| `adapters.rs` | Bazos, Aukro, eBay, Facebook, Alza, Amazon, Generic adapters | complete for static HTML |
| `browser.rs` | `BrowserSession` trait + `Http`, `Playwright`, `CDP`, `Vision` backends | Http/CDP real; Playwright mock surface; Selenium/Puppeteer placeholders |
| `ai_search.rs` | Prompt -> `AiSearchConfig` (category, condition, price, specs, sites, strategy), query derivation, filters conversion | complete (rule-based) |
| `vision.rs` | Spec extraction from listing images (OpenAI-compatible / local) | complete when a model is configured |
| `scheduler.rs` | Schedule config parsing and platform installers | complete |
| `mcp.rs` | MCP server: 9 tools, stdio transport, JSON-RPC | complete |
| `plugin.rs` | Cindy plugin host: 13 tools, settings, context | complete |

### deal-hunter-cli (binary `deal-hunter`)

Commands: `search`, `gpu`, `ai-search`, `history`, `alerts`, `watchlist`,
`reports`, `cache`, `schedule`, `service`, `install-schedule`,
`uninstall-schedule`, `sites`, `health`, `status`, `mcp`, `login`, `configure`.

### deal-hunter-mcp (binary `deal-hunter-mcp`)

Standalone MCP server with `--transport stdio|sse|http`.

### deal-hunter-plugin (cdylib)

C ABI exports for the Cindy host: init, call, get_tools, free, shutdown, plus a
`cindy_js` module for the JS-facing entry points. See `PLUGIN.md`.

### deal-hunter-desktop (library)

Desktop automation abstraction (CDP, Playwright, Selenium, Puppeteer, Vision)
with a priority-based fallback coordinator.

## Verified in this iteration

- `cargo build --release` succeeds for the whole workspace.
- A live AI search against Bazos returns real listings:
  - `office chair under 120 EUR used` -> IKEA MARKUS chair, 60 EUR, Bratislava
  - `rtx 3060 under 300 eur` -> 3 ranked GPU listings
- MCP stdio round-trip: `initialize` + `tools/call deals_search` returns clean
  JSON-RPC (one response per request, logs on stderr).
- Windows scheduled tasks run and exit with code 0.

## Fixed in this iteration

- `browser.rs` duplicate definitions; added a real HTTP backend.
- Marketplace URL joining (`bazos.sksearch.php` -> `bazos.sk/search.php`).
- Bazos selectors, price parsing (`7 990 Kč`, `1.299,00 €`), location capture,
  skipping listings without a numeric price.
- Storage: 25 placeholders for 24 columns; `INSERT OR REPLACE` replaced by an
  upsert on `url` (foreign-key failures on re-runs); price history resolves the
  stored id by URL.
- MCP stdio: removed a duplicate unsolicited `initialize` response; logs and
  banner moved to stderr.
- Ranking: accessory listings (fans, coolers, cables) are penalized for
  electronics and listings sharing no keyword with the query are dropped.
- Plugin: `static mut` global replaced with `OnceLock<Mutex<..>>`, one shared
  Tokio runtime instead of one per call, and a `deal_hunter_plugin_free` export
  so hosts can release returned buffers.
- Scheduled tasks: `--video-output` no longer requires a value; reports use the
  configured absolute directory instead of the task's working directory.

## Not implemented

- Selenium and Puppeteer browser backends.
- LLM-backed AI configuration (the extractor is rule-based; the seam exists).
- Marketplace logins for Facebook/Alza over plain HTTP.

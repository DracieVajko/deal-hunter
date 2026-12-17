# Deal Hunter (Rust)

> Scope: this workspace owns the standalone binaries (CLI, MCP, plugin host).
> The canonical search engine lives in Python under `../src/`; see
> `../ARCHITECTURE.md` for ownership and parity rules.

A lightweight, multi-marketplace deal finder written in Rust. Describe what you
want in plain language and it configures the search itself, fetches real
listings, filters and ranks them, and shows the results inline (CLI, MCP tool or
Cindy plugin) as well as in a saved report.

There are two ways to use it:

1. **Standalone app** - the `deal-hunter` CLI (Windows, macOS, Linux) with the
   desktop automation layer: run searches yourself, schedule them, inspect
   history, alerts and watchlists. No AI host required.
2. **Integrations** - the same engine exposed as a **Cindy plugin**
   (`deal_hunter_plugin.dll`) and an **MCP server** (`deal-hunter mcp`), so AI
   assistants and Cindy can search on your behalf. Pass only a prompt and the
   AI inside Deal Hunter derives the filters itself.

The project also ships as:

- **CLI** - `deal-hunter` for interactive and scripted searches
- **MCP server** - `deal-hunter mcp` (stdio) or the `deal-hunter-mcp` binary (stdio/SSE/HTTP)
- **Cindy plugin** - `deal_hunter_plugin.dll` exposing 13 tools to the Cindy host
- **Scheduled runs** - Windows Task Scheduler or systemd timer, twice daily by default

## Highlights

- **AI-configured searches** - the prompt decides category, condition, price
  range, technical specs, marketplaces and search strategy on every run. There
  is no configuration to fill in first, and nothing carries over between runs.
- **Real HTTP fetching** - pages are fetched with `reqwest` and parsed with
  `scraper`; no browser is required for static marketplaces.
- **Pluggable browser backends** - `Http` (default), `Playwright`, `CDP`,
  `Selenium`, `Puppeteer` and `Vision`-only behind one `BrowserSession` trait.
- **Marketplace adapters** - Bazos (SK/CZ), Aukro, eBay.de, Facebook
  Marketplace, Alza, Amazon.de and a generic adapter.
- **GPU-specific search** - VRAM, TDP and video-output filters with a dedicated
  `gpu` command.
- **Vision analysis** - optional extraction of specs from listing images
  (OpenAI-compatible or local models).
- **Storage and history** - SQLite-backed deals, price history, watchlist and
  alerts.
- **Small footprint** - LTO, `opt-level = "z"`, stripped binaries; ~6 MB CLI.

## Workspace layout

```
rust/
├── deal-hunter-core/     # Library: models, config, storage, search, adapters,
│                         # browser backends, AI search, vision, scheduler, MCP, plugin
├── deal-hunter-cli/      # `deal-hunter` CLI binary
├── deal-hunter-mcp/      # Standalone MCP server binary
├── deal-hunter-plugin/   # Cindy plugin (cdylib)
├── deal-hunter-desktop/  # Desktop automation abstraction with fallback coordinator
├── config.yaml           # Main configuration
├── gpu_search_config.yaml
└── install_windows_tasks.ps1 / uninstall_windows_tasks.ps1
```

## Requirements

- Rust 1.75+ (`rustup` toolchain `stable`)
- On Windows, a GNU toolchain environment for a few crates (`parking_lot_core`,
  `windows-sys`):

  ```bash
  winget install BrechtSanders.WinLibs.POSIX.UCRT
  ```

  and make sure its `mingw64/bin` is on `PATH` when building.
- Optional: Playwright (`npm install -g playwright && playwright install chromium`)
  only if you want the Playwright backend instead of plain HTTP.

## Build

```bash
cd rust
cargo build --release
```

Binaries land in `target/release/`:

- `deal-hunter.exe` (CLI)
- `deal-hunter-mcp.exe` (MCP server)
- `deal_hunter_plugin.dll` (Cindy plugin)

## Quick start

```bash
# AI decides everything from the prompt
./target/release/deal-hunter ai-search "RTX 3060 12GB under 250 EUR"

# General search with optional filters
./target/release/deal-hunter search --prompt "office chair" --max-price 120

# GPU search with hardware filters
./target/release/deal-hunter gpu --min-vram 8 --max-price 250 --max-tdp 100 --video-output

# Status, health and catalogue
./target/release/deal-hunter status
./target/release/deal-hunter health
./target/release/deal-hunter sites
```

Every command prints its results and writes a Markdown + JSON report to the
directory configured in `output.directory` (default `./reports`).

## AI-driven search

`ai-search` (and the MCP `deals_search` tool when no filters are supplied) turns
a conversational prompt into a search configuration:

| Input | Derived configuration |
|---|---|
| `RTX 3060 12GB under 250 EUR` | electronics, max 250 EUR, VRAM >= 12 GB, query `RTX 3060 12GB` |
| `office chair under 120 EUR used` | home, used, max 120 EUR, query `office chair` |
| `BMW 320d 150kW` | auto, horsepower spec, query kept |

The extractor is rule-based today (`AiConfigExtractor` in
`deal-hunter-core/src/ai_search.rs`) and returns a confidence score plus a
human-readable reasoning string. It is the single place to swap in an LLM call
(local LM Studio/Ollama or the configured API fallback) without touching the
rest of the pipeline.

Each invocation starts blank: nothing is persisted between runs. Scheduled jobs
are the exception - they repeat a fixed prompt stored in the task definition.

## MCP server

```bash
# stdio (what most MCP clients use)
./target/release/deal-hunter mcp

# standalone server with transport selection
./target/release/deal-hunter-mcp --transport stdio
./target/release/deal-hunter-mcp --transport sse --port 8080
./target/release/deal-hunter-mcp --transport http --port 8080
```

Tools exposed: `deals_search`, `deals_history`, `deals_alerts`,
`deals_watchlist`, `deals_reports`, `deals_status`, `deals_health`,
`deals_sites`, `deals_gpu_search`.

Example client configuration (stdio):

```json
{
  "mcpServers": {
    "deal-hunter": {
      "command": "D:/AI/Projekty/DealHunter/rust/target/release/deal-hunter.exe",
      "args": ["mcp"]
    }
  }
}
```

The server writes JSON-RPC to stdout and all logs to stderr, so any MCP client
can talk to it without stream corruption.

## Cindy plugin

`deal_hunter_plugin.dll` exports:

- `deal_hunter_plugin_init(context_json, len)`
- `deal_hunter_plugin_call(tool_json, len, result_ptr, result_len)`
- `deal_hunter_plugin_get_tools(result_ptr, result_len)`
- `deal_hunter_plugin_free(ptr, len)`
- `deal_hunter_plugin_shutdown()`

Tools: `deals_status`, `deals_health`, `deals_sites`, `deals_search`,
`deals_history`, `deals_deal`, `deals_alerts`, `deals_watchlist`,
`deals_reports`, `deals_cache`, `deals_prices`, `deals_login`,
`deals_configure`.

See [PLUGIN.md](PLUGIN.md) for the review notes and the publication checklist.

## Scheduled searches

Windows:

```powershell
powershell -ExecutionPolicy Bypass -File .\install_windows_tasks.ps1
powershell -ExecutionPolicy Bypass -File .\uninstall_windows_tasks.ps1
```

Creates `DealHunter-GPU-Search-Morning` (08:00) and
`DealHunter-GPU-Search-Evening` (20:00).

Linux (systemd):

```bash
sudo cp deal-hunter-gpu-search.service deal-hunter-gpu-search.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now deal-hunter-gpu-search.timer
```

## Configuration

`config.yaml` holds search defaults, browser settings, storage paths, output
directory, LLM endpoints, notifications, scheduler, vision and plugin settings.
`gpu_search_config.yaml` holds the GPU-specific filters and preferred models.
Relative paths resolve against the working directory, so use absolute paths
when running from Task Scheduler or systemd.

## Marketplaces

| Site | Country | Login | Notes |
|---|---|---|---|
| bazos / bazos_cz | SK / CZ | no | works over plain HTTP |
| aukro | CZ | no | works over plain HTTP |
| ebay | DE | for some areas | works over plain HTTP |
| facebook | EU | yes | rejects plain HTTP (400); use a logged-in browser backend |
| alza | SK | no | blocks plain HTTP (403); use a browser backend |
| amazon_de | DE | no | works over plain HTTP |

## Known limitations

- Facebook Marketplace and Alza need a real browser session; the HTTP backend
  cannot log in for them.
- Spec extraction (VRAM/TDP/video outputs) from titles is heuristic. Vision
  analysis improves it when a vision model is configured.
- Selenium and Puppeteer backends are placeholders in the current abstraction.
- The AI configuration extractor is rule-based; it is structured so an LLM can
  replace it.

## Development

```bash
cargo check --workspace
cargo test --workspace
cargo build --release
```

## License

MIT OR Apache-2.0. See the repository root for full license texts.

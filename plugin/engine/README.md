# Deal Hunter engine

Internal Python search engine used by the Deal Hunter Cindy plugin, stdio MCP server,
HTTP + OpenAPI server and agent skill. The supported product surfaces and setup instructions
live in the repository root [`README.md`](../README.md).

This folder is not a standalone desktop application. It contains the canonical scraper,
adapters, storage, price intelligence, report pipeline and tests. The Typer CLI under
`src/cli/` exists for development and the engine's own test suite; the agent surfaces call
`src.cli.commands.search.run_search` through `../bridge/deal_hunter_bridge.py`.

## Structure

```
src/
  cli/            Typer app and the reusable run_search / pipeline API
  config/         Pydantic models and the YAML loader
  searcher/       Playwright searcher, adapters, profiles, filters, pricing
  storage/        SQLite manager composed from focused store mixins
  intelligence/   scoring, price tracking, change detection, specs
  output/         analysis and Markdown/JSON/CSV/XLSX report rendering
  llm/ agents/ browser/ scheduler/ notifications/ history/ dashboard/ ...
tests/            the engine suite (895 passed, 11 skipped on 2026-12-18)
```

## Development

```bash
python -m pip install -r requirements.txt
python -m playwright install chromium   # only if Chrome/Brave is not installed
python -m pytest -q -p no:cacheprovider --ignore=tests/test_dashboard_ui.py
```

The dashboard UI suite launches Chromium, Firefox and WebKit and takes minutes:
`python -m pytest -q tests/test_dashboard_ui.py`.

Local configuration and secrets live in `engine/config.yaml` (tracked template with
state-relative paths) and `engine/.env` (git-ignored). Live user data belongs in
`../state/`, not in this tree.

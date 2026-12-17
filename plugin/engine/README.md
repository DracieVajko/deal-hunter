# Deal Hunter engine

Internal Python search engine used by the Deal Hunter Cindy plugin, stdio MCP server,
HTTP + OpenAPI server and agent skill. The supported product surfaces and setup instructions
live in the repository root [`README.md`](../README.md).

This folder is not a standalone desktop application. It contains the canonical scraper,
adapters, storage, price intelligence, report pipeline and tests. The Typer CLI under
`src/cli/` exists for development and the engine's own test suite; the agent surfaces call
`src.cli.commands.search.run_search` through `../bridge/deal_hunter_bridge.py`.

## Development

```bash
python -m pip install -r requirements.txt
python -m playwright install chromium   # only if Chrome/Brave is not installed
python -m pytest -q -p no:cacheprovider
```

Local configuration and secrets live in `engine/config.yaml` (tracked template with
state-relative paths) and `engine/.env` (git-ignored). Live user data belongs in
`../state/`, not in this tree.

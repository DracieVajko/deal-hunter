# Architecture and implementation ownership

Deal Hunter contains two codebases. This document defines which one is
canonical so fixes and features land in one place first.

## Canonical engine: Python (`src/`)

The Python package is the authoritative product engine for search behaviour:

- prompt parsing and filter resolution (`src/searcher/filters.py`, `src/llm/`)
- site catalogue and YAML profiles (`src/domain/site_registry.py`,
  `src/searcher/site_profiles/`)
- adapters, Playwright scraping, anti-bot handling and price extraction
  (`src/searcher/adapters/`, `src/searcher/playwright_searcher.py`)
- deterministic deal strategy, ranking and report pipeline
  (`src/searcher/deal_strategy.py`, `src/cli/search_service.py`, `src/output/`)
- storage, price history, alerts and scheduling (`src/storage/`,
  `src/intelligence/`, `src/scheduler/`)

New search features, bug fixes and adapter work are implemented here first.

## Rust workspace (`rust/`): delivery layer and standalone distribution

The Rust workspace is scoped to packaging and standalone deliverables:

- `deal-hunter-cli` — standalone `deal-hunter` binary
- `deal-hunter-mcp` — standalone MCP server binary
- `deal-hunter-plugin` — Cindy plugin DLL (`deal_hunter_plugin.dll`)
- `deal-hunter-desktop` — desktop automation helpers

The Cindy plugin's runtime path is the Rust host/DLL plus the Python bridge
(`deal_hunter_bridge.py`), which executes the canonical Python engine. The
Rust core search implementation remains for the standalone binaries and is a
secondary implementation: parity with Python is best-effort and only required
for commands the standalone binaries expose. It is not the target for new
feature development unless a standalone-only capability needs it.

## Parity and retirement path

1. Python is the single source of truth for search quality and adapter fixes.
2. Any Rust behaviour that diverges is fixed by porting the Python change or by
   routing the Rust binary through the shared contract; discrepancies are
   tracked as bugs rather than feature forks.
3. New marketplace support lands in Python first; Rust support is added only
   when the standalone CLI/MCP must work without Python installed.
4. Long-term direction: keep one search implementation (Python) and shrink the
   duplicated Rust search/AI code to a thin protocol/transport layer. No
   scheduled removal date is set; until then the scope above is the declared
   ownership boundary.

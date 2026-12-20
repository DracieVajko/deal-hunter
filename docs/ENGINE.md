# Engine notes

`engine/` is the canonical Python search engine for Deal Hunter. There is one engine and
one repository.

## Search path

```
prompt
  → filter extraction (deterministic keyword parser; LLM path exists only for the engine's own dev CLI)
  → site selection (catalogue × category × country × profile readiness)
  → Playwright browser (CDP attach or persistent profile)
  → per-site adapter or declarative profile → Deal objects
  → price normalisation (CZK/USD/GBP → EUR, shipping, coupons, bundles)
  → storage upsert into SQLite + price sightings
  → scoring / relevance / form-factor filtering
  → reports: JSON + Markdown + CSV (+ XLSX when openpyxl is present)
```

The agent surfaces run the engine's **deterministic path**: `bridge/runtime_patches.py`
intercepts `LLMClient._chat` so no provider is contacted, and the calling agent judges the
returned listings. The bridge calls `src.cli.commands.search.run_search` with
`SearchOptions`.

## Module map

| Area | Modules | Role |
|---|---|---|
| CLI/API | `src/cli/app.py`, `src/cli/commands/*`, `src/cli/search_service.py` | Typer command wiring and reusable `run_search`/pipeline API |
| Config | `src/config/*` | Pydantic models + YAML loader |
| Scraping | `src/searcher/playwright_searcher.py`, `adapters/*`, `site_profiles/`, `src/domain/site_registry.py` | Browser driving, adapters, YAML profiles, catalogue |
| Filtering/pricing | `src/searcher/{filters,filter_engine,filter_extractor,pricing,currency,deal_strategy}.py` | Filter model, URL/UI/post filters, effective price, FX, deterministic ranking |
| Storage | `src/storage/manager.py`, `stores/*`, `schema.py`, `price_history_repository.py` | SQLite deals/runs/price history/alert rules/schedules; subject-scoped pruning |
| Intelligence | `src/intelligence/{deal_scorer,price_tracker,price_analysis,change_detector,specs_researcher}.py` | Scoring, drops/lows/fake promos, run diffs, spec research |
| LLM (dev CLI) | `src/llm/*` | Local-first chain and cloud fallbacks; blocked by the bridge |
| Agents | `src/agents/*` | Optional Diamond Search pipeline |
| Output | `src/output/*` | Analysis, verdicts, JSON/MD/CSV/XLSX, domain renderers |
| Browser | `src/browser/*` | CDP/persistent context, detection, anti-bot helpers |
| Ops | `src/diagnostics/`, `src/scheduler/`, `src/notifications/`, `src/dashboard/`, `src/history/`, `src/research/` | Selector health, scheduler, notifications, dashboard, trends, source lookup |

## Data model

Live database sits at `state/deals.db` (packaged plugin: install-root `state/`). Tables cover
`deals`, `price_history`, `runs`, `alert_rules`, `site_specs`, `scheduled_jobs` with schema
migrations in `src/storage/schema.py`. Price sightings are recorded by the bridge for every
listing a search returns, and `deals_prices backfill` seeds a baseline from stored deals.

## Typing contracts for mixins

The storage stores (`src/storage/stores/*`) and the output renderers
(`src/output/{analysis,report}.py`) are mixins composed into `StorageManager`
and `ResultProcessor`. Their shared state is declared as a Protocol host
(`src/storage/stores/host.py`, `src/output/host.py`) which each mixin inherits
**only under `TYPE_CHECKING`** (`_Host = object` at runtime). mypy therefore sees
`self.db`, `self.llm`, `self.full_config` and the cross-mixin helpers with real
types, while the runtime MRO is unchanged. `python tools/check_types.py` must stay
clean; do not replace this with `Any` or `type: ignore`.

## Search reporting

`run_search` returns `SearchOutcome` with `deal_count` taken from the analysed report, not
from the raw scrape: `ResultProcessor.save_results` returns a `SavedReport` (it still
unpacks as `(json_path, md_path)`) carrying the relevant and filtered analyses. Price
alerts in a report are scoped to the URLs the run saw, deduplicated and capped, instead of
repeating the whole database history. Wanted-to-buy ads (`Kúpim…`, `Hľadám…`, `wanted`) are
dropped before judging, and an accessory request only keeps titles that name an accessory.

## Bridge contract

`bridge/deal_hunter_bridge.py` exposes 12 verbs; the Cindy manifest adds the plugin-local
`deals_configure` for 13 tools. Before a browser opens, a search rejects an impossible price
range (`max_price <= 0`, `min_price > max_price`, negatives), unknown shop ids and negative
numeric arguments with `BAD_ARGUMENT`. `deals_reports` only reads report suffixes inside the
report folder, even when the folder does not exist yet. A search loads the same config as
every other tool (`DEAL_HUNTER_CONFIG`).

## Bridge overrides

`bridge/runtime_patches.py` patches exactly six symbols: `LLMClient._chat` (returns empty),
`LLMClient.judge_results`, `LLMClient.rank_results`, `PlaywrightSearcher._enrich_price_quotes`
(observation), `excluded_by_form_factor` and `src.cli.app._load_config` (overlay). Install is
idempotent and uninstall restores the engine. `tools/check_bridge.py` asserts the table.

## Verified behaviour

On 2026-12-18: engine suite **895 passed, 11 skipped** (plus 27 browser UI tests); connector
checks `check_bridge` 168, `check_manifest` 190, `smoke.mjs` 55; both mypy pools clean. The
suite covers adapters, filters, pricing, storage, scheduling, reports, dashboard escaping and
LLM fallbacks. Live browser searches are opt-in (`python tools/check_bridge.py --with-search`)
and need Chrome/Brave/Edge on the machine. Login-gated shops need a one-time sign-in; price
alerts need at least two sightings.

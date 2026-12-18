# Performance & portability review

> Historical note: the Rust workspace and standalone desktop app discussed below
> were removed on 2026-12-18. Deal Hunter now ships as a Cindy plugin, a stdio
> MCP server, an HTTP/OpenAPI server and an agent skill over the Python engine.
> The measurements in section 7 were taken on the current tree.

Where the time, CPU and RAM of this project actually go, what was changed in
this pass, and what a Rust rewrite would (and would not) buy. Figures marked
*estimate* are reasoning from the code and typical Chromium/Python footprint,
not measured on your machine; everything else is observed in the source.

## 1. What this application actually is

- ~141 Python modules (~21k lines) orchestrating Playwright browser sessions:
  search pages, extract listings, normalise prices, score, deduplicate, report.
- Work is dominated by **I/O**: Chromium page loads, LLM HTTP calls (local
  LM Studio / Ollama or cloud), and SQLite writes.
- The pure-Python computation (text folding, filtering, scoring, dedup) runs
  over hundreds of listings per search - milliseconds, not seconds.

## 2. Where RAM and CPU really go

| Consumer | Rough footprint | Reduced by a Rust port? |
|---|---|---|
| Chromium (browser + renderer per page, `concurrency: 3` default) | hundreds of MB at peak | No - the browser is the process |
| LLM runtime (LM Studio / Ollama model weights) | GBs | No - separate process |
| Python interpreter + imports (pydantic, playwright, typer) | ~60-100 MB RSS | Partly - only matters for always-on processes |
| SQLite | low | No |
| Text processing in Python | negligible | No |

Bottom line: porting orchestration code to Rust would shave tens of MB off a
multi-hundred-MB process and microseconds off a browser-bound pipeline. The
real levers are browser settings, concurrency and request count - section 3.

## 3. Optimisations applied in this pass

1. **Images are no longer downloaded** (`block_images: true` in
   `BrowserConfig`). Chromium launches with
   `--blink-settings=imagesEnabled=false`: an engine-level switch, so there is
   no request-interception overhead. Image URLs are still readable from the
   DOM, so extraction is unaffected. This cuts the majority of page bytes,
   renderer decode memory and CPU. No effect when attached over CDP to an
   already-running browser.
2. **Cookie-consent handling no longer stacks.** Previously every main *and
   sub-frame* navigation spawned a task that probed 13 selectors with a 2 s
   timeout each (up to ~26 s of churn per navigation, with several handlers
   competing). Now: one combined selector, one 1.5 s wait, a per-page guard so
   only one handler runs at a time, main frame only.
3. **Watchlist URL keys use SHA-256 instead of MD5** (one `_url_hash` helper
   instead of five inline copies). Existing `watchlist.json` entries are
   re-keyed on load, so old data migrates transparently.
4. **Blocking subprocess work moved off the event loop** (`asyncio.to_thread`)
   in the model monitor (LM Studio load/unload, `ollama run/stop`) and the
   system notification channel - these could freeze every concurrent task for
   seconds to minutes.

## 4. Recommended next (not done here)

Ordered by expected impact per risk:

1. **Batch SQLite writes.** `Table.insert/update/delete` and
   `Database.execute` commit after every statement (`src/storage/schema.py`).
   A search that stores 100 deals pays ~100 fsyncs. Add an explicit
   transaction scope (`with db.transaction(): ...`) around the save loop and
   commit once. Keep autocommit as the default for safety.
2. **Bulk-extract listing cards in one round-trip.** `src/searcher/extract.py`
   issues a separate Playwright `query_selector` per field per card (7+
   IPC round-trips per card). One `page.evaluate` JS function returning
   `[{title, price, url, ...}]` for all cards would remove most of that latency
   and some CPU. Biggest single CPU win in the Python layer, but needs live-site
   verification.
3. **Lower `concurrency` on low-RAM devices.** Each concurrent page is a
   renderer process. Default is 3; `1`-`2` fits a 4 GB machine much better.
   Already configurable - just document/ship a low-RAM preset.
4. **Reuse one page per run** where session isolation is not required
   (page creation is cheap, renderers are not).
5. **Simple dedup/`fold` micro-optimisation** if profiling ever shows it hot:
   precompile the folds table (`str.maketrans`) instead of looping
   `str.replace` per character pair.

## 5. Rust rewrite assessment

### What Rust cannot fix here

- Chromium's memory and CPU.
- LLM inference cost.
- Network latency.

### Where a Rust component genuinely pays off

| Component | Why Rust | Expected win |
|---|---|---|
| **Scheduler / watchdog daemon** (`src/scheduler`, runs all day) | Always-on, mostly idle; Python interpreter cost is pure overhead | *estimate* ~40-60 MB RSS -> ~5 MB, instant startup, no GIL |
| **Dashboard server** (`src/dashboard`, stdlib HTTP) | Long-running, trivial request handling | *estimate* ~25-35 MB -> ~5 MB |
| CLI launcher / packaging | Distribution only | Not worth it by itself |

### Where Rust does not pay off (yet)

- **Core search pipeline** - dominated by browser and LLM I/O. A Rust port
  re-implements the hardest parts (Playwright-equivalent, adapters, LLM
  client) for no measurable device benefit.
- **Text processing / filtering / dedup** - dataset is hundreds of items.
  A PyO3 extension would add a build toolchain, cross-platform wheels and a
  second language to maintain, for microseconds.
- If extraction ever moves off Playwright to raw HTTP + HTML parsing
  (`scraper`/`html5ever` in Rust, or `selectolax` in Python), that is the one
  place a Rust core could genuinely beat Python - revisit only if the project
  decides to drop the browser for static sites.

### If you want to do it

Suggested shape: a Cargo workspace with `deal-core` (config, storage via
`rusqlite`, scheduler logic) exposed to Python through PyO3 only if the
scheduler stays part of the Python app; otherwise a standalone
`deal-scheduler` binary that keeps the same SQLite schema and job files.
Keep the Python CLI as the front end. Migrate the daemon first, measure RSS
before/after, and only consider porting more if the numbers justify it.

## 6. How to measure honestly

```powershell
# import-time and baseline RSS
python -X importtime -m src.cli --help 2>&1 | Select-Object -Last 10
# peak RSS during a search (psutil)
python -c "import psutil, subprocess, sys; p=subprocess.Popen([sys.executable,'-m','src.cli','run','--prompt','test']); print(psutil.Process(p.pid).memory_info())"
```

Compare peak RSS with `block_images` on/off and `concurrency` 1 vs 3 before
changing anything else.

## 7. Measured on this machine (2026-12-18)

Windows, venv Python 3.12, Brave headless, Node 26. Process-tree RSS sampled
every 50 ms and split into runtime (python/node, including Playwright's Node
driver) and browser (Chromium/Brave and helpers). The venv `python.exe` is a
launcher, so its real interpreter is a child and is counted in the tree.

| Surface | Time | Runtime RSS | Browser RSS |
|---|---|---|---|
| `import src.cli.app` | 1.16 s | – | – |
| `import bridge` | 0.29 s | – | – |
| `bridge status` | 0.91 s | 74.9 MB | 0 |
| MCP: initialize / tools-list / deals_status | 0.24 / 0.00 / 0.63 s | 72.2 MB | 0 |
| Node worker: status | 0.96 s | 125.2 MB (node+python) + 12.6 MB other | 0 |
| Search, 1 shop, uncapped pages/rounds | 95.2 s | 263.1 MB | 1393.6 MB |
| Search, 1 shop, 1 page, 1 round | 28.8 s | 247.5 MB | 1073.8 MB |

Reading:

- The browser is 81-84 % of peak memory. No Rust port changes Chromium.
- The non-browser side is 250-263 MB during a search (Playwright's driver is a
  Node process) and ~72-75 MB idle. Even removing the whole driver saves a
  minority of the total.
- Startup is already sub-second (MCP initialize 0.24 s, worker status 0.96 s).
  There is no always-on daemon to rescue: the MCP server and worker are
  short-lived. That daemon case (approx. 72 MB -> approx. 5 MB) remains the only
  clear Rust win, and nothing in the current architecture needs it.
- Recommendation unchanged: optimise the browser side (concurrency, blocked
  images), batch SQLite writes and bulk card extraction before considering a
  Rust rewrite.

# UI and output surfaces

Every interface Deal Hunter produces, what it looks like, and where it lives.
Screenshots are in [`assets/`](assets/); the animated showcase is
[`assets/showcase.gif`](assets/showcase.gif).

| Surface | Where | Who sees it |
|---|---|---|
| Cindy plugin settings | Cindy → plugin details | the user configuring the plugin |
| Chat answers | Cindy chat (or any MCP host) | the user reading a search |
| Web dashboard | `python -m src.cli dashboard` | browsing earlier runs |
| Reports | `state/reports/<slug>/` | files: Markdown, JSON, CSV, XLSX |
| MCP / HTTP envelopes | `variants/mcp`, `variants/http` | other agents and automations |

## 1. Cindy plugin settings

![Settings page](assets/settings-page.png)

Fields: engine folder, Python interpreter, engine config file, **reports folder**,
log level, search time limit, search defaults (market, winners, shops, pages,
rounds, domain, condition, detail pages), browser choice, unattended-run
defaults, shop checkboxes and a result box.

Buttons in the header:

| Button | Effect |
|---|---|
| Save all | writes the plugin's own `/kv` settings |
| Check engine | runs `status` through the worker |
| Check browser | runs `health` (browser detection only, no model) |
| Reset plugin settings | deletes every plugin-owned key |
| Clear cache | empties the engine's scraped-page cache |

The page never edits `engine/config.yaml`; values are applied in memory for the
following calls. Settings reference: [`SETTINGS.md`](SETTINGS.md).

## 2. Chat answers

A tool call returns one JSON envelope; the agent turns it into prose:

```json
{"ok": true, "tool": "search", "data": {
  "deal_count": 10,
  "deals": [{"title": "...", "price_eur": 199.0, "site_name": "bazos", "url": "https://..."}],
  "candidates": [{"title": "...", "price_eur": 90.0, "status": "not_kept", "reason": "..."}],
  "json_path": "...", "md_path": "..."
}}
```

An error keeps the same shape with `ok: false` and a stable code:

```json
{"ok": false, "tool": "search", "error": {"code": "BAD_ARGUMENT", "message": "..."}}
```

Codes: `MISSING_PROMPT`, `MISSING_ARGUMENT`, `BAD_ARGUMENT`, `ENGINE_NOT_FOUND`,
`PYTHON_NOT_FOUND`, `PYTHON_IMPORT_ERROR`, `SEARCH_FAILED`, `DEAL_NOT_FOUND`,
`UNKNOWN_TOOL`, `TIMEOUT`, `INTERNAL`.

## 3. Web dashboard

Index (desktop):

![Dashboard index](assets/dashboard-index.png)

Run detail (desktop):

![Dashboard detail](assets/dashboard-detail.png)

Index (mobile, 390 px):

![Dashboard mobile](assets/dashboard-mobile.png)

The dashboard is a small stdlib HTTP server with no JavaScript framework and no
network dependencies:

```bash
python -m src.cli dashboard --port 8765 --results-dir state/reports
```

It lists `results_*.json` runs, shows deals, filtered-out listings and price
alerts, escapes marketplace text, sets security headers and only accepts run
paths that resolve inside the results directory.

On narrow phone viewports the tables scroll horizontally inside their card,
and the header stacks cleanly; the page has a proper viewport meta and the
title now reads "Deal Hunter".

## 4. Reports

Each search writes under `state/reports/<slug>/` (or the plugin's reports
folder setting):

| File | Content |
|---|---|
| `results_<stamp>_<slug>.md` | the human report: winner card, all found, comparison, price history, shops searched, alerts |
| `results_<stamp>_<slug>.json` | the same data: `count`, `filtered_out_count`, `site_plan`, `price_alerts`, `deals[]`, `filtered_out[]` |
| `...-candidates.md` / `.json` | every listing the run saw, kept or not, with its link and the reason it was dropped |
| `results_<stamp>_<slug>.csv` | the relevant deals as a table (when `output.export_csv`) |
| `results_<stamp>_<slug>.xlsx` | the same as a workbook (when `output.export_xlsx` and openpyxl is installed) |

Old runs are pruned to the newest `output.keep_runs` (default 5) per slug, and
the database backup keeps the newest five copies.

## 5. MCP and HTTP outputs

- **MCP** (`variants/mcp/deal_hunter_mcp.py`) speaks JSON-RPC 2.0 over stdio and
  returns each tool result as `content: [{type: "text", text: "<the JSON envelope>"}]`.
- **HTTP** (`variants/http/deal_hunter_http.py`) serves `GET /openapi.json`,
  `GET /health` and `POST /tools/<name>`; the OpenAPI document is generated from
  the manifest, so it cannot drift from the plugin's tools. Loopback by default,
  bearer token required.

## Regenerating the media

The script is disposable and lives outside the repository. It seeds the
dashboard with a real report, serves the settings page with a stub `/kv`, drives
both with Playwright (Brave), records a short WebM and converts it to GIF:

```bash
ffmpeg -i showcase.webm -vf "fps=8,scale=880:-1,split[s0][s1];[s0]palettegen[p];[s1][p]paletteuse" showcase.gif
```

If the UI changes, recapture rather than editing the images by hand.

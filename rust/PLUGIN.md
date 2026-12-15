# Cindy plugin: review and publication checklist

The plugin ships as `deal_hunter_plugin.dll` (crate `deal-hunter-plugin`,
cdylib) and exposes Deal Hunter's 13 tools to the Cindy host.

## Review (0.2.0)

### Fixed

- **Undefined behaviour risk** - the instance was stored in a `static mut`
  and read through `unsafe` from concurrent calls. It is now
  `OnceLock<Mutex<Option<Arc<CindyPlugin>>>>`.
- **Runtime per call** - every FFI call built a new Tokio runtime (expensive,
  and it panics when called from inside an async context). One shared
  multi-threaded runtime is created once.
- **Memory leak** - result buffers were `malloc`'d but nothing exported a way
  to release them. Added `deal_hunter_plugin_free(ptr, len)`.
- **No input validation** - null pointers and malformed JSON are now rejected
  before any dereference.

### Still worth knowing

- The C ABI assumes the host calls `free` through `deal_hunter_plugin_free`;
  a host that frees with its own allocator would mismatch.
- `cindy_js` exposes async entry points, but a native cdylib still needs a
  binding layer on the host side to be reachable from JavaScript.
- Tool behaviour is covered indirectly by the core tests; there is no FFI-level
  test harness in the repository yet.

## Output

The plugin answers in chat: deals (with why, pros and cons), the derived query
and the AI configuration are returned inline in the tool result. It sets
`output.save_reports = false`, so no Markdown/JSON report files are written to
disk. The standalone CLI and MCP server still save reports unless you disable
them with `output.save_reports` in the configuration.

## Settings

`deal-hunter-plugin/settings.json` holds the declarative settings array for the
Cindy settings page (`mcpApps.host.settings` in `ghost.json`). Field ids match
`PluginSettings` in `deal-hunter-core/src/plugin.rs`:

| id | type | default | purpose |
|---|---|---|---|
| `min_alternatives` | number 1-10 | 3 | how many ranked alternatives a search returns |
| `explain` | boolean | true | attach why/pros/cons to each deal |
| `country` | string | SK | preferred market, ordered first (not exclusive) |
| `display_currency` | string | EUR | display currency (comparison stays EUR) |
| `max_sites` | number | 0 | cap on marketplaces (0 = no limit) |
| `pages_per_site` | number | 3 | pages fetched per marketplace |
| `max_rounds` | number | 3 | broader-query retry rounds when few alternatives match |
| `condition_default` | string | any | default condition when the prompt does not say |
| `browser_headless` | string | headless | headless or visible browser |
| `cdp_endpoint` | string | http://127.0.0.1:9222 | attach to a running Chrome |
| `alerts_days`, `alerts_threshold_pct`, `watchlist_alert_pct` | number | 7 / 5 / 5 | alert tuning |
| `search_limit`, `prune_after_days` | number | 20 / 30 | history page size and retention |

## Exported interface

```
deal_hunter_plugin_init(context_json, len) -> i32
deal_hunter_plugin_call(tool_json, len, result_ptr, result_len) -> i32
deal_hunter_plugin_get_tools(result_ptr, result_len) -> i32
deal_hunter_plugin_free(ptr, len) -> ()
deal_hunter_plugin_shutdown() -> i32
```

Tools: `deals_status`, `deals_health`, `deals_sites`, `deals_search`,
`deals_history`, `deals_deal`, `deals_alerts`, `deals_watchlist`,
`deals_reports`, `deals_cache`, `deals_prices`, `deals_login`,
`deals_configure`.

## Publication checklist

Publishing to the Cindy marketplace happens through Cindy's Forge flow, which
is not available in this session, so the final step must be done from Cindy:

1. Build the plugin: `cargo build --release -p deal-hunter-plugin`.
2. Confirm the version in `Cargo.toml` (workspace version) and write release
   notes for this version.
3. From Cindy, open the plugin authoring flow for this plugin, point it at the
   built artifact and run the Forge validation/pack step (`.cindy` package with
   `ghost.json`).
4. Install into a test instance and exercise the tools (`deals_status`,
   `deals_search` with a short query).
5. Submit for review, then publish from the plugin page.

Do not mark the version as published until the marketplace receipt exists.

# Deal Hunter plugin 0.2.0

Cindy plugin for AI-configured multi-marketplace deal search.

## Contents

- `deal_hunter_plugin.dll` - the plugin (Windows x64, cdylib)
- `settings.json` - declarative settings for the Cindy settings page

## Install

1. In Cindy, open the plugin page (or Settings -> Plugins) and choose the
   local install / "install from file" option.
2. Select the package or point it at this folder.
3. Enable the plugin and try: `$deal-hunter find a used office chair under 120 EUR`.
4. Optionally paste `settings.json`'s `settings` array into the plugin
   manifest (`mcpApps.host.settings`) if the settings page shows no fields.

The plugin answers inline in chat and writes no report files.

## Tools

deals_status, deals_health, deals_sites, deals_search, deals_history,
deals_deal, deals_alerts, deals_watchlist, deals_reports, deals_cache,
deals_prices, deals_login, deals_configure

## Exported ABI

deal_hunter_plugin_init, deal_hunter_plugin_call, deal_hunter_plugin_get_tools,
deal_hunter_plugin_free, deal_hunter_plugin_shutdown

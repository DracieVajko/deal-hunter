# Deal Hunter - Rust Implementation

A lightweight, high-performance multi-marketplace deal finder written in Rust with support for MCP, Cindy plugins, and multiple desktop automation backends.

## Features

- **Multi-marketplace search**: Bazos (SK/CZ), Aukro, eBay, Facebook Marketplace, Alza, Amazon.de, and more
- **GPU-focused search**: Specialized search for graphics cards with VRAM, TDP, and video output filters
- **Vision analysis**: Uses vision models (GPT-4V, local models) to extract specs from listing images
- **Multiple desktop backends**: Playwright (primary), CDP, Selenium, Puppeteer, Vision-only
- **MCP Server**: Model Context Protocol server for AI assistant integration
- **Cindy Plugin**: Native plugin for Cindy AI assistant
- **Scheduled searches**: Run twice daily via systemd (Linux) or Task Scheduler (Windows)
- **Price tracking**: Watchlist, alerts, price history
- **Lightweight**: Single binary, minimal dependencies, optimized for size

## Architecture

```
deal-hunter/
├── deal-hunter-core/       # Core library (search, storage, adapters, vision)
├── deal-hunter-cli/        # CLI binary (deal-hunter)
├── deal-hunter-mcp/        # MCP server (stdio/SSE/HTTP)
├── deal-hunter-plugin/     # Cindy plugin (cdylib)
├── deal-hunter-desktop/    # Desktop automation abstraction
└── run_gpu_search.sh       # Scheduled GPU search runner
```

## Quick Start

### Build

```bash
cd rust
cargo build --release --workspace
```

### Run GPU Search (CLI)

```bash
# Search for GPUs with 8GB+ VRAM under 250 EUR
./target/release/deal-hunter gpu \
    --min-vram 8 \
    --max-price 250 \
    --max-tdp 100 \
    --video-output \
    --brands "NVIDIA,RTX,GTX,RX" \
    --sites "bazos,bazos_cz,aukro,ebay,facebook"
```

### Run MCP Server

```bash
# Stdio transport (for AI assistants)
./target/release/deal-hunter-mcp

# HTTP/SSE transport
./target/release/deal-hunter-mcp --transport http --port 3000
```

### Install as Cindy Plugin

```bash
# Build plugin
cargo build --release -p deal-hunter-plugin

# The plugin will be at target/release/libdeal_hunter_plugin.so (Linux)
# or target/release/deal_hunter_plugin.dll (Windows)
# Load in Cindy via plugin settings
```

## Scheduled GPU Search (Twice Daily)

### Linux (systemd)

```bash
# Copy service and timer files
sudo cp deal-hunter-gpu-search.service /etc/systemd/system/
sudo cp deal-hunter-gpu-search.timer /etc/systemd/system/

# Create user and directory
sudo useradd -r -s /bin/false dealhunter
sudo mkdir -p /opt/deal-hunter
sudo cp target/release/deal-hunter /opt/deal-hunter/
sudo cp gpu_search_config.yaml /opt/deal-hunter/
sudo cp run_gpu_search.sh /opt/deal-hunter/
sudo chown -R dealhunter:dealhunter /opt/deal-hunter

# Enable and start
sudo systemctl daemon-reload
sudo systemctl enable --now deal-hunter-gpu-search.timer
```

### Windows (Task Scheduler)

```powershell
# Run as Administrator
.\install_windows_tasks.ps1 -DealHunterPath "C:\deal-hunter\deal-hunter.exe" -ConfigPath "C:\deal-hunter\gpu_search_config.yaml"
```

### Manual Cron (Alternative)

```bash
# Add to crontab (runs at 08:00 and 20:00)
0 8,20 * * * /opt/deal-hunter/run_gpu_search.sh /opt/deal-hunter/gpu_search_config.yaml
```

## Configuration

### Main Config (config.yaml)

```yaml
search:
  websites:
    - name: "bazos"
      base_url: "https://www.bazos.sk"
      enabled: true
      adapter_class: "bazos"
      categories: ["electronics"]
      conditions: ["used"]
      country: "SK"
      currency: "EUR"
  winners_count: 3
  max_rounds: 3
  concurrency: 3

browser:
  headless: true
  cdp_endpoint: "http://127.0.0.1:9222"

vision:
  enabled: true
  model: "gpt-4-vision-preview"
  api_key_env: "OPENAI_API_KEY"
```

### GPU Search Config (gpu_search_config.yaml)

```yaml
schedule:
  - name: "gpu-morning-search"
    trigger: "daily"
    trigger_value: "08:00"
  - name: "gpu-evening-search"
    trigger: "daily"
    trigger_value: "20:00"

search_filters:
  min_vram_gb: 8
  max_price_eur: 250
  max_tdp_watts: 100
  require_video_output: true
  sites: ["bazos", "bazos_cz", "aukro", "ebay", "facebook"]
```

## MCP Tools

The MCP server exposes these tools:

- `deals_search` - Search marketplaces
- `deals_gpu_search` - Specialized GPU search
- `deals_history` - View search history
- `deals_alerts` - Price alerts and drops
- `deals_watchlist` - Manage watchlist
- `deals_reports` - View reports
- `deals_status` - Engine status
- `deals_health` - Health check
- `deals_sites` - List marketplaces

## Cindy Plugin Tools

The Cindy plugin provides these tools:

- `deals_search` - Search with full options
- `deals_history` - Stored deals
- `deals_alerts` - Price intelligence
- `deals_watchlist` - Watchlist management
- `deals_reports` - Search reports
- `deals_cache` - Cache management
- `deals_prices` - Price tracking
- `deals_login` - Login sessions
- `deals_configure` - Plugin settings

## Desktop Backends

The desktop abstraction layer supports multiple backends with automatic fallback:

1. **Playwright** (Priority: 100) - Full featured, recommended
2. **CDP** (Priority: 90) - Chrome DevTools Protocol
3. **Selenium** (Priority: 80) - WebDriver standard
4. **Puppeteer** (Priority: 70) - Via CDP
5. **Vision** (Priority: 50) - Image-only analysis

## GPU Search Criteria

The scheduled search looks for:

- **VRAM**: ≥ 8 GB (prefer 10-12 GB)
- **Price**: 100-150 EUR ideal, ≤ 250 EUR max (including shipping)
- **TDP**: 50-100 W (RTX 3060 6GB mobile ~80W equivalent)
- **Video outputs**: Required (HDMI, DisplayPort, DVI, VGA)
- **Usage**: AI workloads + gaming
- **Sources**: Facebook Marketplace, aukro.sk, bazos.sk, bazos.cz, eBay.de

Preferred models (in order):
1. RTX 3060 12GB
2. RTX 3060 8GB
3. RTX 2070 Super
4. RTX 2060 Super
5. RTX 3050 8GB
6. RX 6700 XT
7. RX 6600 XT
8. RX 6600
9. GTX 1660 Super (6GB, fallback)

## Vision Analysis

When enabled, the vision model analyzes listing images to extract:
- Exact GPU model
- VRAM amount and type (GDDR6, GDDR6X)
- TDP / power consumption
- Video output ports
- Power connectors
- Physical dimensions
- Manufacturer

## Development

### Project Structure

```
deal-hunter-core/
├── src/
│   ├── lib.rs          # Main exports
│   ├── models.rs       # Data models
│   ├── config.rs       # Configuration
│   ├── storage.rs      # SQLite storage
│   ├── browser.rs      # Browser abstraction
│   ├── adapters.rs     # Marketplace adapters
│   ├── search.rs       # Search coordination
│   ├── vision.rs       # Vision analysis
│   ├── scheduler.rs    # Task scheduling
│   ├── mcp.rs          # MCP server
│   ├── plugin.rs       # Cindy plugin
│   └── error.rs        # Error types
└── migrations/         # SQL migrations
```

### Adding a New Marketplace

1. Create adapter in `adapters.rs` implementing `MarketplaceAdapter`
2. Add site config in `config.rs` default_websites()
3. Register in `AdapterRegistry::get_adapter()`

### Running Tests

```bash
cargo test --workspace
```

## Performance

- **Binary size**: ~5-10 MB (stripped, LTO)
- **Memory usage**: ~50-100 MB during search
- **Search time**: 30-120 seconds for 5-10 sites
- **Concurrent sites**: 3 by default (configurable)

## Requirements

- Rust 1.75+
- Playwright (for browser automation): `npm install -g playwright && playwright install`
- Chrome/Chromium (for CDP): running with `--remote-debugging-port=9222`
- SQLite3 (bundled)
- OpenAI API key (for vision, optional)

## License

MIT OR Apache-2.0
# Quick Start Guide

## Prerequisites

### Windows
```powershell
# Install Rust
winget install Rustlang.Rust

# Install MinGW (for parking_lot, windows-sys)
winget install BrechtSanders.WinLibs.POSIX.UCRT

# Restart terminal after MinGW install

# Install Playwright (for browser automation)
npm install -g playwright
playwright install chromium

# Install sqlx-cli for database preparation
cargo install sqlx-cli --no-default-features --features sqlite
```

### Linux
```bash
# Install Rust
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh

# Install dependencies
sudo apt-get install -y libsqlite3-dev pkg-config

# Install Playwright
npm install -g playwright
playwright install chromium

# Install sqlx-cli
cargo install sqlx-cli --no-default-features --features sqlite
```

## Build & Setup

```bash
cd D:/AI/Projekty/DealHunter/rust

# Prepare database (creates tables and query cache)
mkdir -p data
DATABASE_URL="sqlite://data/deals.db" cargo sqlx prepare --workspace

# Build release binary
cargo build --release --workspace

# Binary will be at: target/release/deal-hunter.exe (Windows) or target/release/deal-hunter (Linux)
```

## Run GPU Search

```bash
# Quick GPU search
./target/release/deal-hunter gpu \
    --min-vram 8 \
    --max-price 250 \
    --max-tdp 100 \
    --video-output \
    --brands "NVIDIA,RTX,GTX,RX" \
    --sites "bazos,bazos_cz,aukro,ebay,facebook"

# With config file
./target/release/deal-hunter gpu --config gpu_search_config.yaml
```

## Schedule Twice Daily

### Linux (systemd)
```bash
# Install service and timer
sudo cp deal-hunter-gpu-search.service /etc/systemd/system/
sudo cp deal-hunter-gpu-search.timer /etc/systemd/system/

# Create user and deploy
sudo useradd -r -s /bin/false dealhunter
sudo mkdir -p /opt/deal-hunter
sudo cp target/release/deal-hunter /opt/deal-hunter/
sudo cp gpu_search_config.yaml /opt/deal-hunter/
sudo cp run_gpu_search.sh /opt/deal-hunter/
sudo chown -R dealhunter:dealhunter /opt/deal-hunter

# Enable and start
sudo systemctl daemon-reload
sudo systemctl enable --now deal-hunter-gpu-search.timer

# Check status
systemctl status deal-hunter-gpu-search.timer
journalctl -u deal-hunter-gpu-search -f
```

### Windows (Task Scheduler)
```powershell
# Run as Administrator
.\install_windows_tasks.ps1 `
    -DealHunterPath "C:\deal-hunter\deal-hunter.exe" `
    -ConfigPath "C:\deal-hunter\gpu_search_config.yaml"

# Verify
Get-ScheduledTask -TaskName "DealHunter-GPU-Search-*"

# Manual run
Start-ScheduledTask -TaskName "DealHunter-GPU-Search-Morning"
```

### Manual Cron (Alternative)
```bash
# Edit crontab
crontab -e

# Add (runs at 08:00 and 20:00)
0 8,20 * * * /opt/deal-hunter/run_gpu_search.sh /opt/deal-hunter/gpu_search_config.yaml
```

## MCP Server

```bash
# Stdio (for AI assistants)
./target/release/deal-hunter-mcp

# HTTP/SSE (for web integration)
./target/release/deal-hunter-mcp --transport http --port 3000
```

## Cindy Plugin

```bash
# Build plugin
cargo build --release -p deal-hunter-plugin

# Plugin at: target/release/libdeal_hunter_plugin.so (Linux)
# or target/release/deal_hunter_plugin.dll (Windows)

# Load in Cindy via plugin settings
# Plugin ID: deal-hunter
```

## Vision Model Setup (Optional but Recommended)

```bash
# Option 1: OpenAI (set API key)
export OPENAI_API_KEY="sk-..."

# Option 2: Local (Ollama)
ollama pull llava
ollama serve

# Option 3: LM Studio
# Download vision model (llava, moondream, etc.)
# Start server on port 1234
```

## Configuration

Edit `gpu_search_config.yaml` for:
- Search filters (VRAM, price, TDP)
- Sites to search
- Schedule times
- Notification settings

## Verify Installation

```bash
# Check health
./target/release/deal-hunter health

# List sites
./target/release/deal-hunter sites

# Status
./target/release/deal-hunter status

# Test search
./target/release/deal-hunter search --prompt "RTX 3060 12GB" --max-price 250
```

## Troubleshooting

### MinGW not found
```powershell
# Restart terminal after winget install
# Or add to PATH manually
$env:Path += ";C:\Program Files\mingw64\bin"
```

### sqlx prepare fails
```bash
# Ensure database exists
mkdir -p data
DATABASE_URL="sqlite://data/deals.db" cargo sqlx prepare --workspace
```

### Playwright not found
```bash
npm install -g playwright
playwright install chromium
```

### Permission denied (Linux)
```bash
sudo chown -R dealhunter:dealhunter /opt/deal-hunter
sudo chmod +x /opt/deal-hunter/run_gpu_search.sh
```

## Logs

- **Linux**: `journalctl -u deal-hunter-gpu-search -f`
- **Windows**: Event Viewer → Applications and Services Logs
- **Manual**: Check `./logs/gpu_search_*.log`
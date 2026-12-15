# Quickstart

Get from zero to a working deal search in a few minutes.

## 1. Install the toolchain

```bash
# Rust
curl https://sh.rustup.rs -sSf | sh      # or: winget install Rustlang.Rustup
rustup default stable
```

On Windows a GNU environment is needed for a few crates:

```bash
winget install BrechtSanders.WinLibs.POSIX.UCRT
# add ...\WinLibs\mingw64\bin to PATH for the current shell
```

## 2. Build

```bash
cd rust
cargo build --release
```

You get `target/release/deal-hunter.exe` (CLI), `deal-hunter-mcp.exe` (MCP
server) and `deal_hunter_plugin.dll` (Cindy plugin).

## 3. First search - let the AI configure it

```bash
./target/release/deal-hunter ai-search "RTX 3060 12GB under 250 EUR"
```

What happens:

1. The prompt is parsed into a configuration (category, condition, price,
   specs, marketplaces, strategy) with a confidence score.
2. A short marketplace query is derived (`RTX 3060 12GB`).
3. Listings are fetched, filtered against the configuration, ranked and
   deduplicated.
4. Results are printed inline and saved as Markdown + JSON in `reports/`.

Nothing is configured by hand, and the next run starts from a blank slate.

## 4. Try other inputs

```bash
# Different domain - the AI picks the category
./target/release/deal-hunter ai-search "office chair under 120 EUR used"

# GPU search with hardware filters
./target/release/deal-hunter gpu --min-vram 8 --max-price 250 --max-tdp 100 --video-output

# General search
./target/release/deal-hunter search --prompt "iphone 13" --max-price 400 --country SK
```

## 5. Inspect what is configured

```bash
./target/release/deal-hunter status   # config summary
./target/release/deal-hunter health   # storage + browser readiness
./target/release/deal-hunter sites    # marketplace catalogue
```

Edit `config.yaml` if you want different defaults (country, database path,
report directory, enabled sites, LLM endpoints).

## 6. Use it from an AI assistant (MCP)

Add to your MCP client configuration:

```json
{
  "mcpServers": {
    "deal-hunter": {
      "command": "D:/AI/Projekty/DealHunter/rust/target/release/deal-hunter.exe",
      "args": ["mcp"]
    }
  }
}
```

Then ask the assistant things like *"find me a used office chair under 120 EUR"*.
It calls `deals_search`; if it passes no filters, Deal Hunter derives them from
the prompt itself.

## 7. Schedule it

Windows:

```powershell
powershell -ExecutionPolicy Bypass -File .\install_windows_tasks.ps1
```

Linux:

```bash
sudo cp deal-hunter-gpu-search.service deal-hunter-gpu-search.timer /etc/systemd/system/
sudo systemctl daemon-reload && sudo systemctl enable --now deal-hunter-gpu-search.timer
```

Scheduled runs repeat their fixed prompt; interactive runs are re-configured
every time.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Build fails on `parking_lot_core` / `windows-sys` | Install the WinLibs GNU toolchain and put `mingw64/bin` on `PATH` |
| `HTTP 400` for facebook | Facebook needs a logged-in browser session, not plain HTTP |
| `HTTP 403` for alza | Alza blocks plain HTTP; use a browser backend |
| No deals returned | Try a shorter query; the marketplace search is literal |
| Reports in an unexpected folder | Set an absolute `output.directory` in `config.yaml` |

#!/bin/bash
# GPU Search Runner - Runs twice daily via cron/systemd
# 
# Usage: ./run_gpu_search.sh [config_file]
# 
# This script runs the GPU search with the specified configuration
# and sends notifications for good deals.

set -euo pipefail

CONFIG_FILE="${1:-gpu_search_config.yaml}"
DEAL_HUNTER_BIN="./target/release/deal-hunter"
LOG_FILE="./logs/gpu_search_$(date +%Y%m%d_%H%M%S).log"

# Create logs directory
mkdir -p ./logs

echo "=== GPU Search Started at $(date) ===" | tee -a "$LOG_FILE"
echo "Config: $CONFIG_FILE" | tee -a "$LOG_FILE"

# Check if binary exists
if [ ! -f "$DEAL_HUNTER_BIN" ]; then
    echo "Error: deal-hunter binary not found at $DEAL_HUNTER_BIN" | tee -a "$LOG_FILE"
    echo "Build it first with: cargo build --release" | tee -a "$LOG_FILE"
    exit 1
fi

# Run the GPU search
"$DEAL_HUNTER_BIN" gpu \
    --config "$CONFIG_FILE" \
    --min-vram 8 \
    --max-price 250 \
    --max-tdp 100 \
    --min-tdp 50 \
    --video-output \
    --brands "NVIDIA,RTX,GTX,RX" \
    --sites "bazos,bazos_cz,aukro,ebay,facebook" \
    --country "EU" \
    --format "table" \
    --vision 2>&1 | tee -a "$LOG_FILE"

SEARCH_EXIT_CODE=${PIPESTATUS[0]}

echo "" | tee -a "$LOG_FILE"
echo "=== Search completed with exit code: $SEARCH_EXIT_CODE ===" | tee -a "$LOG_FILE"

# Check for alerts
if [ $SEARCH_EXIT_CODE -eq 0 ]; then
    echo "Checking for price alerts..." | tee -a "$LOG_FILE"
    "$DEAL_HUNTER_BIN" alerts \
        --days 1 \
        --threshold 5 \
        --below-price 250 \
        --format "table" 2>&1 | tee -a "$LOG_FILE"
fi

# Cleanup old logs (keep last 30 days)
find ./logs -name "gpu_search_*.log" -mtime +30 -delete

echo "=== GPU Search Finished at $(date) ===" | tee -a "$LOG_FILE"

exit $SEARCH_EXIT_CODE
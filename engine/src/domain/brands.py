"""Product brands recognised by prompt filter extraction and cheapest ranking."""

from __future__ import annotations

# Known brands only: guessing from capitalisation picks up cities and sentence
# starts.  Product-line names such as "iPhone" count too.
KNOWN_BRANDS: tuple[str, ...] = (
    "pocketbook", "dji", "iphone", "samsung", "xiaomi", "apple", "lenovo",
    "dell", "asus", "acer", "msi", "sony", "canon", "nikon", "gopro",
    "beelink", "intel", "amd", "nvidia", "google", "huawei", "oneplus",
    "realme", "oppo", "motorola", "nokia", "bosch", "makita", "dewalt",
)

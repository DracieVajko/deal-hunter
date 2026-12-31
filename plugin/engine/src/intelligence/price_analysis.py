"""Canonical price-history analysis: drops, new lows and category trends."""

from __future__ import annotations

import statistics
from datetime import UTC, datetime, timedelta
from typing import Any, TYPE_CHECKING

if TYPE_CHECKING:
    from src.storage.price_history_repository import PriceHistoryRepository


def _price(row: dict) -> float:
    """Effective price when present, otherwise the listed price."""
    effective = row.get("effective_price_eur")
    if effective is not None:
        return float(effective)
    return float(row.get("price_eur") or 0.0)


def _cutoff(days: int) -> str:
    return (datetime.now(UTC) - timedelta(days=days)).isoformat()


def find_price_drops(
    sightings: list[dict],
    threshold_pct: float = 5.0,
) -> list[dict]:
    """Find products whose latest price dropped >= *threshold_pct* vs earliest.

    *sightings* must be newest-first rows from PriceHistoryRepository.
    """
    by_url: dict[str, list[dict]] = {}
    for row in sightings:
        by_url.setdefault(row["url"], []).append(row)

    drops: list[dict] = []
    for url, prices in by_url.items():
        if len(prices) < 2:
            continue
        latest = prices[0]
        earliest = prices[-1]
        latest_price = _price(latest)
        earliest_price = _price(earliest)
        if earliest_price <= 0:
            continue
        change_pct = (latest_price - earliest_price) / earliest_price * 100
        if change_pct <= -threshold_pct:
            drops.append({
                "url": url,
                "title": latest.get("title", ""),
                "site_name": latest.get("site_name", ""),
                "site": latest.get("site_name", ""),
                "condition": latest.get("condition"),
                "old_price": earliest_price,
                "new_price": latest_price,
                "change_pct": round(change_pct, 2),
                "old_timestamp": earliest["timestamp"],
                "new_timestamp": latest["timestamp"],
            })
    return drops


def find_new_lows(
    repository: PriceHistoryRepository,
    days: int = 30,
) -> list[dict]:
    """Find products at their lowest effective price in the last *days*."""
    sightings = list(reversed(repository.sightings_since(_cutoff(days))))
    by_url: dict[str, list[dict]] = {}
    for row in sightings:
        by_url.setdefault(row["url"], []).append(row)

    lows: list[dict] = []
    for url, rows in by_url.items():
        priced = [(row, _price(row)) for row in rows]
        min_price = min(price for _, price in priced)
        candidate = next((row for row, price in priced if price == min_price), None)
        if candidate is None:
            continue
        if repository.has_price_at_or_below_before(
            url, min_price, candidate["timestamp"]
        ):
            continue
        site_name = candidate.get("site_name", "")
        lows.append({
            "url": url,
            "title": candidate.get("title", ""),
            "site_name": site_name,
            "site": site_name,
            "price": min_price,
            "timestamp": candidate["timestamp"],
            "condition": candidate.get("condition"),
        })
    return lows


def category_trend(
    repository: PriceHistoryRepository,
    category: str,
    days: int = 30,
) -> dict:
    """Return aggregate price-trend statistics for one category."""
    rows = repository.category_sightings(category, _cutoff(days))
    if not rows:
        return {"category": category, "trend": "insufficient_data", "data_points": 0}

    product_prices: dict[str, list[dict[str, Any]]] = {}
    for row in rows:
        product_prices.setdefault(row["url"], []).append({
            "price": row["price_eur"],
            "timestamp": row["timestamp"],
            "condition": row["condition"],
        })

    trends = []
    for url, prices in product_prices.items():
        if len(prices) < 2:
            continue
        prices_sorted = sorted(prices, key=lambda x: x["timestamp"])
        first_price = prices_sorted[0]["price"]
        last_price = prices_sorted[-1]["price"]
        if first_price == 0:
            continue
        change_pct = (last_price - first_price) / first_price * 100
        series = [p["price"] for p in prices_sorted]
        mean_price = sum(series) / len(series)
        volatility = (
            statistics.stdev(series) / mean_price
            if mean_price > 0 and len(series) > 1
            else 0
        )
        trends.append({
            "url": url,
            "first_price": first_price,
            "last_price": last_price,
            "change_pct": round(change_pct, 2),
            "volatility": round(volatility, 3),
            "data_points": len(series),
        })

    if not trends:
        return {"category": category, "trend": "insufficient_data", "products": 0}

    avg_change = sum(t["change_pct"] for t in trends) / len(trends)
    avg_volatility = sum(t["volatility"] for t in trends) / len(trends)
    if avg_change <= -5:
        trend = "dropping"
    elif avg_change >= 5:
        trend = "rising"
    elif max(t["volatility"] for t in trends) > 0.15:
        trend = "volatile"
    else:
        trend = "stable"

    return {
        "category": category,
        "trend": trend,
        "avg_change_pct": round(avg_change, 2),
        "avg_volatility": round(avg_volatility, 3),
        "products_tracked": len(trends),
        "dropping_count": sum(1 for t in trends if t["change_pct"] < -5),
        "rising_count": sum(1 for t in trends if t["change_pct"] > 5),
        "stable_count": sum(1 for t in trends if -5 <= t["change_pct"] <= 5),
        "details": trends[:10],
    }

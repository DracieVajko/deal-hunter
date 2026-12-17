"""Trends analysis - category-level price trends, market signals."""

from __future__ import annotations

from dataclasses import dataclass

from src.intelligence.price_analysis import (
    category_trend,
    find_new_lows,
    find_price_drops,
)
from src.storage.price_history_repository import PriceHistoryRepository
from src.utils.time import utcnow


@dataclass
class CategoryTrend:
    category: str
    trend: str  # dropping, rising, stable, volatile
    change_pct: float
    volatility: float
    min_price: float
    max_price: float
    avg_price: float
    data_points: int
    sample_items: list[dict]


class TrendsAnalyzer:
    """Analyzes price trends across categories and sites."""

    def __init__(self, storage):
        self.storage = storage
        self.repository = PriceHistoryRepository(storage.db)

    def analyze_category(self, category: str, days: int = 30) -> dict:
        """Analyze price trends for a category."""
        return category_trend(self.repository, category, days)

    def get_all_category_trends(self, days: int = 30) -> dict:
        """Get trends for all categories."""
        return {
            cat: self.analyze_category(cat, days)
            for cat in self.repository.categories()
        }

    def get_price_drops(self, threshold_pct: float = 10.0, days: int = 7) -> list[dict]:
        """Find significant price drops across all products."""
        from datetime import timedelta

        cutoff = (utcnow() - timedelta(days=days)).isoformat()
        sightings = self.repository.sightings_since(cutoff)
        return sorted(
            find_price_drops(sightings, threshold_pct=threshold_pct),
            key=lambda x: x["change_pct"],
        )

    def get_new_lows(self, days: int = 30) -> list[dict]:
        """Find products at their lowest price in the period."""
        return find_new_lows(self.repository, days=days)

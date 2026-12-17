"""Narrow read-only queries over price history for analysis modules."""

from __future__ import annotations

from typing import Any


class PriceHistoryRepository:
    """SQL access to price-history rows joined with deal metadata."""

    def __init__(self, db: Any):
        self.db = db

    def sightings_since(self, cutoff: str) -> list[dict]:
        """Return price sightings at/after *cutoff*, newest first."""
        rows = self.db.execute(
            """
            SELECT ph.*, d.title, d.site_name, d.metadata, d.category
            FROM price_history ph
            JOIN deals d ON ph.url = d.url
            WHERE ph.timestamp >= ?
            ORDER BY ph.timestamp DESC
            """,
            (cutoff,),
        ).fetchall()
        return [dict(row) for row in rows]

    def category_sightings(self, category: str, cutoff: str) -> list[dict]:
        """Return price sightings for one category, oldest first."""
        rows = self.db.execute(
            """
            SELECT ph.*, d.category, d.site_name
            FROM price_history ph
            JOIN deals d ON ph.url = d.url
            WHERE ph.timestamp >= ? AND d.category = ?
            ORDER BY ph.timestamp ASC
            """,
            (cutoff, category),
        ).fetchall()
        return [dict(row) for row in rows]

    def categories(self) -> list[str]:
        """Return categories that have at least one deal."""
        rows = self.db.execute(
            "SELECT DISTINCT category FROM deals WHERE category != 'any'"
        ).fetchall()
        return [row[0] for row in rows if row[0]]

    def has_price_at_or_below_before(
        self, url: str, price: float, timestamp: str
    ) -> bool:
        """True when *url* had an effective price <= *price* before *timestamp*."""
        row = self.db.execute(
            """
            SELECT 1 FROM price_history
            WHERE url = ?
              AND effective_price_eur IS NOT NULL
              AND effective_price_eur <= ?
              AND timestamp < ?
            LIMIT 1
            """,
            (url, price, timestamp),
        ).fetchone()
        return row is not None

    def min_price_ever(self, url: str) -> float | None:
        """Lowest raw price recorded for *url*, or None when unknown."""
        row = self.db.execute(
            "SELECT MIN(price_eur) FROM price_history WHERE url = ?", (url,)
        ).fetchone()
        if row is None or row[0] is None:
            return None
        return float(row[0])

"""Persistence store mixin: price_history_store."""

from __future__ import annotations

import logging

import json

from datetime import timedelta
from src.domain.deal import Deal
from src.searcher.pricing import comparable_price
from src.utils.time import utcnow, utcnow_iso, utcnow_stamp


logger = logging.getLogger(__name__)


from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from src.storage.stores.host import PriceHistoryHost as _Host
else:
    _Host = object


class PriceHistoryStoreMixin(_Host):
    def record_price_sighting(self, deal: Deal, run_id: str) -> int | None:
        """Record a price sighting in price_history table."""
        # price_history.deal_id is NOT NULL, so the deal row must exist first.
        row = self.db.execute("SELECT id FROM deals WHERE url = ?", (deal.url,)).fetchone()
        deal_id = self._upsert_deal(deal) if row is None else int(row["id"])
        return self._insert_price_sighting(deal, run_id, deal_id)

    def _insert_price_sighting(self, deal: Deal, run_id: str, deal_id: int) -> int | None:
        effective_run_id = f"manual_{utcnow_stamp()}" if not run_id else run_id
        # Keep the foreign key (price_history.run_id -> runs.id) satisfied even
        # when a sighting is recorded for a run that was never explicitly created.
        existing_run = self.db.execute(
            "SELECT 1 FROM runs WHERE id = ?", (effective_run_id,)
        ).fetchone()
        if existing_run is None:
            self.db["runs"].insert(
                {
                    "id": effective_run_id,
                    "prompt": "manual",
                    "condition": "any",
                    "category": "any",
                    "started_at": utcnow_iso(),
                    "completed_at": utcnow_iso(),
                    "total_deals": 0,
                    "new_deals": 0,
                    "status": "completed",
                },
                pk="id",
                replace=True,
            )
        sighting = {
            "deal_id": deal_id,
            "url": deal.url,
            "price_eur": deal.price_eur,
            "original_price_eur": getattr(deal, "original_price_eur", deal.price_eur),
            "original_currency": getattr(deal, "original_currency", "EUR"),
            "condition": deal.condition,
            "availability": getattr(deal, "availability", "unknown"),
            "seller_name": getattr(deal, "seller_name", ""),
            "seller_rating": getattr(deal, "seller_rating", 0.0),
            "shipping_cost_eur": getattr(deal, "shipping_cost_eur", 0.0),
            "run_id": effective_run_id,
            "timestamp": utcnow_iso(),
            "effective_price_eur": comparable_price(deal),
            "price_kind": (
                deal.price_quote.kind.value if deal.price_quote else "unknown"
            ),
        }
        quote = getattr(deal, "price_quote", None)
        if quote is not None and quote.shipping.cost_eur is not None:
            sighting["shipping_cost_eur"] = quote.shipping.cost_eur
        result = self.db["price_history"].insert(sighting)
        return int(result.last_pk) if result and result.last_pk is not None else None

    def get_price_history(self, url: str, days: int = 30) -> list[dict]:
        """Get price history for a specific product URL."""
        cutoff = (utcnow() - timedelta(days=days)).isoformat()
        rows = self.db.execute("""
            SELECT * FROM price_history 
            WHERE url = ? AND timestamp >= ?
            ORDER BY timestamp DESC
        """, (url, cutoff)).fetchall()
        return [dict(row) for row in rows]

    def get_price_history_for_deal(self, deal_id: int) -> list[dict]:
        rows = self.db.execute("""
            SELECT * FROM price_history 
            WHERE deal_id = ?
            ORDER BY timestamp DESC
        """, (deal_id,)).fetchall()
        return [dict(row) for row in rows]

    def detect_price_drops(self, threshold_pct: float = 5.0, days: int = 7) -> list[dict]:
        """Find products with price drops >= threshold% in last N days."""
        from src.intelligence.price_analysis import find_price_drops
        from src.storage.price_history_repository import PriceHistoryRepository
        from src.utils.time import utcnow

        cutoff = (utcnow() - timedelta(days=days)).isoformat()
        sightings = PriceHistoryRepository(self.db).sightings_since(cutoff)
        return find_price_drops(sightings, threshold_pct=threshold_pct)

    def detect_new_lows(self, days: int = 30) -> list[dict]:
        """Find products at their lowest effective price in N days."""
        from src.intelligence.price_analysis import find_new_lows
        from src.storage.price_history_repository import PriceHistoryRepository

        return find_new_lows(PriceHistoryRepository(self.db), days=days)

    def detect_fake_promos(self, threshold_pct: float = 30.0, days: int = 30) -> list[dict]:
        """Find listings where the 'regular price' is inflated vs historical prices.

        A 'fake promo' occurs when a listing's regular_price_eur (the 'was'
        price) is significantly higher than historical prices, making the current
        price appear to be a bigger discount than it really is.
        """
        cutoff = (utcnow() - timedelta(days=days)).isoformat()
        rows = self.db.execute("""
            SELECT ph.*, d.title, d.site_name, d.metadata
            FROM price_history ph
            JOIN deals d ON ph.url = d.url
            WHERE ph.timestamp >= ?
            ORDER BY ph.timestamp DESC
        """, (cutoff,)).fetchall()

        url_prices: dict[str, list[dict]] = {}
        for row in rows:
            url = row["url"]
            if url not in url_prices:
                url_prices[url] = []
            url_prices[url].append(dict(row))

        flags: list[dict] = []
        for url, prices in url_prices.items():
            if len(prices) < 2:
                continue

            latest = prices[0]
            current_price = latest.get("effective_price_eur") or latest["price_eur"]
            if current_price <= 0:
                continue

            latest_deal = latest.get("metadata")
            if not latest_deal:
                continue
            try:
                metadata = json.loads(latest_deal) if isinstance(latest_deal, str) else latest_deal
            except (json.JSONDecodeError, TypeError) as exc:
                logger.warning("Could not decode metadata for %s: %s", url, exc)
                continue

            price_quote = metadata.get("price_quote", {}) if isinstance(metadata, dict) else {}
            if not isinstance(price_quote, dict):
                continue

            regular_price = price_quote.get("regular_price_eur")
            if regular_price is None:
                continue

            historical_prices = [
                p.get("effective_price_eur") or p["price_eur"]
                for p in prices[1:]
                if p.get("effective_price_eur") or p.get("price_eur")
            ]

            if not historical_prices:
                continue

            max_historical = max(historical_prices)
            if max_historical <= 0:
                continue

            # A fake promo: the regular price is inflated vs what the item
            # has historically sold for. change_pct is negative when regular
            # exceeds historical max.
            change_pct = ((max_historical - regular_price) / regular_price) * 100
            if change_pct <= -threshold_pct:
                flags.append({
                    "url": url,
                    "title": latest.get("title", ""),
                    "site_name": latest.get("site_name", ""),
                    "price": current_price,
                    "kind": price_quote.get("kind", "unknown"),
                    "regular_price_eur": regular_price,
                    "effective_price_eur": current_price,
                    "change_pct": round(change_pct, 2),
                    "old_timestamp": prices[-1]["timestamp"],
                    "new_timestamp": latest["timestamp"],
                })
        return flags

    def get_price_trend(self, url: str, days: int = 30) -> dict:
        """Compute trend: dropping, rising, stable, volatile."""
        cutoff = (utcnow() - timedelta(days=days)).isoformat()
        rows = self.db.execute("""
            SELECT effective_price_eur, price_eur, timestamp FROM price_history 
            WHERE url = ? AND timestamp >= ?
            ORDER BY timestamp ASC
        """, (url, cutoff)).fetchall()

        if len(rows) < 2:
            return {"trend": "insufficient_data", "data_points": len(rows)}

        prices = [r["effective_price_eur"] or r["price_eur"] for r in rows]
        first_price = prices[0]
        last_price = prices[-1]
        change_pct = ((last_price - first_price) / first_price) * 100 if first_price > 0 else 0

        # Calculate volatility (std dev / mean)
        import statistics
        mean_price = statistics.mean(prices)
        volatility = statistics.stdev(prices) / mean_price if mean_price > 0 and len(prices) > 1 else 0

        if change_pct <= -5:
            trend = "dropping"
        elif change_pct >= 5:
            trend = "rising"
        elif volatility > 0.1:
            trend = "volatile"
        else:
            trend = "stable"

        return {
            "trend": trend,
            "change_pct": round(change_pct, 2),
            "volatility": round(volatility, 3),
            "min_price": min(prices),
            "max_price": max(prices),
            "data_points": len(prices),
        }

    def get_latest_effective_price(self, url: str) -> float | None:
        """Return the latest effective price for *url*, or None if never seen."""
        row = self.db.execute(
            """
            SELECT effective_price_eur, price_eur FROM price_history
            WHERE url = ?
            ORDER BY timestamp DESC
            LIMIT 1
        """,
            (url,),
        ).fetchone()
        if row is None:
            return None
        return row["effective_price_eur"] or row["price_eur"]

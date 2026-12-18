"""Persistence store mixin: deal_store."""

from __future__ import annotations

from datetime import timedelta

from src.storage.records import StoredDeal, _row_to_stored_deal
from src.searcher.pricing import comparable_price
from src.domain.deal import Deal
from src.utils.time import today_iso, utcnow, utcnow_iso
import json


from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from src.storage.stores.host import DealStoreHost as _Host
else:
    _Host = object


class DealStoreMixin(_Host):
    def get_deal(self, url: str) -> StoredDeal | None:
        """Alias for get_deal_by_url (backward compatibility)."""
        return self.get_deal_by_url(url)

    def get_deal_by_url(self, url: str) -> StoredDeal | None:
        row = self.db.execute("SELECT * FROM deals WHERE url = ?", (url,)).fetchone()
        return _row_to_stored_deal(row) if row else None

    def get_deal_by_id(self, deal_id: int) -> StoredDeal | None:
        row = self.db.execute("SELECT * FROM deals WHERE id = ?", (deal_id,)).fetchone()
        return _row_to_stored_deal(row) if row else None

    def save_deal(self, deal: Deal, run_id: str = "") -> None:
        deal_id = self._upsert_deal(deal)
        if run_id:
            self._insert_price_sighting(deal, run_id, deal_id)

    def _upsert_deal(self, deal: Deal) -> int:
        """Insert or update the deal row and return its id."""
        existing = self.get_deal_by_url(deal.url)
        today = today_iso()
        quote = getattr(deal, "price_quote", None)

        shipping_cost = getattr(deal, "shipping_cost_eur", 0.0)
        if quote is not None and quote.shipping.cost_eur is not None:
            shipping_cost = quote.shipping.cost_eur
        metadata = dict(getattr(deal, "metadata", {}) or {})
        if quote is not None:
            metadata["price_quote"] = quote.as_dict()

        deal_data = {
            "url": deal.url,
            "title": deal.title,
            "price_eur": deal.price_eur,
            "currency": deal.currency,
            "condition": deal.condition,
            "category": deal.category,
            "site_name": deal.site_name,
            "availability": getattr(deal, "availability", "unknown"),
            "seller_name": getattr(deal, "seller_name", ""),
            "seller_rating": getattr(deal, "seller_rating", 0.0),
            "shipping_cost_eur": shipping_cost,
            "original_currency": getattr(deal, "original_currency", "EUR"),
            "metadata": json.dumps(metadata, ensure_ascii=False),
            "effective_price_eur": comparable_price(deal),
            "price_kind": quote.kind.value if quote is not None else "unknown",
        }

        if existing:
            # Update existing deal (row is addressed by its UNIQUE url).
            # Do not carry a previous sighting's price_quote into this one:
            # effective_price_eur and price_kind above describe the new deal,
            # and a stale quote would make them contradict the metadata.
            deal_data["metadata"] = json.dumps(metadata, ensure_ascii=False)
            self.db.execute(
                """
                UPDATE deals SET
                    title = ?, price_eur = ?, currency = ?, condition = ?,
                    category = ?, site_name = ?, last_seen = ?, times_seen = ?,
                    availability = ?, seller_name = ?, seller_rating = ?,
                    shipping_cost_eur = ?, original_currency = ?, metadata = ?,
                    effective_price_eur = ?, price_kind = ?
                WHERE url = ?
                """,
                (
                    deal_data["title"], deal_data["price_eur"], deal_data["currency"],
                    deal_data["condition"], deal_data["category"], deal_data["site_name"],
                    today, existing.times_seen + 1, deal_data["availability"],
                    deal_data["seller_name"], deal_data["seller_rating"],
                    deal_data["shipping_cost_eur"], deal_data["original_currency"],
                    deal_data["metadata"], deal_data["effective_price_eur"],
                    deal_data["price_kind"], deal.url,
                ),
            )
        else:
            # Insert new deal
            self.db.execute(
                """
                INSERT INTO deals (
                    url, title, price_eur, currency, condition, category, site_name,
                    first_seen, last_seen, times_seen, availability, seller_name,
                    seller_rating, shipping_cost_eur, original_currency, metadata,
                    effective_price_eur, price_kind
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    deal_data["url"], deal_data["title"], deal_data["price_eur"],
                    deal_data["currency"], deal_data["condition"], deal_data["category"],
                    deal_data["site_name"], today, today, 1, deal_data["availability"],
                    deal_data["seller_name"], deal_data["seller_rating"],
                    deal_data["shipping_cost_eur"], deal_data["original_currency"],
                    deal_data["metadata"], deal_data["effective_price_eur"],
                    deal_data["price_kind"],
                ),
            )

        row = self.db.execute(
            "SELECT id FROM deals WHERE url = ?", (deal.url,)
        ).fetchone()
        if row is None:
            raise RuntimeError(f"Deal row missing after upsert: {deal.url}")  # noqa: TRY003
        return int(row["id"])

    def mark_seen_today(self, urls: list[str]) -> None:
        """Call after each run for all URLs found in this run."""
        today = today_iso()
        with self.db.conn:
            self.db.conn.executemany(
                "UPDATE deals SET last_seen = ? WHERE url = ?",
                [(today, url) for url in urls],
            )

    def prune_missing(
        self,
        max_age_days: int = 30,
        grace_period_days: int = 7,
        sites: list[str] | None = None,
    ) -> dict:
        """Prune deals that this run did not see.

        ``sites`` limits pruning to the shops the run actually searched. Without
        it a one-shop search deletes every older deal from shops it never opened.
        Preserve price history even when a deal is pruned.
        """
        cutoff = (utcnow().date() - timedelta(days=max_age_days)).isoformat()
        grace_cutoff = (utcnow().date() - timedelta(days=grace_period_days)).isoformat()
        scope_sql = ""
        scope_args: tuple = ()
        if sites:
            placeholders = ",".join("?" for _ in sites)
            scope_sql = f" AND site_name IN ({placeholders})"
            scope_args = tuple(sites)

        with self.db.conn as conn:
            # Preserve price history even when deals are pruned: temporarily
            # disable FK enforcement so orphaned price_history rows survive.
            conn.execute("PRAGMA foreign_keys = OFF")
            # Count deals to be pruned
            to_prune = conn.execute(
                f"SELECT COUNT(*) FROM deals WHERE last_seen < ?{scope_sql}",
                (cutoff, *scope_args),
            ).fetchone()[0]

            # Hard delete old deals (price_history preserved)
            conn.execute(
                f"DELETE FROM deals WHERE last_seen < ?{scope_sql}",
                (cutoff, *scope_args),
            )
            conn.execute("PRAGMA foreign_keys = ON")

            # Mark recently missing (could add a status column if needed)
            conn.execute(
                f"UPDATE deals SET availability = 'missing' WHERE last_seen < ? "
                f"AND last_seen >= ?{scope_sql}",
                (grace_cutoff, cutoff, *scope_args),
            )

        return {
            "pruned": to_prune,
            "cutoff_date": cutoff,
            "grace_cutoff": grace_cutoff,
        }

    def get_all_deals(self) -> list[StoredDeal]:
        rows = self.db.execute("SELECT * FROM deals ORDER BY last_seen DESC").fetchall()
        return [_row_to_stored_deal(row) for row in rows]

    def is_known(self, url: str) -> bool:
        return self.get_deal_by_url(url) is not None

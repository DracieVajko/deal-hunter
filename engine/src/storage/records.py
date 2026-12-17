'''Storage row records and mapping helpers.'''

from __future__ import annotations

from dataclasses import dataclass


@dataclass
class StoredDeal:
    url: str
    title: str
    price_eur: float
    condition: str
    category: str
    site_name: str
    first_seen: str      # ISO date
    last_seen: str       # ISO date
    times_seen: int = 1
    availability: str = "unknown"
    seller_name: str = ""
    seller_rating: float = 0.0
    shipping_cost_eur: float = 0.0
    original_currency: str = "EUR"
    metadata: str = "{}"
    effective_price_eur: float = 0.0
    price_kind: str = "unknown"


@dataclass
class PriceHistoryEntry:
    id: int
    deal_id: int
    url: str
    price_eur: float
    original_price_eur: float | None
    original_currency: str
    condition: str
    availability: str
    seller_name: str
    seller_rating: float
    shipping_cost_eur: float
    run_id: str
    timestamp: str
    effective_price_eur: float = 0.0
    price_kind: str = "unknown"


@dataclass
class RunRecord:
    id: str
    prompt: str
    condition: str
    category: str
    started_at: str
    completed_at: str | None
    total_deals: int
    new_deals: int
    status: str
    error_message: str | None


def _row_to_stored_deal(row) -> StoredDeal:
    """Map a deals row to StoredDeal, tolerating extra/missing columns.

    The deals table has an autoincrement ``id`` primary key while ``url`` is
    only UNIQUE, so rows must be selected by url explicitly and the extra
    columns (id, currency) dropped.
    """
    data = dict(row)
    return StoredDeal(
        url=data["url"],
        title=data["title"],
        price_eur=data["price_eur"],
        condition=data.get("condition") or "unknown",
        category=data.get("category") or "general",
        site_name=data.get("site_name") or "",
        first_seen=data.get("first_seen") or "",
        last_seen=data.get("last_seen") or "",
        times_seen=data.get("times_seen") or 1,
        availability=data.get("availability") or "unknown",
        seller_name=data.get("seller_name") or "",
        seller_rating=data.get("seller_rating") or 0.0,
        shipping_cost_eur=data.get("shipping_cost_eur") or 0.0,
        original_currency=data.get("original_currency") or "EUR",
        metadata=data.get("metadata") or "{}",
        effective_price_eur=data.get("effective_price_eur") or data["price_eur"],
        price_kind=data.get("price_kind") or "unknown",
    )


@dataclass
class ScheduledJobRecord:
    """Input model for saving a scheduled job."""

    job_id: str
    prompt: str
    condition: str = "any"
    category: str = "any"
    mode: str = "once"
    trigger: str = "asap"
    trigger_value: str | None = None
    every_unit: str = "minutes"
    repeats: int | None = None
    max_runs: int = 1
    enabled: bool = True
    next_run_at: str | None = None
    priority: str = "normal"

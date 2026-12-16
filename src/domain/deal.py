"""The core Deal value object.

This module deliberately depends only on the standard library so that every
layer (storage, output, history, intelligence, llm, scheduler, cli) can use
:class:`Deal` without pulling in the scraping/Playwright stack.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Protocol


class PriceQuoteLike(Protocol):
    """Minimal structural view of a price quote.

    The concrete implementation lives in :mod:`src.searcher.pricing`; the
    domain layer only needs the comparable effective price and a serialisation
    hook, so it does not import the searcher module.
    """

    effective_price_eur: float

    def as_dict(self) -> dict: ...


@dataclass
class Deal:
    """Represents a deal found on a marketplace."""

    url: str
    title: str
    price_eur: float = 0.0
    currency: str = "EUR"
    condition: str = "unknown"          # new | used | refurbished | open_box
    category: str = "general"           # electronics | appliances | auto | etc.
    site_name: str = ""
    metadata: dict = field(default_factory=dict)  # extra: shipping, seller, location, etc.
    original_price: float | None = None  # amount as listed, in original_currency
    original_currency: str = "EUR"
    price_quote: PriceQuoteLike | None = None
    expert_score: float | None = None
    expert_analysis: str = ""

    def matches_condition(self, condition: str) -> bool:
        if str(condition) == "any" or self.condition == condition:
            return True
        return False

    def matches_category(self, category: str) -> bool:
        if str(category) == "any" or self.category == category:
            return True
        return False

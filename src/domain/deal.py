"""The core Deal value object.

This module deliberately depends only on the standard library so that every
layer (storage, output, history, intelligence, llm, scheduler, cli) can use
:class:`Deal` without pulling in the scraping/Playwright stack.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Protocol, Any


class PriceQuoteLike(Protocol):
    """Structural view of a price quote matching src.searcher.pricing.PriceQuote.

    The concrete implementation lives in :mod:`src.searcher.pricing`; this
    protocol mirrors its frozen dataclass structure so the domain layer can
    type-check price_quote usage without importing the searcher module.
    All fields are read-only properties matching the frozen dataclass.
    """

    @property
    def listed_price_eur(self) -> float: ...

    @property
    def effective_price_eur(self) -> float: ...

    @property
    def kind(self) -> Any: ...  # PriceKind enum from searcher.pricing

    @property
    def shipping(self) -> Any: ...  # ShippingQuote from searcher.pricing

    @property
    def bundle(self) -> Any: ...  # BundleTerms from searcher.pricing

    @property
    def price_from(self) -> bool: ...

    @property
    def price_max_eur(self) -> float | None: ...

    @property
    def regular_price_eur(self) -> float | None: ...

    @property
    def trust(self) -> float: ...

    @property
    def confidence(self) -> float: ...

    @property
    def evidence(self) -> tuple[str, ...]: ...

    @property
    def source(self) -> str: ...

    @property
    def warnings(self) -> tuple[str, ...]: ...

    def as_dict(self) -> dict[str, Any]: ...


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
    metadata: dict[str, Any] = field(default_factory=dict)  # extra: shipping, seller, location, etc.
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

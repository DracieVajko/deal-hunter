"""Structural protocols shared by the LLM layer.

Keeping these here lets ``src.llm`` depend on a shape rather than on the
concrete ``Deal`` dataclass in ``src.domain.deal``, breaking the
llm -> searcher coupling.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any, Protocol, TYPE_CHECKING

if TYPE_CHECKING:
    from src.searcher.pricing import PriceSignals


class DealLike(Protocol):
    """The subset of a deal the LLM client actually reads."""

    url: str
    title: str
    price_eur: float
    condition: str
    category: str
    site_name: str
    metadata: dict


class DealStrategy(Protocol):
    """Marketplace-side heuristics injected into the LLM client."""

    def prefilter(
        self, prompt: str, deals: Sequence[DealLike]
    ) -> tuple[list[DealLike], list[DealLike]]: ...

    def cheapest_rank(
        self, prompt: str, deals: Sequence[DealLike]
    ) -> list[DealLike] | None: ...

    def price_signals(self, text: str, listed_price_eur: float, currency: str = "EUR") -> "PriceSignals": ...

    def validate_price(self, payload: dict, card_text: str) -> dict | None: ...

class ChatClient(Protocol):
    """Public chat contract shared by LLMClient and test doubles."""""

    async def chat(
        self, system: str, user: str, max_tokens: int = 400, temperature: float = 0.3
    ) -> str: ...

    async def chat_json(self, system: str, user: str, max_tokens: int = 400) -> Any | None: ...

    async def extract_search_filters(self, prompt: str) -> dict: ...

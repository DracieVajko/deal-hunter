"""Typed shapes for the dict payloads that cross the LLM boundary.

``judge_results`` returned a bare dict whose one key callers had to remember,
and the price classification passed a multi-key dict around as ``dict``. Both
are TypedDicts: same runtime objects, but the keys are checked by mypy and
discoverable in one place.
"""

from __future__ import annotations

from typing import NotRequired, TypedDict


class JudgeVerdict(TypedDict):
    """What the judge decided for one batch: the URLs that survive."""

    keep: list[str]


class PricePayload(TypedDict, total=False):
    """A model's read of one listing card's price story.

    Every field is optional: the model fills what the card shows, the
    deterministic scanner wins where it matched, and gaps stay unset.
    """

    id: NotRequired[str]
    kind: NotRequired[str]
    shipping_cost_eur: NotRequired[float | None]
    shipping_is_free: NotRequired[bool | None]
    shipping_min_eur: NotRequired[float | None]
    shipping_max_eur: NotRequired[float | None]
    bundle_min_quantity: NotRequired[int]
    price_from: NotRequired[bool]
    price_max_eur: NotRequired[float | None]
    regular_price_eur: NotRequired[float | None]
    warnings: NotRequired[list[str]]
    confidence: NotRequired[float]
    evidence: NotRequired[list[str]]


__all__ = ["JudgeVerdict", "PricePayload"]

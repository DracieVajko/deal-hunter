"""Deterministic deal prefiltering/ranking strategy used by the LLM client.

The LLM client stays marketplace-agnostic: callers pass this strategy object
so Python can settle provable constraints (budget, RAM, model tokens,
form factor) and price-card classification before the model is consulted.
"""

from __future__ import annotations

import re
from collections.abc import Sequence
from typing import Any

from src.llm.protocols import DealLike
from src.searcher.listing_filter import (
    MINI_PC_HINTS,
    excluded_by_form_factor,
    wants_mini_pc_form_factor,
)
from src.searcher.pricing import extract_price_signals, validate_price_classification
from src.text.normalize import fold

# Known brands only: guessing from capitalisation picks up cities and sentence
# starts.  Product-line names such as "iPhone" count too.
_KNOWN_BRANDS = (
    "pocketbook", "dji", "iphone", "samsung", "xiaomi", "apple", "lenovo",
    "dell", "asus", "acer", "msi", "sony", "canon", "nikon", "gopro",
    "beelink", "intel", "amd", "nvidia", "google", "huawei", "oneplus",
    "realme", "oppo", "motorola", "nokia", "bosch", "makita", "dewalt",
)

# Folded superlatives that mean "cheapest first".
_CHEAPEST_WORDS = (
    "najlacne", "nejlevne", "cheapest", "gunstigst", "billigst",
    "najtaniej", "legolcso",
)


class SearcherDealStrategy:
    """Searcher-side heuristics for the LLM client's deal methods."""

    def prefilter(
        self, prompt: str, deals: Sequence[DealLike]
    ) -> tuple[list[DealLike], list[DealLike]]:
        """Split listings into provably-good and model-needed groups."""
        prompt_lower = prompt.lower()

        max_price: float | None = None
        match = re.search(
            r"\b(?:pod|do|under|below|max|bis|up to|su)\s+(\d[\d\s.,]*)",
            prompt_lower,
        )
        if match:
            raw = match.group(1).replace(" ", "").replace(",", ".")
            try:
                max_price = float(raw)
            except ValueError:
                max_price = None

        wants_new = bool(
            re.search(r"\b(?:nov[ýéá]|novy|new|neu\w*|nowy)\b", prompt_lower)
        ) and "new york" not in prompt_lower
        wants_mini_pc = wants_mini_pc_form_factor(prompt)

        accessory_pattern = re.compile(
            r"\b(?:obal|kryt|cover|cable|kabel|charger|nabíjačka|nabijacka|"
            r"stojan|stand|spare part|replacement part|náhradný diel|nahradny diel)\b",
            re.IGNORECASE,
        )
        accessory_requested = bool(accessory_pattern.search(prompt_lower))

        component_pattern = re.compile(
            r"^(?:ram|ssd|hdd|cpu|gpu|motherboard|psu|zdroj|napájanie|napajanie)\b",
            re.IGNORECASE,
        )

        required_ram: int | None = None
        ram_match = re.search(r"\b(\d{1,4})\s*gb\s*ram\b", prompt_lower)
        if ram_match:
            required_ram = int(ram_match.group(1))

        unit_suffix = re.compile(
            r"(?:gb|tb|w|v|mah|hz|mm|cm|kg|km|kw|hp|inch|eur)$", re.IGNORECASE
        )
        model_tokens = [
            token
            for token in re.findall(r"[a-z0-9]+", prompt_lower)
            if len(token) >= 4
            and any(ch.isdigit() for ch in token)
            and any(ch.isalpha() for ch in token)
            and not unit_suffix.search(token)
            and not re.fullmatch(r"(?:19|20)\d{2}", token)
        ]

        has_constraint = bool(
            max_price is not None
            or required_ram is not None
            or model_tokens
            or wants_new
            or wants_mini_pc
        )

        confident: list[DealLike] = []
        ambiguous: list[DealLike] = []
        for deal in deals:
            title = deal.title or ""
            title_lower = title.lower()
            title_norm = re.sub(r"[\s\-]+", "", title_lower)
            price = getattr(deal, "price_eur", 0) or 0
            condition = (getattr(deal, "condition", "") or "").lower()

            # --- deterministic rejects ---
            if max_price and price > 0:
                if price > max_price:
                    continue
                if price < max_price * 0.1:
                    continue
            if not accessory_requested and accessory_pattern.search(title):
                continue
            if component_pattern.search(title):
                continue
            if excluded_by_form_factor(prompt, title):
                continue
            if wants_new and condition in {"used", "refurbished", "open_box"}:
                continue
            if required_ram is not None:
                title_ram = re.search(r"\b(\d{1,4})\s*gb\s*ram\b", title_lower)
                if title_ram and int(title_ram.group(1)) < required_ram:
                    continue
            if any(token not in title_norm for token in model_tokens):
                continue

            # --- confidence ---
            verifiable = True
            if max_price is not None and price <= 0:
                verifiable = False
            if required_ram is not None:
                title_ram = re.search(r"\b(\d{1,4})\s*gb\s*ram\b", title_lower)
                if title_ram is None:
                    verifiable = False
            if wants_mini_pc and not any(
                hint in title_lower for hint in MINI_PC_HINTS
            ):
                verifiable = False
            if wants_new and condition != "new":
                verifiable = False

            if has_constraint and verifiable:
                confident.append(deal)
            else:
                ambiguous.append(deal)
        return confident, ambiguous

    def cheapest_rank(
        self, prompt: str, deals: Sequence[DealLike]
    ) -> list[DealLike] | None:
        """Cheapest-first order when the request names a specific product."""
        prompt_lower = prompt.lower()
        if not any(word in fold(prompt_lower) for word in _CHEAPEST_WORDS):
            return None

        brands = [
            brand for brand in _KNOWN_BRANDS
            if re.search(rf"\b{re.escape(brand)}\b", prompt_lower)
        ]

        storage: str | None = None
        storage_match = re.search(
            r"\b(\d{1,4})\s*(gb|tb)\b(?!\s*ram\b)", prompt_lower
        )
        if storage_match:
            storage = f"{storage_match.group(1)}{storage_match.group(2)}"

        model_numbers: list[str] = []
        for match in re.finditer(r"\b(\d{1,3})\b", prompt_lower):
            number = match.group(1)
            after = prompt_lower[match.end():match.end() + 5]
            before = prompt_lower[max(0, match.start() - 14):match.start()]
            if re.match(r"\s*(?:gb|tb|eur|€|w|v|mah)\b", after):
                continue
            if re.search(r"(?:do|pod|under|max|bis|od|from|above)\s*$", before):
                continue
            model_numbers.append(number)

        if not (brands or storage or model_numbers):
            return None

        def matches(deal: DealLike) -> bool:
            title_norm = re.sub(r"[\s\-]+", "", fold(deal.title or ""))
            if brands and not any(brand in title_norm for brand in brands):
                return False
            if storage and storage not in title_norm:
                return False
            if any(number not in title_norm for number in model_numbers):
                return False
            return True

        if not any(matches(deal) for deal in deals):
            return None

        return sorted(
            deals,
            key=lambda deal: (
                0 if matches(deal) else 1,
                getattr(deal, "price_eur", 0) or 0,
            ),
        )

    def price_signals(self, text: str, listed_price_eur: float, currency: str = "EUR") -> Any:
        return extract_price_signals(text, listed_price_eur, currency)

    def validate_price(self, payload: dict, card_text: str) -> dict | None:
        return validate_price_classification(payload, card_text)

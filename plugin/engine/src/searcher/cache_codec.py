"""Round-trip Deal encoding for the search response cache."""

from __future__ import annotations

from src.domain.deal import Deal
from src.searcher.pricing import (
    BundleTerms,
    PriceKind,
    PriceQuote,
    ShippingQuote,
)


def encode_deal(deal: Deal) -> dict:
    """Serialise a Deal with all fields needed to reconstruct it."""
    quote = getattr(deal, "price_quote", None)
    data = {
        "url": deal.url,
        "title": deal.title,
        "price_eur": deal.price_eur,
        "currency": deal.currency,
        "condition": deal.condition,
        "category": deal.category,
        "site_name": deal.site_name,
        "metadata": dict(getattr(deal, "metadata", {}) or {}),
        "original_price": getattr(deal, "original_price", None),
        "original_currency": getattr(deal, "original_currency", "EUR"),
        "expert_score": getattr(deal, "expert_score", None),
        "expert_analysis": getattr(deal, "expert_analysis", ""),
    }
    if quote is not None and hasattr(quote, "as_dict"):
        data["price_quote"] = quote.as_dict()
    return data


def _quote_from_dict(raw: dict) -> PriceQuote | None:
    if not isinstance(raw, dict) or not raw:
        return None
    try:
        shipping_raw = raw.get("shipping") or {}
        bundle_raw = raw.get("bundle") or {}
        return PriceQuote(
            listed_price_eur=float(raw.get("listed_price_eur") or 0.0),
            effective_price_eur=float(raw.get("effective_price_eur") or 0.0),
            kind=PriceKind(str(raw.get("kind") or "unknown")),
            shipping=ShippingQuote(
                cost_eur=shipping_raw.get("cost_eur"),
                min_eur=shipping_raw.get("min_eur"),
                max_eur=shipping_raw.get("max_eur"),
                is_free=shipping_raw.get("is_free"),
                note=str(shipping_raw.get("note") or ""),
            ),
            bundle=BundleTerms(
                min_quantity=int(bundle_raw.get("min_quantity") or 1),
                total_price_eur=bundle_raw.get("total_price_eur"),
                note=str(bundle_raw.get("note") or ""),
            ),
            price_from=bool(raw.get("price_from", False)),
            price_max_eur=raw.get("price_max_eur"),
            regular_price_eur=raw.get("regular_price_eur"),
            trust=float(raw.get("trust") or 0.0),
            confidence=float(raw.get("confidence") or 0.0),
            evidence=tuple(raw.get("evidence") or ()),
            source=str(raw.get("source") or "regex"),
            warnings=tuple(raw.get("warnings") or ()),
        )
    except (TypeError, ValueError):
        return None


def decode_deal(data: dict, site_name: str | None = None) -> Deal:
    """Reconstruct a Deal (including nested PriceQuote) from cache data."""
    return Deal(
        url=str(data.get("url", "")),
        title=str(data.get("title", "")),
        price_eur=float(data.get("price_eur") or 0.0),
        currency=str(data.get("currency") or "EUR"),
        condition=str(data.get("condition") or "unknown"),
        category=str(data.get("category") or "general"),
        site_name=site_name or str(data.get("site_name") or ""),
        metadata=dict(data.get("metadata") or {}),
        original_price=data.get("original_price"),
        original_currency=str(data.get("original_currency") or "EUR"),
        price_quote=_quote_from_dict(data.get("price_quote") or {}),
        expert_score=data.get("expert_score"),
        expert_analysis=str(data.get("expert_analysis") or ""),
    )

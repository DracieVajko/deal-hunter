"""Shared concrete ``BaseAdapter.search`` scaffold knobs (offline).

The six forwarding adapters set class attributes instead of overriding
``search``; this pins the kwargs each one must pass to ``_search_cards``.
"""

import pytest

from src.searcher.adapters.aliexpress import AliExpressAdapter
from src.searcher.adapters.alza import AlzaAdapter
from src.searcher.adapters.amazon import AmazonAdapter
from src.searcher.adapters.backmarket import BackMarketAdapter
from src.searcher.adapters.bazos import BazosAdapter
from src.searcher.adapters.ebay import EbayAdapter
from src.searcher.adapters.facebook import FacebookAdapter
from src.searcher.adapters.lidl import LidlAdapter
from src.searcher.adapters.profile_adapter import ProfileAdapter

FORWARDING_ADAPTERS = [
    AliExpressAdapter,
    AlzaAdapter,
    AmazonAdapter,
    BackMarketAdapter,
    FacebookAdapter,
    LidlAdapter,
]

CUSTOM_SEARCH_ADAPTERS = [BazosAdapter, EbayAdapter, ProfileAdapter]


def _capture(adapter):
    captured = {}

    async def fake_search_cards(page, query, max_results=20, filters=None,
                                category="any", profile=None, **kwargs):
        captured["args"] = (page, query, max_results, filters, category, profile)
        captured["kwargs"] = kwargs
        return []

    adapter._search_cards = fake_search_cards
    return captured


def test_forwarding_adapters_do_not_override_search():
    for cls in FORWARDING_ADAPTERS:
        assert "search" not in cls.__dict__, cls.__name__


def test_custom_search_adapters_keep_their_override():
    for cls in CUSTOM_SEARCH_ADAPTERS:
        assert "search" in cls.__dict__, cls.__name__


@pytest.mark.asyncio
@pytest.mark.parametrize(
    "cls,expected",
    [
        (AlzaAdapter, {"first_timeout": 20000, "blocked_suffix": "", "wait_selector": None,
                       "navigate_kwargs": None}),
        (AmazonAdapter, {"first_timeout": 20000, "blocked_suffix": "", "wait_selector": None,
                         "navigate_kwargs": None}),
        (AliExpressAdapter, {"first_timeout": 30000, "blocked_suffix": "", "wait_selector": None,
                             "navigate_kwargs": None}),
        (BackMarketAdapter, {"first_timeout": 20000,
                             "blocked_suffix": "session cannot be scraped",
                             "wait_selector": None, "navigate_kwargs": None}),
        (FacebookAdapter, {"first_timeout": 20000, "blocked_suffix": "",
                           "wait_selector": '[role="feed"]',
                           "navigate_kwargs": {"wait_until": "networkidle", "timeout": 45000}}),
        (LidlAdapter, {"first_timeout": 30000, "blocked_suffix": "",
                       "wait_selector": "a.odsc-tile__link", "navigate_kwargs": None}),
    ],
)
async def test_search_knobs_reach_search_cards(cls, expected):
    adapter = cls()
    captured = _capture(adapter)

    assert await adapter.search(object(), "pc", max_results=5) == []

    assert captured["args"][1:] == ("pc", 5, None, "any", None)
    assert captured["kwargs"] == expected


def test_build_price_quote_uses_eur_original_price_fallback():
    from src.searcher.adapters.alza import AlzaAdapter
    from src.searcher.pricing import PriceQuote

    quote = AlzaAdapter().build_price_quote_from_card(
        100.0, original_price=150.0, original_currency="EUR", card_text="Item 100 EUR"
    )
    assert isinstance(quote, PriceQuote)
    assert quote.regular_price_eur == 150.0

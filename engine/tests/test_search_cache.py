"""Tests for search_cache.py (search response caching)."""

import time

from src.searcher.search_cache import SearchCache


def test_cache_set_and_get(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    deals = [{"url": "https://a/1", "title": "Item 1", "price_eur": 100.0}]
    cache.set("bazos", "Citroen eC3", deals, {"max_price": 20000})
    result = cache.get("bazos", "Citroen eC3", {"max_price": 20000})
    assert result == deals


def test_cache_miss_different_query(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {})
    assert cache.get("bazos", "Tesla Model 3", {}) is None


def test_cache_miss_different_site(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {})
    assert cache.get("alza", "Citroen eC3", {}) is None


def test_cache_miss_different_filters(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {"max_price": 20000})
    assert cache.get("bazos", "Citroen eC3", {"max_price": 10000}) is None


def test_cache_expiry(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=1)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {})
    assert cache.get("bazos", "Citroen eC3", {}) is not None
    time.sleep(1.1)
    assert cache.get("bazos", "Citroen eC3", {}) is None


def test_cache_empty_not_stored(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [], {})
    assert cache.get("bazos", "Citroen eC3", {}) is None


def test_cache_clear(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {})
    cache.set("alza", "Tesla", [{"url": "https://b/1"}], {})
    assert cache.clear() == 2
    assert cache.get("bazos", "Citroen eC3", {}) is None
    assert cache.get("alza", "Tesla", {}) is None


def test_cache_stats(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}, {"url": "https://a/2"}], {})
    stats = cache.stats()
    assert stats["entries"] == 1
    assert stats["total_deals"] == 2


def test_cache_key_stable_for_empty_filters(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    cache.set("bazos", "Citroen eC3", [{"url": "https://a/1"}], {})
    key1 = cache._cache_key("bazos", "Citroen eC3", {})
    key2 = cache._cache_key("bazos", "Citroen eC3", {})
    assert key1 == key2


def test_cache_key_stable_for_populated_filters(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    filters = {"max_price": 20000, "condition": "used"}
    key1 = cache._cache_key("bazos", "Citroen eC3", filters)
    key2 = cache._cache_key("bazos", "Citroen eC3", filters)
    assert key1 == key2


def test_cache_key_includes_extras(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    key1 = cache._cache_key("bazos", "Citroen eC3", {"power_kw": "83"})
    key2 = cache._cache_key("bazos", "Citroen eC3", {"power_kw": "90"})
    assert key1 != key2


def test_cache_key_includes_site_and_query(tmp_path):
    cache = SearchCache(cache_dir=str(tmp_path / "cache"), ttl_seconds=3600)
    key1 = cache._cache_key("bazos", "Citroen eC3", {})
    key2 = cache._cache_key("alza", "Citroen eC3", {})
    key3 = cache._cache_key("bazos", "Tesla Model 3", {})
    assert key1 != key2
    assert key1 != key3


def test_deal_cache_codec_round_trips_full_shape():
    from src.searcher.adapters.base import Deal
    from src.searcher.cache_codec import decode_deal, encode_deal
    from src.searcher.pricing import PriceKind, ShippingQuote, build_price_quote

    deal = Deal(
        url="https://a/1",
        title="Mini PC",
        price_eur=120.0,
        condition="new",
        category="electronics",
        site_name="alza",
        metadata={"brand": "Lenovo"},
        original_price=120.0,
        original_currency="EUR",
    )
    deal.price_quote = build_price_quote(
        120.0,
        kind=PriceKind.PROMO,
        shipping=ShippingQuote(cost_eur=5.0),
        regular_price_eur=150.0,
    )
    encoded = encode_deal(deal)
    restored = decode_deal(encoded, site_name="alza")
    assert restored.title == deal.title
    assert restored.metadata == {"brand": "Lenovo"}
    assert restored.price_quote is not None
    assert restored.price_quote.kind == PriceKind.PROMO
    assert restored.price_quote.shipping.cost_eur == 5.0
    assert restored.price_quote.effective_price_eur == deal.price_quote.effective_price_eur
    assert restored.price_quote.regular_price_eur == 150.0


def test_deal_cache_codec_accepts_legacy_minimal_dict():
    from src.searcher.cache_codec import decode_deal

    restored = decode_deal({"url": "https://old/1", "title": "Old", "price_eur": 10.0})
    assert restored.url == "https://old/1"
    assert restored.price_quote is None

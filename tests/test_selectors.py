"""Selector catalogue and price parsing tests."""

from __future__ import annotations

from src.searcher.selectors import DEFAULT_SELECTORS, SELECTORS, _extract_price, get_selectors


def test_selectors_have_required_fields_and_known_sites():
    required = {"listing", "title", "price", "link"}
    for site_id, selectors in SELECTORS.items():
        missing = required - selectors.keys()
        assert not missing, f"{site_id} missing {missing}"
    assert {"alza", "bazos", "ebay", "facebook"} <= SELECTORS.keys()


def test_get_selectors_is_case_insensitive_and_falls_back():
    assert get_selectors("ALZA") == SELECTORS["alza"]
    assert get_selectors("unknown-site") is DEFAULT_SELECTORS


def test_extract_price_handles_european_and_decimal_formats():
    assert _extract_price("1 299,50 €") == 1299.50
    assert _extract_price("1.299,50 €") == 1299.50
    assert _extract_price("1,299.50 EUR") == 1299.50
    assert _extract_price("8900") == 8900.0
    assert _extract_price("") is None
    assert _extract_price("na vyžiadanie") is None

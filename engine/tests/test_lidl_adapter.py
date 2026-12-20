"""Lidl tile parsing: the link text carries title and price."""

from __future__ import annotations

import pytest

from src.searcher.adapters.lidl import LidlAdapter


class _Link:
    def __init__(self, text: str, href: str = "/p/termostat/p800011108#tracking") -> None:
        self.text = text
        self.href = href

    async def get_attribute(self, name: str) -> str:
        assert name == "href"
        return self.href

    async def inner_text(self) -> str:
        return self.text


class _FullTitle:
    def __init__(self, title: str) -> None:
        self.title = title

    async def get_attribute(self, name: str) -> str:
        assert name == "fulltitle"
        return self.title


class _Tile:
    def __init__(self, text: str, fulltitle: str | None = None) -> None:
        self.link = _Link(text)
        self.fulltitle = _FullTitle(fulltitle) if fulltitle is not None else None

    async def query_selector(self, selector: str):
        if selector == "a.odsc-tile__link":
            return self.link
        if selector == "[fulltitle]":
            return self.fulltitle
        return None


@pytest.mark.asyncio
async def test_tile_uses_fulltitle_and_link_price():
    deal = await LidlAdapter().extract_deal(None, _Tile(
        "Termostat výhrevného telesa, 3 kusy pre 47.99 EUR",
        fulltitle="TRONIC® Termostat výhrevného telesa, 3 kusy",
    ))
    assert deal is not None
    assert deal.price_eur == 47.99
    assert deal.title == "TRONIC® Termostat výhrevného telesa, 3 kusy"
    assert deal.url == "https://www.lidl.sk/p/termostat/p800011108"
    assert deal.condition == "new"


@pytest.mark.asyncio
async def test_tile_falls_back_to_the_link_title():
    deal = await LidlAdapter().extract_deal(None, _Tile(
        "Kozubový ventilátor pre 14.99 EUR",
    ))
    assert deal is not None
    assert deal.title == "Kozubový ventilátor"
    assert deal.price_eur == 14.99


@pytest.mark.asyncio
async def test_tile_without_a_price_is_skipped():
    assert await LidlAdapter().extract_deal(None, _Tile("Niečo bez ceny")) is None

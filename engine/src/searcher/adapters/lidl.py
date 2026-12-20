"""Lidl.sk online-shop adapter.

Lidl renders its search grid on the client, so the tiles are read from the
hydrated DOM: ``li[id^="grid-item-"]`` holds one product and
``a.odsc-tile__link`` carries both the title and the price in its text
("Termostat výhrevného telesa, 3 kusy pre 47.99 EUR"). The gridbox exposes the
clean title as ``fulltitle``; the link is the fallback.
"""

import logging
import re
from typing import ClassVar
from urllib.parse import quote_plus

from playwright.async_api import Page

from src.searcher.filters import SearchFilters
from src.searcher.site_profiles import SiteProfile

from .base import BaseAdapter, Deal, safe_extract

logger = logging.getLogger(__name__)

_PRICE_IN_TEXT = re.compile(r"\bpre\s+([\d\s.,]+)\s*EUR\b", re.IGNORECASE)


class LidlAdapter(BaseAdapter):
    name = "lidl"
    base_url = "https://www.lidl.sk"
    supported_conditions: ClassVar[list[str]] = ["new"]
    supported_categories: ClassVar[list[str]] = [
        "electronics", "appliances", "home", "hobby", "general",
    ]
    seller_type = "retailer"
    has_warranty = True
    warranty_note = "New items carry the manufacturer warranty."
    results_selector = "a.odsc-tile__link"
    item_selector = 'li[id^="grid-item-"]'

    async def search(
        self,
        page: Page,
        query: str,
        max_results: int = 20,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
    ) -> list[Deal]:
        return await self._search_cards(
            page, query, max_results, filters, category, profile,
            # The grid renders skeleton tiles first; wait for a hydrated link,
            # not just the tile, or extraction runs while every card is empty.
            wait_selector="a.odsc-tile__link",
            first_timeout=30000,
        )

    def default_search_url(self, query: str) -> str:
        return f"{self.base_url}/q/search?q={quote_plus(query)}"

    @safe_extract
    async def extract_deal(self, page: Page, element) -> Deal | None:
        link_el = await element.query_selector("a.odsc-tile__link")
        if link_el is None:
            return None
        href = await link_el.get_attribute("href")
        text = " ".join((await link_el.inner_text()).split())
        if not href or not text:
            return None

        title_el = await element.query_selector("[fulltitle]")
        title = (await title_el.get_attribute("fulltitle")) if title_el else ""
        title = " ".join((title or "").split())
        price_text = text
        if not title:
            title = _PRICE_IN_TEXT.split(text)[0].strip()

        match = _PRICE_IN_TEXT.search(price_text)
        parsed = self.parse_price_with_currency(match.group(1)) if match else None
        if not title or parsed is None:
            return None
        price_eur, original_price, original_currency = parsed

        url = href.split("#")[0]
        if not url.startswith("http"):
            url = f"{self.base_url}{url}"

        return Deal(
            url=url,
            title=title,
            price_eur=price_eur,
            condition="new",
            category="general",
            site_name=self.name,
            metadata={
                "source": "lidl",
                "original_price": original_price,
                "original_currency": original_currency,
                "card_text": text[:2000],
            },
            original_price=original_price,
            original_currency=original_currency,
            price_quote=self.build_price_quote_from_card(
                price_eur,
                original_price=original_price,
                original_currency=original_currency,
                card_text=text,
            ),
        )

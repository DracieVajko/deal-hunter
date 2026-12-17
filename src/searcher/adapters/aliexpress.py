"""AliExpress marketplace adapter.

Notes:
  - AliExpress blocks automated scraping aggressively; official Affiliate API
    is the supported route. This adapter is a best-effort attempt for
    manual/investigation runs only.
  - Requires logged-in session for meaningful results.
"""

import logging
from typing import ClassVar
from urllib.parse import quote_plus

from playwright.async_api import Error as PlaywrightError
from playwright.async_api import Page

from src.searcher.filters import SearchFilters
from src.searcher.site_profiles import SiteProfile

from .base import BaseAdapter, Deal, SiteBlockedError

logger = logging.getLogger(__name__)


class AliExpressAdapter(BaseAdapter):
    name = "aliexpress"
    base_url = "https://www.aliexpress.com"
    requires_login = True
    supported_conditions: ClassVar[list[str]] = ["new"]
    supported_categories: ClassVar[list[str]] = [
        "electronics",
        "appliances",
        "auto",
        "general",
        "home",
        "hobby",
    ]
    seller_type = "marketplace"
    has_warranty = False
    warranty_note = "AliExpress buyer protection only; no manufacturer warranty."
    results_selector = '[data-component="product-card"], .list--gallery--34TropR, ._3t7zg'
    item_selector = '[data-component="product-card"], .list--gallery--34TropR > a, ._3t7zg > a'

    async def search(
        self,
        page: Page,
        query: str,
        max_results: int = 20,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
    ) -> list[Deal]:
        try:
            await self._goto_search(page, query, filters, category, profile)
        except PlaywrightError as e:
            logger.debug(f"[{self.name}] Navigation error: {e}")
            return []

        blocked = await self.detect_block(page)
        if blocked:
            raise SiteBlockedError(f"{self.name}: {blocked}")  # noqa: TRY003

        try:
            await page.wait_for_selector(self.item_selector, timeout=30000)
        except PlaywrightError as e:
            logger.debug(f"[{self.name}] results not found: {e}")
            return []

        applied = await self._apply_filters(page, filters, profile)
        if applied:
            try:
                await page.wait_for_selector(self.item_selector, timeout=10000)
            except PlaywrightError as e:
                logger.debug(f"[{self.name}] filtered results not found: {e}")
                return []

        deals = []
        for el in (await page.query_selector_all(self.item_selector))[:max_results]:
            deal = await self.extract_deal(page, el)
            if deal:
                deals.append(deal)
        return deals

    def default_search_url(self, query: str) -> str:
        return f"{self.base_url}/wholesale?SearchText={quote_plus(query)}"

    async def extract_deal(self, page: Page, element) -> Deal | None:
        try:
            # AliExpress has varying DOM structures; try multiple selectors
            title_el = (
                await element.query_selector(
                    '[data-component="product-card-title"], ._3eC3x, .product-title, h3'
                )
                or await element.query_selector("a")
            )
            price_el = (
                await element.query_selector(
                    '[data-component="product-card-price"], ._1F2jZ, .price, [class*="price"]'
                )
            )
            link_el = await element.query_selector('a[href*="/item/"]') or await element.query_selector("a")

            if not title_el or not price_el or not link_el:
                return None

            title = " ".join((await title_el.inner_text()).split())
            parsed = self.parse_price_with_currency(await price_el.inner_text())
            if not title or parsed is None:
                return None
            price_eur, original_price, original_currency = parsed

            url = await link_el.get_attribute("href")
            if not url:
                return None
            if not url.startswith("http"):
                url = f"{self.base_url}{url}"

            # Clean URL - remove tracking parameters
            url = url.split("?")[0] if "?" in url else url

            full_text = " ".join((await element.inner_text()).split())

            return Deal(
                url=url,
                title=title,
                price_eur=price_eur,
                condition="new",
                category="electronics",
                site_name=self.name,
                metadata={
                    "source": "aliexpress",
                    "original_price": original_price,
                    "original_currency": original_currency,
                    "card_text": full_text[:2000],
                },
                original_price=original_price,
                original_currency=original_currency,
                price_quote=self.build_price_quote_from_card(
                    price_eur,
                    original_price=original_price,
                    original_currency=original_currency,
                    card_text=full_text,
                ),
            )
        except (PlaywrightError, ValueError, AttributeError, TypeError) as e:
            logger.debug(f"[{self.name}] Extract error: {e}")
            return None
import logging
from abc import ABC, abstractmethod
from functools import wraps
from typing import TYPE_CHECKING, ClassVar, Literal

from playwright.async_api import ElementHandle, Page
from playwright.async_api import Error as PlaywrightError

from src.config.models import Category, Condition
from src.domain.deal import Deal
from src.searcher.currency import merge_rates, parse_price_detail
from src.searcher.filters import SearchFilters
from src.searcher.site_profiles import SiteProfile
from src.text.normalize import fold

if TYPE_CHECKING:
    from src.searcher.pricing import PriceQuote

# Re-exported for the documented adapter plugin contract:
# adapters import ``Deal`` from here.
__all__ = ["BaseAdapter", "Deal", "SiteBlockedError", "classify_condition", "safe_extract"]


class SiteBlockedError(RuntimeError):
    """Raised when a site serves an anti-bot / challenge page instead of results."""


logger = logging.getLogger(__name__)


def safe_extract(method):
    """Wrap an adapter ``extract_deal`` so DOM errors return None loudly in debug."""

    @wraps(method)
    async def wrapper(self, *args, **kwargs):
        try:
            return await method(self, *args, **kwargs)
        except (PlaywrightError, ValueError, AttributeError, TypeError) as exc:
            logger.debug(f"[{self.name}] Extract error: {exc}")
            return None

    return wrapper


_CONDITION_MARKERS = {
    "refurbished": ("refurbished", "renewed", "repasovan", "rekonstruovan", "generaluberholt"),
    "open_box": ("open box", "opened", "openbox", "rozbalen"),
    "used": ("used", "gebraucht", "pouzit", "bazar"),
    "new": ("new", "novy", "nove", "neu"),
}


def classify_condition(
    text: str,
    *,
    order: tuple[str, ...] = ("refurbished", "open_box", "used", "new"),
    default: str = "unknown",
) -> str:
    """Classify listing condition from folded text using one marker table.

    Adapters choose their own precedence (*order*) and fallback (*default*)
    while sharing the alias vocabulary and folding policy.
    """
    normalized = fold(text).lower()
    for condition in order:
        if any(marker in normalized for marker in _CONDITION_MARKERS.get(condition, ())):
            return condition
    return default


class BaseAdapter(ABC):
    """Abstract adapter for a single marketplace/site."""

    name: str = ""           # e.g., "alza"
    base_url: str = ""       # e.g., "https://www.alza.sk"
    requires_login: bool = False
    # Currency the shop lists prices in. Overridden per site when the same
    # adapter serves several markets (Alza SK vs. Alza CZ).
    currency: str = "EUR"
    supported_conditions: ClassVar[list[str]] = ["new", "used", "refurbished", "open_box"]
    supported_categories: ClassVar[list[str]] = ["electronics", "appliances", "auto", "general", "home", "hobby"]

    # Warranty / seller trust metadata. These are the deciding factors when
    # choosing between a cheap classifieds listing and a slightly dearer
    # retailer open-box item with a real warranty.
    seller_type: str = "retailer"  # retailer | marketplace | classifieds | auction
    has_warranty: bool = False     # true when the seller is a retailer/official
    warranty_note: str = ""        # human-readable caveat for the user

    # Selectors for doctor diagnostics
    results_selector: str = ""      # Main results container selector
    item_selector: str = ""         # Individual item selector

    # Search-scaffold knobs for the shared concrete ``search`` below.
    # Adapters that only forward to ``_search_cards`` set these instead of
    # overriding ``search``. A ``None`` wait selector waits for item_selector.
    search_first_timeout: ClassVar[int] = 20000
    search_blocked_suffix: ClassVar[str] = ""
    search_navigate_kwargs: ClassVar[dict | None] = None
    search_wait_selector: ClassVar[str | None] = None
    search_wait_on_results: ClassVar[bool] = False

    def __init__(
        self,
        base_url: str | None = None,
        currency: str | None = None,
        enrich_limit: int | None = None,
        rates: dict[str, float] | None = None,
    ):
        """Allow a site entry to override the adapter's default country domain.

        The currency can be overridden too, because one adapter can serve
        several markets (Alza SK quotes in EUR, Alza CZ in CZK).
        """
        self.base_url = (base_url or type(self).base_url).rstrip("/")
        self.currency = (currency or type(self).currency or "EUR").upper()
        # Detail pages fetched per search; defaults to one full page of results.
        self.enrich_limit = enrich_limit or 20
        # Explicit conversion table (config search.currency_rates merged over defaults).
        self.rates = merge_rates(rates) if rates is not None else None

    async def search(
        self,
        page: Page,
        query: str,
        max_results: int = 20,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
    ) -> list[Deal]:
        """Execute search on the site, return list of Deal objects."""
        wait_selector = (
            self.results_selector if self.search_wait_on_results else self.search_wait_selector
        )
        return await self._search_cards(
            page,
            query,
            max_results,
            filters,
            category,
            profile,
            navigate_kwargs=self.search_navigate_kwargs,
            wait_selector=wait_selector,
            first_timeout=self.search_first_timeout,
            blocked_suffix=self.search_blocked_suffix,
        )

    def default_search_url(self, query: str) -> str:
        """Adapter-specific URL used when no profile supplies one."""
        return ""

    async def _search_cards(
        self,
        page: Page,
        query: str,
        max_results: int = 20,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
        *,
        navigate_kwargs: dict | None = None,
        wait_selector: str | None = None,
        first_timeout: int = 20000,
        filter_timeout: int = 10000,
        blocked_suffix: str = "",
    ) -> list[Deal]:
        """Shared search scaffold: navigate, block-check, wait, filter, extract."""
        await self._navigate(
            page, query, filters, category, profile, **(navigate_kwargs or {})
        )
        blocked = await self.detect_block(page)
        if blocked:
            suffix = f" ({blocked_suffix})" if blocked_suffix else ""
            raise SiteBlockedError(f"{self.name}: {blocked}{suffix}")  # noqa: TRY003

        selector = wait_selector or self.item_selector
        if selector:
            try:
                await page.wait_for_selector(selector, timeout=first_timeout)
            except PlaywrightError as exc:
                logger.warning("[%s] results not found: %s", self.name, exc)
                raise

        applied = await self._apply_filters(page, filters, profile)
        if applied and selector:
            try:
                await page.wait_for_selector(selector, timeout=filter_timeout)
            except PlaywrightError as exc:
                logger.warning("[%s] filtered results not found: %s", self.name, exc)
                raise

        elements = (
            await page.query_selector_all(self.item_selector)
            if self.item_selector
            else []
        )
        deals: list[Deal] = []
        for element in elements[:max_results]:
            # One guard for every adapter: a broken card must not abort the page.
            try:
                deal = await self.extract_deal(page, element)
            except (PlaywrightError, ValueError, AttributeError, TypeError) as exc:
                logger.debug("[%s] Extract error: %s", self.name, exc)
                deal = None
            if deal is not None:
                deals.append(deal)
        return deals

    async def _navigate(
        self,
        page: Page,
        query: str,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
        **kwargs,
    ) -> bool:
        """Go to the search URL; propagate PlaywrightError so failures surface."""
        try:
            await self._goto_search(page, query, filters, category, profile, **kwargs)
            return True
        except PlaywrightError as exc:
            logger.warning(f"[{self.name}] Navigation error: {exc}")
            raise

    async def _goto_search(
        self,
        page: Page,
        query: str,
        filters: SearchFilters | None = None,
        category: str = "any",
        profile: SiteProfile | None = None,
        *,
        wait_until: Literal["commit", "domcontentloaded", "load", "networkidle"] = "domcontentloaded",
        timeout: int = 30000,  # noqa: ASYNC109 - Playwright wants milliseconds
    ) -> str | None:
        """Navigate to a profile URL when available, otherwise the adapter URL."""
        url: str | None = None
        if profile is not None:
            from src.searcher.filter_engine import FilterEngine

            url = FilterEngine.build_search_url(profile, query, category, filters)
        if not url:
            url = self.default_search_url(query)
        if not url:
            return None
        await page.goto(url, wait_until=wait_until, timeout=timeout)
        return url

    async def _apply_filters(
        self,
        page: Page,
        filters: SearchFilters | None = None,
        profile: SiteProfile | None = None,
    ) -> list[str]:
        """Apply profile UI filters; no profile means no-op."""
        if profile is None or filters is None:
            return []
        from src.searcher.filter_engine import FilterEngine

        return await FilterEngine.apply_ui(page, profile, filters)

    @abstractmethod
    async def extract_deal(self, page: Page, element: ElementHandle) -> Deal | None:
        """Extract Deal from a single result element on search results page."""
        ...

    def matches_condition(self, condition: Condition | str) -> bool:
        return condition == Condition.ANY or condition in self.supported_conditions

    def matches_category(self, category: Category | str) -> bool:
        return category == Category.ANY or category in self.supported_categories

    async def detect_block(self, page: Page) -> str | None:
        """Return a human-readable reason if the page is an anti-bot interstitial.

        Adapters call this right after navigation so a hard block fails fast
        instead of waiting out the full selector timeout. Delegates to the
        shared detector in :mod:`src.searcher.anti_bot` so adapters and the
        Playwright searcher use one marker list and one unreadable-page policy.
        """
        from src.searcher.anti_bot import detect_block as detect_anti_bot_block

        return await detect_anti_bot_block(page)

    def parse_price_with_currency(self, text: str) -> tuple[float, float, str] | None:
        """Parse *text* into ``(price_eur, original_amount, currency)``.

        The adapter's own currency is used when the price text carries no
        symbol, which is the normal case on Czech portals.
        """
        detail = parse_price_detail(text, self.currency, self.rates)
        if detail is None:
            return None
        original, eur, currency = detail
        return eur, original, currency

    def build_price_quote_from_card(
        self,
        price_eur: float,
        *,
        original_price: float | None = None,
        original_currency: str = "EUR",
        card_text: str = "",
    ) -> "PriceQuote":
        """Build a PriceQuote from the card's extracted data.

        Uses deterministic regex extraction (extract_price_signals) to detect
        shipping, bundles, price ranges, promos, etc. from the card text. When
        the signals did not find a regular price and *original_price* is an EUR
        amount above the listed price, use it as the regular price.
        """
        from src.searcher.pricing import build_price_quote, extract_price_signals

        signals = extract_price_signals(card_text, price_eur, original_currency, rates=self.rates)
        regular_price_eur = signals.regular_price_eur
        if (
            regular_price_eur is None
            and original_price is not None
            and original_currency.upper() == "EUR"
            and original_price > price_eur
        ):
            regular_price_eur = original_price
        return build_price_quote(
            price_eur,
            kind=signals.kind,
            shipping=signals.shipping,
            bundle=signals.bundle,
            price_from=signals.price_from,
            price_max_eur=signals.price_max_eur,
            regular_price_eur=regular_price_eur,
            evidence=signals.evidence,
            source="regex",
            confidence=signals.confidence,
            warnings=signals.warnings,
        )


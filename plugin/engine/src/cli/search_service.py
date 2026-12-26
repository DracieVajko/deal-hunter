"""Shared search pipeline for all CLI search commands.

Encapsulates the logic previously duplicated across ``run_search``,
``_diamond_search_async``, and ``_search_async`` so a single change covers
all entry points.

Class dependencies (LLMClient, StorageManager, BrowserManager,
ResultProcessor, PlaywrightSearcher) are accepted as parameters so tests can
monkeypatch them in the caller's module.
"""

from __future__ import annotations

import logging
from dataclasses import dataclass
from typing import Any, Callable

from src.browser.manager import BrowserManager
from src.config.models import AppConfig
from src.domain.deal import Deal
from src.llm.client import LLMClient
from src.notifications.manager import NotificationManager
from src.output.processor import ResultProcessor
from src.searcher.filters import SearchFilters
from src.searcher.site_selection import SitePlan
from src.storage.manager import StorageManager

logger = logging.getLogger(__name__)


@dataclass
class SearchContext:
    """Shared resources for one search cycle."""

    config: AppConfig
    llm: LLMClient
    storage: StorageManager
    browser_mgr: BrowserManager
    processor: ResultProcessor


@dataclass
class SearchResult:
    """Outcome of one search cycle."""

    deals: list[Deal]
    sites: list[str]
    json_path: str | None
    md_path: str | None
    results_dir: str
    site_plan: SitePlan | None = None
    ranking_notice: str = ""


def build_notification_manager(config: AppConfig) -> NotificationManager:
    """Build a NotificationManager with console channel plus any configured channels."""
    import os

    from src.notifications.channels.console import ConsoleChannel
    from src.notifications.channels.discord import DiscordChannel
    from src.notifications.channels.email import EmailChannel
    from src.notifications.channels.system import SystemChannel
    from src.notifications.channels.webhook import WebhookChannel
    from src.notifications.manager import NotificationManager

    nm = NotificationManager(
        cooldown_seconds=config.notifications.default_cooldown_seconds
    )
    nm.add_channel(ConsoleChannel())
    for ch in config.notifications.channels:
        ctype = (ch.type or "console").lower()
        try:
            if ctype == "console":
                nm.add_channel(ConsoleChannel(name=ch.name or "console"))
            elif ctype == "system":
                nm.add_channel(SystemChannel(name=ch.name or "system"))
            elif ctype == "webhook":
                url = (
                    ch.settings.get("url")
                    or ch.settings.get("webhook_url")
                    or os.environ.get("ADS_WEBHOOK_URL", "")
                )
                if url:
                    nm.add_channel(WebhookChannel(name=ch.name or "webhook", url=url))
            elif ctype == "email":
                nm.add_channel(EmailChannel(name=ch.name or "email"))
            elif ctype == "discord":
                url = (
                    ch.settings.get("webhook_url")
                    or os.environ.get("ADS_DISCORD_WEBHOOK_URL", "")
                )
                if url:
                    nm.add_channel(DiscordChannel(name=ch.name or "discord", webhook_url=url))
        except Exception as exc:  # noqa: BLE001 - a misconfigured channel must not break the run
            logger.warning("Failed to add notification channel %s: %s", ctype, exc)
    return nm


async def build_context(
    config,
    brand_filter: str | None = None,
    llm_class: Any = None,
    storage_class: Any = None,
    browser_manager_class: Any = None,
    processor_class: Any = None,
) -> SearchContext:
    """Build shared resources from config, injecting injectable classes."""
    from src.searcher.deal_strategy import SearcherDealStrategy

    if llm_class is None:
        from src.llm.client import LLMClient
        llm = LLMClient(config, deal_strategy=SearcherDealStrategy())
    elif getattr(llm_class, "__name__", "") == "LLMClient":
        llm = llm_class(config, deal_strategy=SearcherDealStrategy())
    else:
        llm = llm_class(config)
    if storage_class is None:
        from src.storage.manager import StorageManager as storage_class
    if browser_manager_class is None:
        from src.browser.manager import BrowserManager as browser_manager_class
    if processor_class is None:
        from src.output.processor import ResultProcessor as processor_class
    storage = storage_class(config.storage.db_path)
    browser_mgr = browser_manager_class(config)
    processor = processor_class(config, llm, brand_filter=brand_filter)
    return SearchContext(config, llm, storage, browser_mgr, processor)


async def _price_alerts(
    storage: StorageManager, urls: set[str] | None = None
) -> list[dict]:
    """Run price-drop, new-low, and fake-promo checks for one run.

    ``urls`` scopes the result to the listings this run actually saw. Without
    it every historical alert in the database was attached to every report
    (and to the tool reply), which grew without bound and buried the result.
    """
    alerts: list[dict] = []
    try:
        from src.intelligence.price_tracker import PriceTracker

        tracker = PriceTracker(storage)
        objects: list = []
        objects.extend(tracker.check_price_drops(threshold_pct=5.0, days=7))
        objects.extend(tracker.check_new_lows(days=30))
        objects.extend(tracker.check_fake_promos(threshold_pct=30.0, days=30))
        seen: set[tuple[str, str]] = set()
        for a in objects:
            metadata = a.metadata if isinstance(a.metadata, dict) else {}
            url = str(metadata.get("url") or "")
            if urls is not None and url not in urls:
                continue
            key = (a.title, url)
            if key in seen:
                continue
            seen.add(key)
            alerts.append(
                {
                    "title": a.title,
                    "message": a.message,
                    "severity": a.severity,
                    "metadata": a.metadata,
                }
            )
        if len(alerts) > 50:
            logger.warning("Keeping 50 of %d price alerts for this run", len(alerts))
            alerts = alerts[:50]
    except Exception as exc:  # noqa: BLE001 - best-effort stage must not lose the run
        logger.warning("Price tracking unavailable: %s", exc)
    return alerts


async def _evaluate_alert_rules(config: AppConfig, storage: StorageManager) -> None:
    """Evaluate user-configurable alert rules."""
    try:
        from src.intelligence.price_tracker import AlertRuleEngine

        engine = AlertRuleEngine(storage, build_notification_manager(config))
        await engine.evaluate_rules()
    except Exception as exc:  # noqa: BLE001 - best-effort stage must not lose the run
        logger.warning("Alert rules unavailable: %s", exc)


async def run_pipeline(
    prompt: str,
    condition: str,
    category: str,
    filters: SearchFilters,
    sites: list[str] | None,
    ctx: SearchContext,
    *,
    diamond: bool = False,
    output_dir: str | None = None,
    on_sites: Callable[[list[str]], None] | None = None,
    searcher_class=None,
) -> SearchResult:
    """Single shared search pipeline.

    All CLI search commands route through here. Steps:
    1. Open browser and search sites
    2. Prune missing deals, save new ones
    3. Run price-tracking and alert-rule checks
    4. Save JSON/Markdown results
    """
    if searcher_class is None:
        from src.searcher.playwright_searcher import PlaywrightSearcher as searcher_class

    async with searcher_class(
        ctx.config,
        ctx.llm,
        ctx.storage,
        ctx.browser_mgr,
    ) as searcher:
        try:
            if diamond:
                from src.agents.pipeline import DiamondPipeline

                pipeline = DiamondPipeline(ctx.config, ctx.llm)
                deals = await pipeline.run(
                    searcher, prompt, condition, category, filters
                )
                site_plan = searcher.site_plan
            else:
                captured: list[str] = []

                def _capture(names: list[str]) -> None:
                    for name in names:
                        if name not in captured:
                            captured.append(name)
                    if on_sites:
                        on_sites(list(names))

                deals = await searcher.search(
                    prompt,
                    condition,
                    category,
                    filters,
                    on_sites=_capture,
                    sites=sites,
                )
                site_plan = searcher.site_plan
                sites = captured
        finally:
            await ctx.browser_mgr.close()

    # Prune only what this run could have seen: the shops it actually searched.
    searched_sites = list(sites) if isinstance(sites, (list, tuple)) else []
    ctx.storage.prune_missing(
        max_age_days=ctx.config.search.prune_after_days or 30,
        sites=searched_sites or None,
    )

    # Save new deals
    for deal in deals:
        ctx.storage.save_deal(deal)

    # Price tracking alerts, scoped to what this run actually saw.
    alerts = await _price_alerts(ctx.storage, {deal.url for deal in deals})

    # Alert rules
    await _evaluate_alert_rules(ctx.config, ctx.storage)

    # Save results
    target_dir = output_dir or ctx.config.output.directory
    if alerts:
        saved = await ctx.processor.save_results(
            deals,
            target_dir,
            prompt=prompt,
            site_plan=site_plan,
            price_alerts=alerts,
        )
    else:
        saved = await ctx.processor.save_results(
            deals,
            target_dir,
            prompt=prompt,
            site_plan=site_plan,
        )
    if hasattr(saved, "json_path"):
        json_path, md_path = saved.json_path, saved.md_path
        reported_deals = [analysis.deal for analysis in saved.relevant]
    else:  # a test double may still return the old (json_path, md_path) tuple
        json_path, md_path = saved
        reported_deals = deals

    # The report holds the analysed, filtered list; reporting the raw scrape
    # count here made "Found 20 deals" disagree with the 10 in the report.
    return SearchResult(
        deals=reported_deals,
        sites=list(sites) if sites else [],
        json_path=json_path,
        md_path=md_path,
        results_dir=target_dir,
        ranking_notice=getattr(saved, "ranking_notice", ""),
        site_plan=site_plan,
    )

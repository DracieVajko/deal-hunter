"""Search workflow commands: ask, run, search, diamond-search, discover-web."""

from __future__ import annotations

import asyncio
import logging
import os
from collections.abc import Callable
from dataclasses import dataclass

import typer

from src.browser.manager import BrowserManager
from src.cli.config_bridge import _load_config
from src.cli.search_service import build_context, run_pipeline
from src.config.models import Category, Condition
from src.llm.client import LLMClient
from src.output.domains import DOMAIN_REGISTRY, get
from src.output.processor import ResultProcessor
from src.searcher.deal_strategy import SearcherDealStrategy
from src.searcher.filters import (
    CATEGORIES,
    ResolvedRequest,
    SearchFilters,
    filters_from_mapping,
    from_cli,
    merge_filters,
    resolve_request,
)
from src.searcher.playwright_searcher import PlaywrightSearcher
from src.storage.manager import StorageManager

logger = logging.getLogger(__name__)


async def _resolve_runtime_filters(
    config,
    prompt: str,
    llm,
    min_price=None,
    max_price=None,
    condition=None,
    brand=None,
    location=None,
    shipping=None,
    seller_type=None,
    sort=None,
    extra_filters=None,
) -> ResolvedRequest:
    """Merge config defaults, prompt extraction and CLI values (CLI wins).

    The merged filters come back inside a ``ResolvedRequest`` together with
    the category the model proposed for the prompt (``None`` when nothing
    usable arrived), so commands that pin their own category can ignore it.
    """
    config_filters = filters_from_mapping(config.search.default_filters)
    cli_filters = from_cli(
        min_price=min_price,
        max_price=max_price,
        condition=condition,
        brand=brand,
        location=location,
        shipping=shipping,
        seller_type=seller_type,
        sort=sort,
        extra_filters=extra_filters,
    )
    prompt_request = await resolve_request(prompt, SearchFilters(), llm)
    merged = merge_filters(
        merge_filters(config_filters, prompt_request.filters), cli_filters
    ).validate()
    return ResolvedRequest(filters=merged, category=prompt_request.category)


def _validate_category_arg(category: str | None) -> None:
    """Reject a misspelt --category early, listing what is allowed."""
    if category is not None and category not in (*CATEGORIES, Category.ANY):
        msg = (
            f"unknown category '{category}'. Allowed: any, "
            + ", ".join(CATEGORIES)
        )
        raise ValueError(msg)


def _available_llm_backends(config) -> list[str]:
    """Return the LLM backends that are configured and usable."""
    backends: list[str] = []
    if config.llm.local:
        backends.append("local")
    cloud_ok = False
    for api in config.llm.api_fallback:
        if os.environ.get(api.api_key_env, ""):
            cloud_ok = True
            break
    if cloud_ok:
        backends.append("cloud")
    return backends


def _split_sites(raw: str | None) -> list[str] | None:
    """Parse a comma-separated --sites value."""
    if not raw:
        return None
    values = [part.strip() for part in raw.split(",") if part.strip()]
    return values or None


def ask(
    country: str | None = typer.Option(None, "--country", help="Market; asked when omitted"),
    max_sites: int | None = typer.Option(None, "--max-sites", help="Optional cap; omit for all suitable shops"),
    sites: str | None = typer.Option(None, "--sites", help="Comma-separated shop ids; overrides automatic selection"),
    debug: bool = typer.Option(False, "--debug", "-d", help="Verbose LLM provider diagnostics"),
):
    """Prompt-only search: describe what you want, the app infers the rest."""
    if debug:
        logging.basicConfig(level=logging.DEBUG, format='%(name)s: %(message)s')
    asyncio.run(_ask_async(country, max_sites, _split_sites(sites), debug))


async def _ask_async(
    country: str | None,
    max_sites: int | None,
    sites: list[str] | None = None,
    debug: bool = False,
) -> None:
    config = _load_config()
    if debug:
        logging.basicConfig(level=logging.DEBUG, format='%(name)s: %(message)s')

    typer.echo("")
    typer.echo("Auto Deal Searcher - prompt-only search")
    typer.echo("-" * 40)

    prompt = typer.prompt("What are you looking for?").strip()
    while not prompt:
        prompt = typer.prompt("Please type a description of what you want.").strip()

    backends = _available_llm_backends(config)
    llm_mode = None
    if len(backends) >= 2:
        typer.echo("")
        typer.echo("LLM backend:")
        for i, b in enumerate(backends, 1):
            label = "local (LM Studio/Ollama)" if b == "local" else "cloud (mistral/gemini/openrouter)"
            typer.echo(f"  {i}) {label}")
        choice = typer.prompt("Choose", default="2" if "cloud" in backends else "1", type=int)
        if 1 <= choice <= len(backends):
            llm_mode = backends[choice - 1]
        else:
            llm_mode = backends[-1] if "cloud" in backends else backends[0]
    elif len(backends) == 1:
        llm_mode = backends[0]

    if not country:
        country = typer.prompt("Country", default=config.search.user_country)

    typer.echo("")

    def _brief(b: SearchBrief) -> None:
        parts = [f"condition={b.condition}", f"category={b.category}"]
        _category = b.category.value if hasattr(b.category, "value") else str(b.category)
        if not b.inferred and _category == Category.ANY:
            parts[-1] = "category=any (no model guess)"
        for key in ("min_price", "max_price", "brand", "location", "shipping", "seller_type", "sort"):
            value = getattr(b.filters, key)
            if value is not None:
                parts.append(f"{key}={value}")
        typer.echo("Understood: " + ", ".join(parts))

    def _plan(names: list[str]) -> None:
        typer.echo("Shops: " + ", ".join(names))

    outcome = await run_search(
        prompt,
        options=SearchOptions(
            country=country.upper(),
            max_sites=max_sites,
            sites=sites,
            llm_mode=llm_mode,
        ),
        debug=debug,
        brief=_brief,
        plan=_plan,
    )
    typer.echo(f"Found {outcome.deal_count} deals. Results in {outcome.results_dir}/")
    typer.echo(f"JSON: {outcome.json_path}")
    typer.echo(f"Markdown: {outcome.md_path}")


def run(
    prompt: str | None = typer.Option(None, "--prompt", "-p", help="Search prompt (single-run mode)"),
    prompt_file: str | None = typer.Option(None, "--prompt-file", "-f", help="YAML file with prompt (auto mode)"),
    condition: str = typer.Option("any", "--condition", "-c", help="Filter: new, used, refurbished, open_box, any"),
    category: str | None = typer.Option(None, "--category", "-cat", help="Pin the category (electronics, appliances, auto, home, hobby, general, any). Default: inferred from the prompt."),
    winners: int | None = typer.Option(None, "--winners", "-w", help="Override winners_count from config"),
    output_format: str | None = typer.Option(None, "--format", help="Override output format: json, markdown, both"),
    min_price: str | None = typer.Option(None, "--min-price", help="Minimum price in EUR"),
    max_price: str | None = typer.Option(None, "--max-price", help="Maximum price in EUR"),
    brand: str | None = typer.Option(None, "--brand", help="Brand filter"),
    location: str | None = typer.Option(None, "--location", help="Location filter"),
    shipping: str | None = typer.Option(None, "--shipping", help="free or paid"),
    seller_type: str | None = typer.Option(None, "--seller-type", help="retailer, marketplace, classifieds, auction, private"),
    sort: str | None = typer.Option(None, "--sort", help="relevance, price_asc, price_desc, newest"),
    extra_filters: list[str] | None = typer.Option(None, "--filter", help="Extra filter KEY=VALUE (repeatable)"),  # noqa: B008
    country: str | None = typer.Option(None, "--country", help="Market to prefer, e.g. SK, CZ, DE"),
    max_sites: int | None = typer.Option(None, "--max-sites", help="Optional cap; omit for all suitable shops"),
    sites: str | None = typer.Option(None, "--sites", help="Comma-separated shop ids; overrides automatic selection"),
    llm: str | None = typer.Option(None, "--llm", help="LLM backend: local, cloud, or auto (default)"),
    debug: bool = typer.Option(False, "--debug", "-d", help="Verbose LLM provider diagnostics"),
    domain: str | None = typer.Option(None, "--domain", help="Force a product domain (bike, computer, phone, car, furniture, generic)"),
):
    """Run a single search cycle."""
    if debug:
        logging.basicConfig(level=logging.DEBUG, format='%(name)s: %(message)s')
    asyncio.run(
        run_async(
            prompt,
            prompt_file,
            condition,
            category,
            winners,
            output_format,
            min_price,
            max_price,
            brand,
            location,
            shipping,
            seller_type,
            sort,
            extra_filters,
            country,
            max_sites,
            sites=_split_sites(sites),
            llm_mode=llm,
            debug=debug,
            domain=domain,
        )
    )


@dataclass
class SearchOptions:
    """Optional overrides for one search run (CLI flags / wizard answers)."""

    condition: str = Condition.ANY
    category: str | None = None
    winners: int | None = None
    output_format: str | None = None
    min_price: str | None = None
    max_price: str | None = None
    brand: str | None = None
    location: str | None = None
    shipping: str | None = None
    seller_type: str | None = None
    sort: str | None = None
    extra_filters: list[str] | None = None
    country: str | None = None
    max_sites: int | None = None
    sites: list[str] | None = None
    llm_mode: str | None = None
    domain: str | None = None


@dataclass
class SearchBrief:
    """What the pipeline understood from the request before searching."""

    filters: SearchFilters
    condition: str
    category: str
    inferred: bool = False


@dataclass
class SearchOutcome:
    """The result of one search cycle, for the caller to present."""

    deal_count: int
    sites: list[str]
    json_path: str | None
    md_path: str | None
    results_dir: str


async def run_search(
    prompt: str,
    *,
    options: SearchOptions | None = None,
    debug: bool = False,
    brief: Callable[[SearchBrief], None] | None = None,
    plan: Callable[[list[str]], None] | None = None,
) -> SearchOutcome:
    """One full search cycle: resolve, search, store, report. Prints nothing.

    ``brief`` sees the resolved filters before anything opens a browser and
    ``plan`` sees the chosen shop names; ``run`` and ``ask`` share this code
    and each presents the outcome in its own words.
    """
    options = options or SearchOptions()
    config = _load_config()

    if debug:
        logging.basicConfig(level=logging.DEBUG, format='%(name)s: %(message)s')

    # Restrict the LLM backend when the caller asked for one.
    if options.llm_mode == "local":
        config.llm.api_fallback = []
    elif options.llm_mode == "cloud":
        config.llm.local = []

    # Override config
    if options.winners:
        config.search.winners_count = options.winners
    if options.output_format:
        if options.output_format not in ("json", "markdown", "both"):
            typer.echo(
                f"Error: unknown output format '{options.output_format}'. "
                "Allowed: json, markdown, both",
                err=True,
            )
            raise typer.Exit(1)
        config.output.format = options.output_format
    if options.country:
        config.search.user_country = options.country.upper()
    if options.max_sites is not None:
        config.search.max_sites = options.max_sites

    llm = LLMClient(config, deal_strategy=SearcherDealStrategy())
    try:
        _validate_category_arg(options.category)
        resolved = await _resolve_runtime_filters(
            config,
            prompt,
            llm,
            min_price=options.min_price,
            max_price=options.max_price,
            condition=options.condition,
            brand=options.brand,
            location=options.location,
            shipping=options.shipping,
            seller_type=options.seller_type,
            sort=options.sort,
            extra_filters=options.extra_filters,
        )
    except ValueError as exc:
        typer.echo(f"Error: {exc}", err=True)
        raise typer.Exit(1) from None
    condition = options.condition
    filters = resolved.filters
    if condition == Condition.ANY and filters.condition:
        condition = filters.condition
    # An explicit --category (including 'any') outranks the model's guess.
    effective_category = options.category if options.category else (resolved.category or Category.ANY)
    if brief:
        brief(
            SearchBrief(
                filters=filters,
                condition=condition,
                category=effective_category,
                inferred=bool(resolved.category),
            )
        )

    selected_sites: list[str] = []

    def _capture_plan(names: list[str]) -> None:
        for name in names:
            if name not in selected_sites:
                selected_sites.append(name)
        if plan:
            plan(list(names))

    ctx = await build_context(
        config,
        brand_filter=filters.brand,
        llm_class=LLMClient,
        storage_class=StorageManager,
        browser_manager_class=BrowserManager,
        processor_class=ResultProcessor,
    )
    result = await run_pipeline(
        prompt,
        condition,
        effective_category,
        filters,
        options.sites,
        ctx,
        on_sites=_capture_plan,
        searcher_class=PlaywrightSearcher,
    )
    return SearchOutcome(
        deal_count=len(result.deals),
        sites=selected_sites,
        json_path=result.json_path,
        md_path=result.md_path,
        results_dir=result.results_dir,
    )


async def run_async(
    prompt,
    prompt_file,
    condition,
    category,
    winners,
    output_format,
    min_price=None,
    max_price=None,
    brand=None,
    location=None,
    shipping=None,
    seller_type=None,
    sort=None,
    extra_filters=None,
    country=None,
    max_sites=None,
    sites=None,
    llm_mode=None,
    debug=False,
    domain=None,
):
    if debug:
        logging.basicConfig(level=logging.DEBUG, format='%(name)s: %(message)s')
    if domain:
        try:
            get(domain)
        except KeyError:
            typer.echo(
                f"Error: unknown domain '{domain}'. Known domains: "
                f"{', '.join(sorted(DOMAIN_REGISTRY))}",
                err=True,
            )
            raise typer.Exit(1) from None

    # Resolve prompt
    if prompt_file:
        import yaml
        with open(prompt_file) as f:  # noqa: ASYNC230 - small CLI startup read
            data = yaml.safe_load(f)
            prompt = data.get("prompt", "")
    if not prompt:
        typer.echo("Error: Provide --prompt or --prompt-file", err=True)
        raise typer.Exit(1)

    outcome = await run_search(
        prompt,
        options=SearchOptions(
            condition=condition,
            category=category,
            winners=winners,
            output_format=output_format,
            min_price=min_price,
            max_price=max_price,
            brand=brand,
            location=location,
            shipping=shipping,
            seller_type=seller_type,
            sort=sort,
            extra_filters=extra_filters,
            country=country,
            max_sites=max_sites,
            sites=sites,
            llm_mode=llm_mode,
            domain=domain,
        ),
        debug=debug,
    )
    typer.echo(f"Found {outcome.deal_count} deals. Results in {outcome.results_dir}/")


def diamond_search(
    prompt: str = typer.Option(..., "--prompt", "-p", help="Search prompt"),
    condition: str = typer.Option("any", "--condition", "-c", help="Filter: new, used, refurbished, open_box, any"),
    category: str = typer.Option("any", "--category", "-cat", help="Filter: electronics, appliances, auto, home, hobby, any"),
    winners: int = typer.Option(3, "--winners", "-w", help="How many ranked deals to keep"),
    output_dir: str = typer.Option("./reports", "--output-dir", help="Where to write the ranking"),
    min_price: str | None = typer.Option(None, "--min-price", help="Minimum price in EUR"),
    max_price: str | None = typer.Option(None, "--max-price", help="Maximum price in EUR"),
    brand: str | None = typer.Option(None, "--brand", help="Brand filter"),
    location: str | None = typer.Option(None, "--location", help="Location filter"),
    shipping: str | None = typer.Option(None, "--shipping", help="free or paid"),
    seller_type: str | None = typer.Option(None, "--seller-type", help="retailer, marketplace, classifieds, auction, private"),
    sort: str | None = typer.Option(None, "--sort", help="relevance, price_asc, price_desc, newest"),
    extra_filters: list[str] | None = typer.Option(None, "--filter", help="Extra filter KEY=VALUE (repeatable)"),  # noqa: B008
    country: str | None = typer.Option(None, "--country", help="Market to prefer, e.g. SK, CZ, DE"),
    max_sites: int | None = typer.Option(None, "--max-sites", help="How many shops to open per round"),
):
    """Run the full 7-agent Diamond Search pipeline."""
    asyncio.run(
        _diamond_search_async(
            prompt,
            condition,
            category,
            winners,
            output_dir,
            min_price,
            max_price,
            brand,
            location,
            shipping,
            seller_type,
            sort,
            extra_filters,
            country,
            max_sites,
        )
    )


async def _diamond_search_async(
    prompt,
    condition,
    category,
    winners,
    output_dir,
    min_price=None,
    max_price=None,
    brand=None,
    location=None,
    shipping=None,
    seller_type=None,
    sort=None,
    extra_filters=None,
    country=None,
    max_sites=None,
):
    config = _load_config()
    if not config.search.diamond_search.enabled:
        typer.echo("Error: diamond_search.enabled is false in config.yaml", err=True)
        raise typer.Exit(1)
    if country:
        config.search.user_country = country.upper()
    if max_sites is not None:
        config.search.max_sites = max_sites

    llm = LLMClient(config, deal_strategy=SearcherDealStrategy())
    try:
        resolved = await _resolve_runtime_filters(
            config,
            prompt,
            llm,
            min_price=min_price,
            max_price=max_price,
            condition=condition,
            brand=brand,
            location=location,
            shipping=shipping,
            seller_type=seller_type,
            sort=sort,
            extra_filters=extra_filters,
        )
    except ValueError as exc:
        typer.echo(f"Error: {exc}", err=True)
        raise typer.Exit(1) from None
    filters = resolved.filters
    if condition == Condition.ANY and filters.condition:
        condition = filters.condition

    ctx = await build_context(
        config,
        brand_filter=filters.brand,
        llm_class=LLMClient,
        storage_class=StorageManager,
        browser_manager_class=BrowserManager,
        processor_class=ResultProcessor,
    )
    try:
        result = await run_pipeline(
            prompt,
            condition,
            category,
            filters,
            None,
            ctx,
            diamond=True,
            output_dir=output_dir,
            searcher_class=PlaywrightSearcher,
        )
    except RuntimeError as exc:
        typer.echo(f"Error: {exc}", err=True)
        raise typer.Exit(1) from None

    typer.echo(f"Diamond Search finished: {len(result.deals)} deals")
    for d in result.deals:
        score = getattr(d, "expert_score", None)
        suffix = f" [expert {score}]" if score else ""
        typer.echo(f"  {d.site_name:<10} {d.price_eur:>9.2f} EUR {d.condition:<10} {d.title[:48]}{suffix}")
    typer.echo(f"Results in {result.results_dir}/")


def search(
    prompt: str = typer.Option(..., "--prompt", "-p", help="Search prompt (e.g., 'DJI drone under 350 euros')"),
    condition: str = typer.Option("any", "--condition", "-c", help="Filter: new, used, refurbished, open_box, any"),
    category: str = typer.Option("any", "--category", "-cat", help="Filter: electronics, appliances, auto, home, hobby, any"),
    winners: int = typer.Option(3, "--winners", "-w", help="How many ranked deals to keep"),
    output_dir: str = typer.Option("./reports", "--output-dir", help="Output directory for results"),
    max_pages: int = typer.Option(5, "--max-pages", help="Max pages per site"),
    headless: bool = typer.Option(True, "--headless/--no-headless", help="Run browser headless"),
    min_price: str | None = typer.Option(None, "--min-price", help="Minimum price in EUR"),
    max_price: str | None = typer.Option(None, "--max-price", help="Maximum price in EUR"),
    brand: str | None = typer.Option(None, "--brand", help="Brand filter"),
    location: str | None = typer.Option(None, "--location", help="Location filter"),
    shipping: str | None = typer.Option(None, "--shipping", help="free or paid"),
    seller_type: str | None = typer.Option(None, "--seller-type", help="retailer, marketplace, classifieds, auction, private"),
    sort: str | None = typer.Option(None, "--sort", help="relevance, price_asc, price_desc, newest"),
    extra_filters: list[str] | None = typer.Option(None, "--filter", help="Extra filter KEY=VALUE (repeatable)"),  # noqa: B008
    country: str | None = typer.Option(None, "--country", help="Market to prefer, e.g. SK, CZ, DE"),
    max_sites: int | None = typer.Option(None, "--max-sites", help="Optional cap; omit for all suitable shops"),
    sites: str | None = typer.Option(None, "--sites", help="Comma-separated shop ids; overrides automatic selection"),
):
    """AI-powered search across multiple sites with LLM judgment."""
    asyncio.run(
        _search_async(
            prompt,
            condition,
            category,
            winners,
            output_dir,
            max_pages,
            headless,
            min_price,
            max_price,
            brand,
            location,
            shipping,
            seller_type,
            sort,
            extra_filters,
            country,
            max_sites,
            sites=_split_sites(sites),
        )
    )


async def _search_async(
    prompt,
    condition,
    category,
    winners,
    output_dir,
    max_pages,
    headless,
    min_price=None,
    max_price=None,
    brand=None,
    location=None,
    shipping=None,
    seller_type=None,
    sort=None,
    extra_filters=None,
    country=None,
    max_sites=None,
    sites=None,
):
    config = _load_config()
    config.search.winners_count = winners
    config.search.pages_per_site = max_pages
    config.browser.headless = headless
    if country:
        config.search.user_country = country.upper()
    if max_sites is not None:
        config.search.max_sites = max_sites

    llm = LLMClient(config, deal_strategy=SearcherDealStrategy())
    try:
        resolved = await _resolve_runtime_filters(
            config,
            prompt,
            llm,
            min_price=min_price,
            max_price=max_price,
            condition=condition,
            brand=brand,
            location=location,
            shipping=shipping,
            seller_type=seller_type,
            sort=sort,
            extra_filters=extra_filters,
        )
    except ValueError as exc:
        typer.echo(f"Error: {exc}", err=True)
        raise typer.Exit(1) from None
    filters = resolved.filters
    if condition == Condition.ANY and filters.condition:
        condition = filters.condition

    typer.echo(f"Searching for: {prompt}")
    typer.echo(f"Condition: {condition}, Category: {category}, Winners: {winners}")

    ctx = await build_context(
        config,
        brand_filter=filters.brand,
        llm_class=LLMClient,
        storage_class=StorageManager,
        browser_manager_class=BrowserManager,
        processor_class=ResultProcessor,
    )
    result = await run_pipeline(
        prompt,
        condition,
        category,
        filters,
        sites,
        ctx,
        output_dir=output_dir,
        searcher_class=PlaywrightSearcher,
    )

    typer.echo(f"Found {len(result.deals)} deals")
    for d in result.deals[:winners]:
        typer.echo(f"  {d.site_name:<10} {d.price_eur:>9.2f} EUR {d.condition:<10} {d.title[:50]}")

    typer.echo(f"Results in {result.results_dir}/")


def discover_web(
    prompt: str = typer.Option(..., "--prompt", "-p", help="Product query to search for"),
    limit: int = typer.Option(10, "--limit", help="Maximum result domains"),
    output_dir: str = typer.Option("data", "--output-dir", help="Where to write the proposal JSON"),
):
    """Find shops outside the catalogue without opening them."""
    from src.research.site_discovery import discover_domains, save_discovery_report

    domains = discover_domains(prompt, max_results=limit)
    if not domains:
        typer.echo("No domains found.", err=True)
        raise typer.Exit(1)

    path = save_discovery_report(prompt, domains, output_dir)
    known = [item for item in domains if item.known_id]
    new = [item for item in domains if not item.known_id]
    typer.echo(f"\nKnown catalogue shops ({len(known)}):")
    for item in known:
        typer.echo(f"  {item.known_id:<16} {item.status:<12} {item.url}")
    typer.echo(f"\nNew domains ({len(new)}):")
    for item in new:
        typer.echo(f"  {item.domain:<28} {item.title[:60]}")
        typer.echo(f"    {item.url}")
    typer.echo(f"\nProposal written to: {path}")
    typer.echo(
        "Review a new domain, add a SiteSpec, then run: "
        "python scripts/discover_sites.py discover --site <id>"
    )

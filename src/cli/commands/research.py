"""Research commands: specs research and replacement finder."""

from __future__ import annotations

import asyncio
import re

import typer

from src.browser.manager import BrowserManager
from src.cli.config_bridge import _load_config
from src.cli.search_service import build_context, run_pipeline
from src.config.models import Condition
from src.llm.client import LLMClient
from src.output.processor import ResultProcessor
from src.searcher.playwright_searcher import PlaywrightSearcher
from src.storage.manager import StorageManager


def research_specs(
    item: str = typer.Option(..., "--item", "-i", help="Item name to research (e.g. 'Citroen eC3')"),
    category: str | None = typer.Option(None, "--category", "-cat", help="Category: auto, electronics, appliances, home, hobby, general"),
    output_dir: str = typer.Option("reports/specs", "--output-dir", help="Output directory for specs JSON"),
):
    """Research specs and reviews for an item (foundation for replacement finder)."""
    import json
    from pathlib import Path

    from src.intelligence.specs_researcher import ItemSpecsResearcher

    config = _load_config()
    storage = StorageManager(config.storage.db_path)
    researcher = ItemSpecsResearcher(storage=storage, config=config)

    specs = researcher.research(item, category=category)

    out_dir = Path(output_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    safe_name = re.sub(r"[^a-z0-9]+", "-", item.lower()).strip("-")
    out_path = out_dir / f"specs_{safe_name}.json"
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(specs.to_dict(), f, indent=2, ensure_ascii=False)

    typer.echo(f"Specs researched for: {specs.item_name}")
    typer.echo(f"  Category: {specs.category}")
    typer.echo(f"  Brand: {specs.brand or 'n/a'}  Model: {specs.model or 'n/a'}  Year: {specs.year or 'n/a'}")
    if specs.price_eur:
        typer.echo(f"  Price: {specs.price_eur:.2f} EUR")
    if specs.power_kw:
        typer.echo(f"  Power: {specs.power_kw} kW ({specs.power_hp or 'n/a'} hp)")
    if specs.battery_kwh:
        typer.echo(f"  Battery: {specs.battery_kwh} kWh  Range: {specs.range_km or 'n/a'} km")
    if specs.weight_kg:
        typer.echo(f"  Weight: {specs.weight_kg} kg")
    if specs.review.summary:
        typer.echo(f"  Review: {specs.review.summary}")
    if specs.review.pros:
        typer.echo(f"  Pros: {', '.join(specs.review.pros)}")
    if specs.review.cons:
        typer.echo(f"  Cons: {', '.join(specs.review.cons)}")
    typer.echo(f"  Sources: {len(specs.source_urls)}")
    typer.echo(f"  Saved to: {out_path}")


def find_replacement(
    item: str = typer.Option("", "--item", "-i", help="Reference item (e.g. 'Citroen eC3')"),
    interactive: bool = typer.Option(False, "--interactive", "-I", help="Interactive wizard mode"),
    category: str | None = typer.Option(None, "--category", "-cat", help="Category override"),
    condition: str = typer.Option("any", "--condition", "-c", help="Filter: new, used, refurbished, open_box, any"),
    max_price: str | None = typer.Option(None, "--max-price", help="Maximum price in EUR"),
    min_price: str | None = typer.Option(None, "--min-price", help="Minimum price in EUR"),
    winners: int = typer.Option(3, "--winners", "-w", help="How many top candidates to show"),
    output_dir: str = typer.Option("reports/replacement", "--output-dir", help="Output directory"),
):
    """Find replacement alternatives for a reference item."""
    asyncio.run(
        _find_replacement_async(
            item=item,
            interactive=interactive,
            category=category,
            condition=condition,
            max_price=max_price,
            min_price=min_price,
            winners=winners,
            output_dir=output_dir,
        )
    )


async def _find_replacement_async(
    item: str,
    interactive: bool,
    category: str | None,
    condition: str,
    max_price: str | None,
    min_price: str | None,
    winners: int,
    output_dir: str,
):
    """Resolve wizard answers, call the replacement service, print the summary."""
    if interactive or not item:
        from src.cli.wizard import run_wizard

        wizard_result = run_wizard()
        item = wizard_result["item"]
        category = wizard_result["category"] or category
        condition = wizard_result["condition"] or condition
        min_price = str(wizard_result["min_price"]) if wizard_result["min_price"] is not None else min_price
        max_price = str(wizard_result["max_price"]) if wizard_result["max_price"] is not None else max_price

    if not item:
        typer.echo("Error: --item is required (or use --interactive)", err=True)
        raise typer.Exit(1)

    typer.echo(f"Researching specs for: {item}")
    from src.cli.replacement_service import find_replacements

    outcome = await find_replacements(
        item,
        category=category,
        condition=condition,
        min_price=min_price,
        max_price=max_price,
        output_dir=output_dir,
    )
    specs = outcome.specs
    typer.echo(f"  Category: {specs.category}  Brand: {specs.brand or 'n/a'}  Model: {specs.model or 'n/a'}")
    if specs.price_eur:
        typer.echo(f"  Reference price: {specs.price_eur:.2f} EUR")
    if specs.power_kw:
        typer.echo(f"  Reference power: {specs.power_kw} kW")
    if specs.battery_kwh:
        typer.echo(f"  Reference battery: {specs.battery_kwh} kWh")

    typer.echo("\nSearching for alternatives...")
    typer.echo(f"Found {outcome.candidate_count} candidate(s)")

    comparison = outcome.comparison
    typer.echo("\n" + "=" * 60)
    typer.echo(f"REPLACEMENT ALTERNATIVES FOR: {item}")
    typer.echo("=" * 60)
    if comparison.winner:
        w = comparison.winner
        typer.echo(f"\nWinner: {w['title']}")
        typer.echo(f"  Site: {w['site_name']}  Price: {w['effective_price_eur']:.2f} EUR  Score: {w['score']}/100")
        for reason in w["reasons"][:5]:
            typer.echo(f"  - {reason}")
    for ru in comparison.runner_ups:
        typer.echo(f"\nRunner-up #{ru['rank']}: {ru['title']}")
        typer.echo(f"  Site: {ru['site_name']}  Price: {ru['effective_price_eur']:.2f} EUR  Score: {ru['score']}/100")
        for reason in ru["reasons"][:3]:
            typer.echo(f"  - {reason}")
    typer.echo(f"\nSaved to: {outcome.out_path}")

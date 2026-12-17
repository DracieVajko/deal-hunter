"""Service layer for the replacement finder (research -> search -> compare)."""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from src.browser.manager import BrowserManager
from src.cli.config_bridge import _load_config
from src.cli.search_service import build_context, run_pipeline
from src.config.models import Condition
from src.intelligence.comparison_engine import ComparisonEngine
from src.intelligence.specs_researcher import ItemSpecsResearcher
from src.llm.client import LLMClient
from src.output.processor import ResultProcessor
from src.searcher.filter_extractor import extract_filters_from_specs, to_search_filters
from src.searcher.playwright_searcher import PlaywrightSearcher
from src.storage.manager import StorageManager
from src.utils.fileio import write_text_atomic


@dataclass
class ReplacementOutcome:
    item: str
    specs: Any
    comparison: Any
    out_path: Path
    candidate_count: int


async def find_replacements(
    item: str,
    *,
    category: str | None = None,
    condition: str = Condition.ANY,
    min_price: str | None = None,
    max_price: str | None = None,
    output_dir: str = "reports/replacement",
) -> ReplacementOutcome:
    """Research *item*, search candidates, compare and persist the result."""
    config = _load_config()
    storage = StorageManager(config.storage.db_path)

    researcher = ItemSpecsResearcher(storage=storage, config=config)
    import asyncio

    specs = await asyncio.to_thread(researcher.research, item, category)
    specs_dict = specs.to_dict()

    extracted = extract_filters_from_specs(specs_dict)
    if min_price:
        extracted.min_price = float(min_price)
    if max_price:
        extracted.max_price = float(max_price)
    if condition != Condition.ANY:
        extracted.condition = condition
    search_filters = to_search_filters(extracted)

    ctx = await build_context(
        config,
        brand_filter=search_filters.brand,
        llm_class=LLMClient,
        storage_class=StorageManager,
        browser_manager_class=BrowserManager,
        processor_class=ResultProcessor,
    )
    result = await run_pipeline(
        f"{specs.brand or ''} {specs.model or item}".strip(),
        condition,
        specs.category or "any",
        search_filters,
        None,
        ctx,
        searcher_class=PlaywrightSearcher,
    )
    deals = result.deals

    comparison = ComparisonEngine().compare(specs_dict, deals)

    out_dir = Path(output_dir)
    safe_name = re.sub(r"[^a-z0-9]+", "-", item.lower()).strip("-")
    out_path = out_dir / f"replacement_{safe_name}.json"
    import json

    result_data = {
        "reference": specs_dict,
        "comparison": {
            "winner": comparison.winner,
            "runner_ups": comparison.runner_ups,
            "table": comparison.comparison_table,
            "total_candidates": comparison.total_candidates,
        },
    }
    write_text_atomic(out_path, json.dumps(result_data, indent=2, ensure_ascii=False))
    return ReplacementOutcome(
        item=item,
        specs=specs,
        comparison=comparison,
        out_path=out_path,
        candidate_count=len(deals),
    )

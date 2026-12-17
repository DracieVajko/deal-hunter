"""Regression: search() must keep deals returned by _execute_round.

_execute_round used to call seen_urls.update(...) on the caller's set before
returning, so search() saw every returned deal as a duplicate and discarded the
whole round (search returned 0 deals even though sites scraped dozens).
"""

import asyncio

import pytest

from src.config.models import AppConfig
from src.domain.deal import Deal
from src.searcher.playwright_searcher import PlaywrightSearcher


class FakeLLM:
    async def generate_search_query_async(self, prompt):
        return "query one"

    def keyword_query(self, prompt, max_words=5):
        return "query one"

    async def judge_results(self, prompt, deals):
        return {"keep": [d.url for d in deals]}

    async def rank_results(self, prompt, deals, top_n):
        return list(deals)[:top_n]

    async def refine_query(self, prompt, deals, round_num):
        return "query two"


class FakeStorage:
    pass


class FakeBrowserManager:
    pass


def _config():
    config = AppConfig()
    config.search.max_rounds = 2
    config.search.diamond_search.enabled = False
    return config


@pytest.mark.asyncio
async def test_search_keeps_deals_from_rounds(monkeypatch):
    searcher = PlaywrightSearcher(
        config=_config(),
        llm=FakeLLM(),
        storage=FakeStorage(),
        browser_manager=FakeBrowserManager(),
    )
    calls = {"n": 0}

    async def fake_execute_round(query, condition, category, seen_urls, *args, **kwargs):
        calls["n"] += 1
        if calls["n"] == 1:
            return [Deal(url="https://shop.test/a", title="Chair A", price_eur=50.0)]
        return [Deal(url="https://shop.test/b", title="Chair B", price_eur=60.0)]

    monkeypatch.setattr(searcher, "_execute_round", fake_execute_round)

    # The search must not attempt to touch a real browser or network here.
    deals = await asyncio.wait_for(searcher.search("office chair"), timeout=5)

    urls = [d.url for d in deals]
    assert urls == ["https://shop.test/a", "https://shop.test/b"]

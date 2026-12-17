"""Diamond Search orchestration: research -> search -> score -> synthesise."""

from __future__ import annotations

import logging
from typing import Any

from src.config.models import AppConfig, Category, Condition
from src.utils.time import utcnow_stamp

logger = logging.getLogger(__name__)


def diamond_research(payload: dict | None) -> dict:
    """Read the research layer from RecommendationAgent's nested payload."""
    if not isinstance(payload, dict):
        return {}
    candidates = payload.get("all_candidates")
    if not isinstance(candidates, dict):
        return {}
    research = candidates.get("research")
    return research if isinstance(research, dict) else {}


class DiamondPipeline:
    """Coordinates the 7 Diamond agents and the actual deal search."""

    def __init__(self, config: AppConfig, llm=None):
        self.config = config
        self.llm = llm
        self.enabled = bool(config.search.diamond_search.enabled)
        self.coordinator: Any = None
        if self.enabled:
            self._init_agents()

    def _init_agents(self) -> None:
        try:
            from src.agents import (
                CoordinatorAgent,
                DomainExpertAgent,
                LatestTechTrackerAgent,
                MarketIntelAgent,
                PriceHunterAgent,
                QueryExpansionAgent,
                RecommendationAgent,
                SiteSelectionAgent,
            )
        except ImportError:
            self.enabled = False
            return
        agents = [
            QueryExpansionAgent(self.llm),
            SiteSelectionAgent(),
            MarketIntelAgent(),
            DomainExpertAgent(),
            LatestTechTrackerAgent(),
            PriceHunterAgent(),
            RecommendationAgent(),
        ]
        agents = [agent for agent in agents if agent is not None]
        diamond_config = (
            self.config.search.diamond_search.model_dump()
            if hasattr(self.config.search.diamond_search, "model_dump")
            else {}
        )
        self.coordinator = CoordinatorAgent(agents, diamond_config)

    async def run(
        self,
        searcher,
        prompt: str,
        condition: str = Condition.ANY,
        category: str = Category.ANY,
        filters=None,
    ) -> list:
        """Run the agent pipeline, search with the expanded query, score deals."""
        if not self.enabled or self.coordinator is None:
            logger.warning("Diamond Search not available, falling back to standard search")
            return await searcher.search(prompt, condition, category, filters)

        logger.info("Starting Diamond Search pipeline...")
        input_data = {"prompt": prompt, "condition": condition, "category": category}
        result = await self.coordinator.run(input_data)
        if not result.success:
            logger.error(f"Diamond Search failed: {result.error}")
            return await searcher.search(prompt, condition, category, filters)

        run_id = f"diamond_{utcnow_stamp()}"
        research = diamond_research(result.payload)
        queries = (research.get("query_expansion") or {}).get("expanded_queries") or []
        search_query = queries[0] if queries else prompt
        logger.info(f"[{run_id}] research layer -> searching for {search_query!r}")

        deals = await searcher.search(search_query, condition, category, filters)
        scored, final = await self.coordinator.score_deals(
            prompt, research, deals, run_id
        )

        evaluated_deals = scored
        best = final.get("final_recommendation") if isinstance(final, dict) else None
        if evaluated_deals:
            expert_by_url = {d.get("url"): d for d in evaluated_deals if d.get("url")}
            for deal in deals:
                if deal.url in expert_by_url:
                    deal.expert_score = expert_by_url[deal.url].get("expert_score", 0)
                    deal.expert_analysis = expert_by_url[deal.url].get("expert_analysis", "")

        best_title = "n/a"
        if isinstance(best, dict):
            best_title = (best.get("best_deal") or {}).get("title", "n/a")
        logger.info(
            f"Diamond Search completed [run_id={run_id}]: {len(deals)} deals, "
            f"best={best_title}"
        )
        return deals

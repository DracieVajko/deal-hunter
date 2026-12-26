"""Typing contract for the class that composes the output mixins.

``AnalysisMixin`` and ``ReportMixin`` are mixed into
:class:`~src.output.processor.ResultProcessor`, which owns the shared state
(``llm``, ``full_config``, ``domain_override``, ``draft_dir``) and some helpers
the mixins call. The mixins declare that contract here instead of reaching for
``Any``::

    if TYPE_CHECKING:
        from src.output.host import ReportHost as _Host
    else:
        _Host = object

    class ReportMixin(_Host):
        ...

At runtime ``_Host`` is ``object``, so the class hierarchy does not change;
mypy checks each mixin against the protocol and ``ResultProcessor`` supplies
every member.
"""

from __future__ import annotations

from pathlib import Path
from typing import TYPE_CHECKING, Protocol

if TYPE_CHECKING:
    from src.config.models import AppConfig
    from src.domain.deal import Deal
    from src.llm.client import LLMClient
    from src.output.analysis import DealAnalysis
    from src.research.web_search import WebSource


class AnalysisHost(Protocol):
    """State :class:`~src.output.analysis.AnalysisMixin` reads from its host."""

    llm: LLMClient | None
    domain_override: str | None
    draft_dir: Path
    ai_ranked: int


class ReportHost(AnalysisHost, Protocol):
    """State and helpers :class:`~src.output.report.ReportMixin` uses."""

    full_config: AppConfig

    def _populate_cross_site_links(self, analyses: list[DealAnalysis]) -> None: ...

    def _collect_sources(
        self, analyses: list[DealAnalysis]
    ) -> list[tuple[str, WebSource]]: ...

    def _format_effective_price(self, deal: Deal) -> tuple[float, str]: ...

    def _ranking_notice(self) -> str: ...

    @staticmethod
    def _price_marker(deal: Deal) -> str: ...

    @staticmethod
    def _price_breakdown(deal: Deal) -> str: ...


__all__ = ["AnalysisHost", "ReportHost"]

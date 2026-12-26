"""Result processor: coordinates one report run.

Keeps the orchestration - dedup, brand filter, price-range sanity, then
writing the JSON/CSV/XLSX payload and the Markdown report - plus the naming,
serialisation and price helpers shared by the analysis and the renderer.
Analysis and scoring live in :mod:`src.output.analysis`; Markdown rendering
lives in :mod:`src.output.report`.
"""

from __future__ import annotations

import json
import logging
import re
from dataclasses import dataclass, field
from pathlib import Path

from src.config.models import OutputConfig
from src.domain.deal import Deal
from src.output.analysis import AnalysisMixin, DealAnalysis
from src.output.dedup import collapse_duplicates
from src.output.domains.cache import AI_DRAFT_DIR
from src.output.report import CONDITION_LABELS, ReportMixin
from src.research.web_search import WebSource, comparison_query, search_web
from src.searcher.pricing import PriceKind, comparable_price
from src.searcher.site_selection import SitePlan
from src.utils.time import utcnow_stamp

logger = logging.getLogger(__name__)


def _report_folder_name(slug: str | None) -> str:
    """Safe subfolder name for one search type."""
    raw = (slug or "").strip().lower()
    raw = re.sub(r"[^a-z0-9]+", "-", raw)
    raw = re.sub(r"-{2,}", "-", raw).strip("-")
    return raw or "default"


def _prune_old_runs(report_dir, keep_runs: int) -> None:
    """Keep only the newest keep_runs runs in report_dir."""
    try:
        stems: dict[str, list] = {}
        for path in report_dir.glob("results_*"):
            match = re.match(r"^(results_\d{8}_\d{6})", path.name)
            if not match:
                continue
            stems.setdefault(match.group(1), []).append(path)
        ordered = sorted(stems.keys(), reverse=True)
        for old_stem in ordered[keep_runs:]:
            for path in stems[old_stem]:
                try:
                    path.unlink()
                except OSError as exc:
                    logger.warning("Could not remove old report %s: %s", path.name, exc)
    except OSError as exc:
        logger.warning("Old reports were not pruned: %s", exc)


@dataclass
class SavedReport:
    """What one :meth:`ResultProcessor.save_results` call wrote.

    Iterates as ``(json_path, md_path)`` so existing callers that unpack two
    values keep working, while the counts and the analysed lists are available
    to the pipeline that needs to report an honest deal count.
    """

    json_path: str
    md_path: str
    relevant: list = field(default_factory=list)
    filtered: list = field(default_factory=list)
    ranking_notice: str = ""

    def __iter__(self):
        return iter((self.json_path, self.md_path))

    def __len__(self) -> int:
        return 2

    def __getitem__(self, index):
        return (self.json_path, self.md_path)[index]


class ResultProcessor(AnalysisMixin, ReportMixin):
    """One report run: dedup -> analyse -> render -> write."""

    def __init__(self, config, llm=None, brand_filter: str | None = None):
        self.config: OutputConfig = config.output
        self.full_config = config
        self.llm = llm
        self.brand_filter = brand_filter
        # --domain / output.domain from the CLI; None means auto-detect.
        # The CLI value overrides this one when it is given.
        self.domain_override = self.config.domain or None
        # Listings a model really judged in the last run; 0 means rules only.
        self.ai_ranked = 0
        # Where AI drafts are cached; a test may point it at a temp dir.
        self.draft_dir = AI_DRAFT_DIR
        # Determine user's preferred output currency
        self.output_currency = (
            self.full_config.search.default_currency or ""
        ).upper() or "EUR"

    def _ranking_notice(self) -> str:
        """Tell the reader when no model judged the results."""
        if self.ai_ranked:
            return ""
        return (
            "AI ranking was not available for this search. The order comes from simple "
            "text and price rules, so check the listings yourself before you decide."
        )

    def _format_price(self, deal) -> tuple[float, str]:
        """Convert the listed deal price to the user's output currency."""
        return self._format_amount(deal.price_eur)

    def _format_effective_price(self, deal) -> tuple[float, str]:
        """Convert the comparable price (shipping and bundle aware)."""
        return self._format_amount(comparable_price(deal))

    def _format_amount(self, amount_eur: float) -> tuple[float, str]:
        """Convert one EUR amount to the user's preferred output currency."""
        if amount_eur <= 0:
            return 0.0, self.output_currency
        if self.output_currency == "EUR":
            return amount_eur, "EUR"
        # Convert from EUR to target currency
        rates = self.full_config.search.currency_rates
        rate = rates.get(self.output_currency, 1.0)
        if rate <= 0:
            rate = 1.0
        return amount_eur / rate, self.output_currency

    @staticmethod
    def _price_marker(deal: Deal) -> str:
        """Short human marker explaining why a price is not a plain price."""
        quote = getattr(deal, "price_quote", None)
        if quote is None:
            return ""
        parts: list[str] = []
        if quote.kind == PriceKind.ACCOUNT_GATED:
            parts.append("new user")
        elif quote.kind == PriceKind.COUPON:
            parts.append("coupon")
        elif quote.kind == PriceKind.PROMO:
            parts.append("promo")
        if quote.price_from:
            parts.append("from")
        if quote.bundle.min_quantity > 1:
            parts.append(f"bundle {quote.bundle.min_quantity} pcs")
        if quote.shipping.is_free is not True and quote.shipping.cost_eur is None:
            parts.append("shipping unknown")
        return ", ".join(parts)

    @staticmethod
    def _price_breakdown(deal: Deal) -> str:
        """Explain listed price, shipping, bundle and the effective total."""
        quote = getattr(deal, "price_quote", None)
        if quote is None:
            return f"Item {deal.price_eur:.2f} €"

        quantity = max(1, quote.bundle.min_quantity)
        if quantity > 1:
            text = (
                f"Total {quote.listed_price_eur:.2f} € / {quantity} = "
                f"{quote.listed_price_eur / quantity:.2f} € per unit"
            )
        else:
            text = f"Item {quote.listed_price_eur:.2f} €"

        if quote.shipping.is_free is True:
            text += " + free shipping"
        elif quote.shipping.cost_eur is not None:
            if quantity > 1:
                text += (
                    f" + shipping {quote.shipping.cost_eur:.2f} € "
                    f"({quote.shipping.cost_eur / quantity:.2f} €/unit)"
                )
            else:
                text += f" + shipping {quote.shipping.cost_eur:.2f} €"
        else:
            text += " + shipping unknown"

        text += f" = {quote.effective_price_eur:.2f} €"
        if quote.price_from and quote.price_max_eur is not None:
            text += (
                f" (from {quote.listed_price_eur:.2f} €, "
                f"variants up to {quote.price_max_eur:.2f} €)"
            )
        elif quote.price_from:
            text += f" (from {quote.listed_price_eur:.2f} €)"
        if quote.kind == PriceKind.ACCOUNT_GATED:
            text += " — new-user price"
            if quote.regular_price_eur is not None:
                text += f"; regular price {quote.regular_price_eur:.2f} €"
        if quote.warnings:
            text += " — " + "; ".join(quote.warnings)
        return text

    def _price_breakdown_dict(self, deal: Deal) -> dict:
        """Structured price breakdown for JSON/CSV consumers."""
        quote = getattr(deal, "price_quote", None)
        if quote is None:
            return {
                "listed_price_eur": deal.price_eur,
                "shipping_cost_eur": None,
                "shipping_is_free": None,
                "bundle_min_quantity": 1,
                "effective_price_eur": comparable_price(deal),
                "price_from": False,
                "price_max_eur": None,
            }
        return {
            "listed_price_eur": quote.listed_price_eur,
            "shipping_cost_eur": quote.shipping.cost_eur,
            "shipping_is_free": quote.shipping.is_free,
            "bundle_min_quantity": quote.bundle.min_quantity,
            "effective_price_eur": quote.effective_price_eur,
            "price_from": quote.price_from,
            "price_max_eur": quote.price_max_eur,
        }

    async def save_results(
        self,
        deals: list[Deal],
        output_dir: str | None = None,
        prompt: str | None = None,
        site_plan: SitePlan | None = None,
        price_alerts: list[dict] | None = None,
    ) -> SavedReport:
        """Write one JSON file and one Markdown file (plus CSV/XLSX exports)."""
        timestamp = utcnow_stamp()
        slug = await self._describe_search_async(prompt)
        stem = f"results_{timestamp}_{slug}" if slug else f"results_{timestamp}"

        base_dir = Path(output_dir or self.config.directory)
        base_dir.mkdir(parents=True, exist_ok=True)  # noqa: ASYNC240 - tiny CLI, not a server
        slug_dir_name = _report_folder_name(slug) if slug else "default"
        report_dir = base_dir / slug_dir_name
        report_dir.mkdir(parents=True, exist_ok=True)  # noqa: ASYNC240 - tiny CLI, not a server
        out_dir = report_dir

        deals, duplicates_collapsed = collapse_duplicates(deals)
        deals = self._apply_brand_filter(deals)

        analyses = await self._analyze_deals(deals, prompt)
        for analysis in analyses:
            if analysis.wrong_form_factor:
                analysis.filter_reason = "Form factor does not match the request"
        relevant = [a for a in analyses if not a.filter_reason]
        filtered = [a for a in analyses if a.filter_reason]

        relevant, filtered = self._drop_price_outliers(relevant, filtered)
        relevant.sort(key=lambda analysis: analysis.score, reverse=True)
        top_picks = await self._pick_winners(relevant, prompt)

        json_path = out_dir / f"{stem}.json"
        payload = self._json_payload(
            prompt, timestamp, relevant, filtered, duplicates_collapsed,
            site_plan, price_alerts, top_picks,
        )
        self._write_json(json_path, payload)

        md_path = out_dir / f"{stem}.md"
        self._write_markdown(
            md_path, prompt, relevant, filtered, timestamp, top_picks,
            site_plan=site_plan, price_alerts=price_alerts,
        )

        export_failures: list[str] = []
        if self.config.export_csv:
            csv_failure = self._write_csv(out_dir / f"{stem}.csv", relevant, top_picks)
            if csv_failure:
                export_failures.append(csv_failure)
        if self.config.export_xlsx:
            xlsx_failure = self._write_xlsx(out_dir / f"{stem}.xlsx", relevant, top_picks)
            if xlsx_failure:
                export_failures.append(xlsx_failure)

        for failure in export_failures:
            logger.warning(failure)

        if filtered:
            logger.info(
                "Filtered %d listing(s) from the report",
                len(filtered),
            )
        _prune_old_runs(report_dir, max(1, int(self.config.keep_runs)))
        return SavedReport(
            json_path=str(json_path),
            md_path=str(md_path),
            relevant=relevant,
            filtered=filtered,
            ranking_notice=self._ranking_notice() if deals else "",
        )

    def _apply_brand_filter(self, deals: list[Deal]) -> list[Deal]:
        brand_filter = self.brand_filter
        if not brand_filter:
            return deals
        brands = [b.strip().lower() for b in str(brand_filter).split(",") if b.strip()]
        if not brands:
            return deals
        brand_kept = [
            d for d in deals if any(b in (d.title or "").lower() for b in brands)
        ]
        return brand_kept or deals

    @staticmethod
    def _drop_price_outliers(relevant: list, filtered: list) -> tuple[list, list]:
        """Drop extreme price outliers when enough deals exist for a median."""
        if len(relevant) < 5:
            return relevant, filtered
        prices = sorted(
            comparable_price(a.deal) for a in relevant if comparable_price(a.deal)
        )
        if not prices:
            return relevant, filtered
        median = prices[len(prices) // 2]
        lo, hi = median * 0.3, median * 3.0
        kept_analyses, dropped = [], []
        for a in relevant:
            price = comparable_price(a.deal)
            if price is None or (lo <= price <= hi):
                kept_analyses.append(a)
            else:
                dropped.append(a)
        if dropped and len(kept_analyses) >= 3:
            for analysis in dropped:
                price = comparable_price(analysis.deal)
                analysis.filter_reason = (
                    f"Price outlier: {price:.2f} EUR outside "
                    f"{lo:.2f}-{hi:.2f} EUR"
                )
            return kept_analyses, filtered + dropped
        return relevant, filtered

    async def _pick_winners(self, relevant: list, prompt: str | None) -> set[str]:
        """Choose highlighted picks: LLM picks, falling back to score order."""
        top_n = self.full_config.search.winners_count
        top_picks: set[str] = set()
        llm_picks = (
            await self._llm_pick_winners(relevant, prompt)
            if getattr(self, "llm", None)
            else None
        )
        if llm_picks:
            for url in llm_picks:
                if url:
                    top_picks.add(url)
                    if len(top_picks) >= top_n:
                        break
        if not top_picks:
            for analysis in relevant:
                if analysis.verdict == "skip":
                    continue
                top_picks.add(analysis.deal.url)
                if len(top_picks) >= top_n:
                    break
        return top_picks

    def _json_payload(
        self,
        prompt: str | None,
        timestamp: str,
        relevant: list,
        filtered: list,
        duplicates_collapsed: int,
        site_plan: SitePlan | None,
        price_alerts: list[dict] | None,
        top_picks: set[str],
    ) -> dict:
        return {
            "prompt": prompt or "",
            "generated_at": timestamp,
            "count": len(relevant),
            "ranking": {
                "method": "ai" if self.ai_ranked else "rules",
                "ai_ranked_count": self.ai_ranked,
                "notice": self._ranking_notice(),
            },
            "duplicates_collapsed": duplicates_collapsed,
            "filtered_out_count": len(filtered),
            "site_plan": site_plan.as_dict() if site_plan is not None else None,
            "price_alerts": price_alerts or [],
            "deals": [
                self._deal_to_dict(
                    analysis,
                    rank=index,
                    is_top_pick=analysis.deal.url in top_picks,
                )
                for index, analysis in enumerate(relevant, 1)
            ],
            "filtered_out": [
                {
                    "title": a.deal.title,
                    "site_name": a.deal.site_name,
                    "price_eur": a.deal.price_eur,
                    "effective_price_eur": comparable_price(a.deal),
                    "price_kind": (
                        a.deal.price_quote.kind.value if a.deal.price_quote else "unknown"
                    ),
                    "url": a.deal.url,
                    "reason": a.filter_reason or "Form factor does not match the request",
                }
                for a in filtered
            ],
        }

    @staticmethod
    def _write_json(path: Path, payload: dict) -> None:
        with open(path, "w", encoding="utf-8") as handle:  # noqa: ASYNC230
            json.dump(payload, handle, indent=2, ensure_ascii=False)

    def _write_markdown(
        self,
        path: Path,
        prompt: str | None,
        relevant: list,
        filtered: list,
        timestamp: str,
        top_picks: set[str],
        *,
        site_plan: SitePlan | None = None,
        price_alerts: list[dict] | None = None,
    ) -> None:
        md_content = self._to_markdown(
            prompt, relevant, filtered, timestamp, top_picks, site_plan=site_plan,
            price_alerts=price_alerts,
        )
        with open(path, "w", encoding="utf-8") as handle:  # noqa: ASYNC230
            handle.write(md_content)

    @staticmethod
    def _export_rows(relevant: list, top_picks: set[str]) -> list[list]:
        rows = []
        for index, analysis in enumerate(relevant, 1):
            deal = analysis.deal
            quote = getattr(deal, "price_quote", None)
            rows.append([
                index, deal.title, deal.price_eur, comparable_price(deal),
                quote.kind.value if quote is not None else "unknown",
                quote.trust if quote is not None else 1.0,
                " | ".join(quote.warnings) if quote is not None else "",
                deal.condition, deal.site_name, round(analysis.score, 1),
                analysis.verdict, deal.url,
                "yes" if deal.url in top_picks else "no",
            ])
        return rows

    _EXPORT_HEADERS = (
        "rank", "title", "price_eur", "effective_price_eur", "price_kind",
        "price_trust", "price_warnings", "condition", "site", "score",
        "verdict", "url", "top_pick",
    )

    def _write_csv(self, path: Path, relevant: list, top_picks: set[str]) -> str | None:
        try:
            import csv

            with open(path, "w", newline="", encoding="utf-8") as handle:
                writer = csv.writer(handle)
                writer.writerow(self._EXPORT_HEADERS)
                writer.writerows(self._export_rows(relevant, top_picks))
        except Exception as exc:
            return f"CSV export failed: {exc}"
        return None

    def _write_xlsx(self, path: Path, relevant: list, top_picks: set[str]) -> str | None:
        try:
            import openpyxl
            from openpyxl.styles import Font

            wb = openpyxl.Workbook()
            ws = wb.active
            ws.title = "Deals"
            ws.append(list(self._EXPORT_HEADERS))
            for cell in ws[1]:
                cell.font = Font(bold=True)
            for row in self._export_rows(relevant, top_picks):
                ws.append(row)
            ws.column_dimensions["B"].width = 60
            ws.column_dimensions["L"].width = 60
            wb.save(path)
        except ImportError as exc:
            logger.debug("Excel export skipped: %s", exc)
        except Exception as exc:
            return f"Excel export failed: {exc}"
        return None

    async def _describe_search_async(self, prompt: str | None) -> str:
        """Short kebab-case slug describing the search, from the LLM if possible."""
        if not prompt:
            return ""

        raw = None
        if self.llm is not None:
            try:
                raw = await self.llm._filename_slug_async(prompt)
            except Exception as exc:  # noqa: BLE001 - naming must never break a run
                logger.debug("Slug generation failed: %s", exc)

        if not raw:
            try:
                from src.llm.client import LLMClient

                raw = LLMClient.keyword_query(prompt, max_words=4)
            except Exception as exc:  # noqa: BLE001 - slug fallback is best-effort
                logger.debug("Slug keyword extraction failed: %s", exc)
                raw = prompt

        return self._slugify(raw)

    @staticmethod
    def _slugify(text: str, max_words: int = 5, max_len: int = 48) -> str:
        """Reduce arbitrary text to a safe file-name slug."""
        if not text:
            return ""
        text = text.lower()
        text = re.sub(r"[^a-z0-9]+", "-", text)
        text = re.sub(r"-{2,}", "-", text).strip("-")
        words = [word for word in text.split("-") if word][:max_words]
        slug = "-".join(words)
        if len(slug) > max_len:
            slug = slug[:max_len].rstrip("-")
        return slug

    def _deal_to_dict(
        self, analysis: DealAnalysis, rank: int, is_top_pick: bool
    ) -> dict:
        deal = analysis.deal
        price_out, currency_out = self._format_price(deal)
        quote = getattr(deal, "price_quote", None)
        return {
            "rank": rank,
            "is_top_pick": is_top_pick,
            "url": deal.url,
            "title": deal.title,
            "price_eur": deal.price_eur,
            "price": price_out,
            "currency": currency_out,
            "effective_price_eur": comparable_price(deal),
            "price_kind": quote.kind.value if quote is not None else "unknown",
            "price_trust": quote.trust if quote is not None else 1.0,
            "price_warnings": list(quote.warnings) if quote is not None else [],
            "price_breakdown": self._price_breakdown_dict(deal),
            "price_marker": self._price_marker(deal),
            "original_price": deal.original_price,
            "original_currency": deal.original_currency,
            "condition": deal.condition,
            "condition_label": CONDITION_LABELS.get(deal.condition, deal.condition),
            "category": deal.category,
            "site_name": deal.site_name,
            "domain": analysis.domain,
            "seller_type": analysis.seller_type,
            "warranty": analysis.warranty,
            "metadata": deal.metadata,
            "is_laptop": analysis.is_laptop,
            "wrong_form_factor": analysis.wrong_form_factor,
            "matches_requirements": analysis.matches_requirements,
            "score": analysis.score,
            "llm_score": analysis.llm_score,
            "verdict": analysis.verdict,
            "notes": analysis.notes,
            "pros": analysis.pros,
            "cons": analysis.cons,
            "specs": analysis.specs,
            "spec_coverage": analysis.spec_coverage,
            "alternatives": analysis.alternatives,
            "also_at": analysis.also_at,
            "score_breakdown": analysis.score_breakdown,
        }

    def _collect_sources(
        self, analyses: list[DealAnalysis]
    ) -> list[tuple[str, WebSource]]:
        search_config = self.full_config.search
        if not search_config.sources:
            return []
        limit = max(1, int(search_config.source_count))
        collected: list[tuple[str, WebSource]] = []
        seen: set[str] = set()
        for analysis in analyses:
            try:
                found = search_web(
                    comparison_query(analysis.deal.title), max_results=limit
                )
            except Exception as exc:  # noqa: BLE001 - sources are optional
                logger.debug("Source search failed: %s", exc)
                continue
            for source in found:
                if source.url in seen:
                    continue
                seen.add(source.url)
                collected.append((analysis.deal.title, source))
                if len(collected) >= limit:
                    return collected
        return collected

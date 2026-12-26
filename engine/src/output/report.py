"""Markdown rendering for deal reports.

Split out of :mod:`src.output.processor`. :class:`ReportMixin` turns the
analysed listings into the human-readable report: the winner and runner-up
cards, the "all found" table, the comparison, price-history charts and the
optional sections (shops searched, price alerts, filtered-out listings).
"""

from __future__ import annotations

import logging

from src.config.models import Condition
from src.domain.deal import Deal
from src.output.analysis import DealAnalysis, wants_pc_details
from src.output.domains import get
from src.research.web_search import WebSource
from src.searcher.pricing import comparable_price
from src.searcher.site_selection import SitePlan

logger = logging.getLogger(__name__)

CONDITION_LABELS = {
    "new": "New",
    "used": "Used",
    "refurbished": "Refurbished",
    "open_box": "Open box",
    "unknown": "Unknown",
}

SELLER_LABELS = {
    "retailer": "Retailer",
    "marketplace": "Marketplace",
    "classifieds": "Private seller (classifieds)",
    "auction": "Auction",
}

VERDICT_LABELS = {
    "buy": "✅ Good buy",
    "watch": "⚠️ Watch",
    "skip": "⛔ Skip",
}


from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from src.output.host import ReportHost as _Host
else:
    _Host = object


class ReportMixin(_Host):
    """Markdown rendering methods for :class:`ResultProcessor`."""

    async def _llm_pick_winners(self, relevant, prompt):
        """Ask the LLM to pick winners: cheapest, best overall, best price/performance.

        Returns a list of deal URLs (up to 3) or None on failure.
        """
        if not self.llm or not relevant:
            return None
        # Build a compact summary
        lines = []
        for i, a in enumerate(relevant[:25], 1):
            d = a.deal
            lines.append(
                f"{i}. {d.title[:80]} | {comparable_price(d)} EUR | {d.condition} | "
                f"score {a.score:.0f} | {d.site_name} | {d.url}"
            )
        summary = "\n".join(lines)
        system = (
            "You are a shopping advisor. Given a list of deals, pick exactly 3 winners:\n"
            "1) cheapest: lowest price that is still usable\n"
            "2) best: highest overall value (quality, specs, condition)\n"
            "3) best_value: best price/performance ratio\n"
            "Return ONLY a JSON object: {\"cheapest\": <index>, \"best\": <index>, "
            "\"best_value\": <index>, \"reason\": \"short explanation\"}. "
            "Indices are 1-based from the list. Do not invent indices."
        )
        user = f"Request: {prompt or 'n/a'}\n\nDeals:\n{summary}"
        try:
            raw = await self.llm._chat(system, user, max_tokens=200)
            import json
            import re
            m = re.search(r"\{.*\}", raw, re.S)
            if not m:
                return None
            data = json.loads(m.group(0))
            urls = []
            for key in ("cheapest", "best", "best_value"):
                idx = data.get(key)
                if isinstance(idx, int) and 1 <= idx <= len(relevant[:25]):
                    urls.append(relevant[idx - 1].deal.url)
            # dedupe preserving order
            seen = set()
            out = []
            for u in urls:
                if u and u not in seen:
                    seen.add(u)
                    out.append(u)
            return out or None
        except Exception as exc:
            logger.debug("LLM winner selection failed: %s", exc)
            return None

    def _to_markdown(
        self,
        prompt: str | None,
        relevant: list[DealAnalysis],
        filtered: list[DealAnalysis],
        timestamp: str,
        top_picks: set[str],
        site_plan: SitePlan | None = None,
        price_alerts: list[dict] | None = None,
    ) -> str:
        lines: list[str] = [f"# Deal Search Results — {timestamp}", ""]
        if prompt:
            lines += [f"**Query:** {prompt}", ""]
        lines.append(
            f"**Relevant deals:** {len(relevant)} · "
            f"**Filtered out:** {len(filtered)}"
        )
        lines.append("")
        notice = self._ranking_notice()
        if notice and (relevant or filtered):
            lines += [f"> ⚠️ {notice}", ""]
        site_plan_lines = (
            self._site_plan_lines(site_plan) if site_plan is not None else []
        )

        if not relevant:
            lines.append("No deals matching the request were found.")
            lines += site_plan_lines
            if filtered:
                lines += ["", "## Filtered out", ""]
                lines += self._filtered_lines(filtered)
            return "\n".join(lines) + "\n"

        self._populate_cross_site_links(relevant)
        top = self._top_three(relevant, top_picks)
        lines += ["## Winner", ""]
        lines += self._deal_card(top[0][1], 1, top_picks, prompt, label=top[0][0])

        if len(top) > 1:
            lines += ["## Runner-ups", ""]
            for index, (label, analysis) in enumerate(top[1:], 2):
                lines += self._deal_card(
                    analysis, index, top_picks, prompt, label=label
                )

        lines += ["## All found", ""]
        lines += self._all_found_lines(relevant, top_picks)
        lines += self._price_history_lines(relevant)

        if len(top) >= 2:
            lines += self._comparison_lines([analysis for _, analysis in top])
            sources = self._collect_sources([analysis for _, analysis in top])
            if sources:
                winner = top[0][1]
                lines += [
                    f"**Why the winner won:** score {winner.score:.0f}/100, "
                    f"effective price {comparable_price(winner.deal):.2f} EUR, "
                    f"condition {winner.deal.condition or 'unknown'}, "
                    f"{len(sources)} external source(s).",
                    "",
                ]
                lines += self._sources_lines(sources)

        shown_urls = {analysis.deal.url for _, analysis in top}
        others = [
            analysis for analysis in relevant if analysis.deal.url not in shown_urls
        ]
        if others:
            lines += ["---", "", "## Other deals", ""]
            for index, analysis in enumerate(others, len(top) + 1):
                lines += self._deal_card(analysis, index, top_picks, prompt)
        else:
            lines += ["---", ""]

        if site_plan_lines:
            lines += site_plan_lines
        if price_alerts:
            lines += ["", "## Price alerts", ""]
            for alert in price_alerts:
                lines.append(
                    f"- **{alert.get('title', 'Alert')}:** {alert.get('message', '')}"
                )
            lines.append("")
        if filtered:
            lines += ["## Filtered out", ""]
            lines += self._filtered_lines(filtered)

        return "\n".join(lines) + "\n"

    @staticmethod
    def _top_three(
        relevant: list[DealAnalysis], top_picks: set[str]
    ) -> list[tuple[str, DealAnalysis]]:
        """Return the winner plus up to two runner-ups, without duplicates."""
        best = max(relevant, key=lambda analysis: analysis.score)
        cheapest = min(
            relevant, key=lambda analysis: comparable_price(analysis.deal) or float("inf")
        )
        price_performance = max(
            relevant,
            key=lambda analysis: analysis.score / (comparable_price(analysis.deal) or 1.0),
        )

        top: list[tuple[str, DealAnalysis]] = [("🏆 Best overall", best)]
        for label, candidate in (
            ("💰 Cheapest", cheapest),
            ("⚡ Best price/performance", price_performance),
        ):
            if candidate is not None and all(
                candidate is not existing for _, existing in top
            ):
                top.append((label, candidate))

        for analysis in relevant:
            if len(top) >= 3:
                break
            if all(analysis is not existing for _, existing in top):
                top.append(("Runner-up", analysis))
        return top[:3]

    def _all_found_lines(
        self, relevant: list[DealAnalysis], top_picks: set[str]
    ) -> list[str]:
        lines = [
            "| # | Pick | Product | Price | Condition | Site | Score | Verdict | Link |",
            "|---|------|---------|-------|-----------|------|-------|---------|------|",
        ]
        markers: set[str] = set()
        for index, analysis in enumerate(relevant, 1):
            deal = analysis.deal
            price_out, currency_out = self._format_effective_price(deal)
            marker = self._price_marker(deal)
            if marker:
                markers.add(marker)
            pick = "⭐" if deal.url in top_picks else ""
            verdict = VERDICT_LABELS.get(analysis.verdict, analysis.verdict)
            title = self._escape(deal.title)
            if deal.url:
                title = f"[{title}]({deal.url})"
            price_cell = f"{price_out:.2f} {currency_out}"
            if marker:
                price_cell += f" ({marker})"
            lines.append(
                f"| {index} | {pick} | {title} | "
                f"{price_cell} | "
                f"{CONDITION_LABELS.get(deal.condition, deal.condition)} | "
                f"{deal.site_name} | {analysis.score:.0f} | {verdict} | "
                f"[open]({deal.url}) |"
            )
        if markers:
            lines += [
                "",
                "**Price markers:** *new user* = account-gated price; "
                "*coupon* = code required; *from* = lowest variant; "
                "*bundle N pcs* = minimum quantity; "
                "*shipping unknown* = not stated, not treated as free.",
            ]
        lines.append("")
        return lines

    def _price_history_lines(self, relevant: list[DealAnalysis]) -> list[str]:
        try:
            from src.output.charts import price_history_svg
            from src.storage.manager import StorageManager

            storage = StorageManager(self.full_config.storage.db_path)
        except Exception as exc:  # noqa: BLE001 - charts are optional
            logger.debug("Price history storage init failed: %s", exc)
            return []

        charts: list[str] = []
        try:
            for analysis in relevant:
                hist = storage.get_price_history(analysis.deal.url, days=90)
                points = [
                    (
                        row["timestamp"][:10],
                        row.get("effective_price_eur") or row["price_eur"],
                    )
                    for row in (hist or [])
                    if row.get("effective_price_eur") or row.get("price_eur")
                ]
                if len(points) >= 2:
                    svg = price_history_svg(points, title=analysis.deal.title[:40])
                    if svg:
                        charts += [
                            f"### {analysis.deal.title[:60]}",
                            "",
                            svg,
                            "",
                        ]
        except Exception as exc:  # noqa: BLE001 - charts are optional
            logger.debug("Price history chart failed: %s", exc)
            return []
        return ["## Price history", "", *charts] if charts else []

    def _comparison_lines(self, analyses: list[DealAnalysis]) -> list[str]:
        lines = ["## Comparison", ""]
        lines.append(
            "| | "
            + " | ".join(self._escape(a.deal.title[:40]) for a in analyses)
            + " |"
        )
        lines.append("|---|" + "|".join(["---"] * len(analyses)) + "|")
        lines.append(
            "| Price | "
            + " | ".join(f"{comparable_price(a.deal):.2f}" for a in analyses)
            + " |"
        )
        lines.append(
            "| Score | " + " | ".join(f"{a.score:.0f}" for a in analyses) + " |"
        )
        lines.append(
            "| Condition | "
            + " | ".join(a.deal.condition for a in analyses)
            + " |"
        )
        lines.append(
            "| Site | " + " | ".join(a.deal.site_name for a in analyses) + " |"
        )
        spec_keys: list[str] = []
        for analysis in analyses:
            for key in analysis.specs:
                if key not in spec_keys:
                    spec_keys.append(key)
        for key in spec_keys[:6]:
            label = key.replace("_", " ").title()
            lines.append(
                f"| {label} | "
                + " | ".join(a.specs.get(key, "n/a") for a in analyses)
                + " |"
            )
        lines.append(
            "| Link | "
            + " | ".join(f"[open]({a.deal.url})" for a in analyses)
            + " |"
        )
        lines.append("")
        return lines

    @staticmethod
    def _sources_lines(sources: list[tuple[str, WebSource]]) -> list[str]:
        lines = ["## Sources", ""]
        for index, (product, source) in enumerate(sources, 1):
            snippet = f" — {source.snippet[:160]}" if source.snippet else ""
            lines.append(
                f"{index}. [{ReportMixin._escape(source.title)}]"
                f"({source.url}) — for *{ReportMixin._escape(product[:60])}*"
                f"{snippet}"
            )
        lines.append("")
        return lines

    def _deal_card(
        self,
        analysis: DealAnalysis,
        index: int,
        top_picks: set[str],
        prompt: str | None = None,
        label: str = "",
    ) -> list[str]:
        deal = analysis.deal
        price_out, currency_out = self._format_effective_price(deal)
        lines = [f"### {index}. {deal.title}", ""]
        if label:
            lines.append(f"**Pick:** {label}")
            lines.append("")
        lines.append(
            f"- **Price:** {price_out:.2f} {currency_out} "
            f"— {self._price_breakdown(deal)}"
        )
        marker = self._price_marker(deal)
        if marker:
            lines.append(f"- **Price note:** {marker}")
        lines.append(
            f"- **Condition:** {CONDITION_LABELS.get(deal.condition, deal.condition)}"
        )
        lines.append(f"- **Site:** {deal.site_name}")
        profile = analysis.profile or get(analysis.domain)
        total = len(profile.key_specs)
        if total:
            stated = len(analysis.spec_coverage.get("stated", []))
            lines.append(
                f"- **Domain: {analysis.domain}** — {stated}/{total} specs stated"
            )
        else:
            lines.append(f"- **Domain: {analysis.domain}**")
        if analysis.seller_type:
            seller_label = SELLER_LABELS.get(analysis.seller_type, analysis.seller_type)
            lines.append(f"- **Seller:** {seller_label}")
        if analysis.warranty:
            lines.append(f"- **Warranty:** {analysis.warranty}")
        lines.append(f"- **Link:** [{deal.url}]({deal.url})")
        lines.append(
            f"- **Score:** {analysis.score:.0f}/100 · "
            f"**Verdict:** {VERDICT_LABELS.get(analysis.verdict, analysis.verdict)}"
            + (" · ⭐ Top pick" if deal.url in top_picks else "")
        )
        lines.append("")
        if analysis.notes:
            lines.append(f"**Assessment:** {analysis.notes}")
            lines.append("")

        if analysis.specs:
            lines.append("**Specs found in the listing:**")
            for label, value in analysis.specs.items():
                pretty_label = {
                    "cpu": "CPU",
                    "ram": "RAM",
                    "gpu": "GPU",
                    "wheel_size": "Wheel size",
                    "frame_size": "Frame size",
                    "suspension": "Suspension",
                    "brakes": "Brakes",
                    "drivetrain": "Drivetrain",
                }.get(label, label.replace("_", " ").title())
                lines.append(f"- {pretty_label}: {value}")
            lines.append("")

        if analysis.pros:
            lines.append("**✅ Pros**")
            lines += [f"- {pro}" for pro in analysis.pros]
            lines.append("")

        if analysis.cons:
            lines.append("**❌ Cons**")
            lines += [f"- {con}" for con in analysis.cons]
            lines.append("")

        if analysis.alternatives:
            lines.append("**🔄 Alternatives to consider**")
            for alt in analysis.alternatives:
                price = alt.get("price_eur")
                price_text = f"{price:.0f} €" if isinstance(price, (int, float)) else "price n/a"
                why = f" — {alt['why']}" if alt.get("why") else ""
                lines.append(f"- **{alt['title']}** ({price_text}){why}")
            lines.append("")

        if analysis.also_at:
            lines.append("**🔗 Also at**")
            for other in analysis.also_at:
                price = other.get("price_eur")
                price_text = (
                    f"{price:.2f} €" if isinstance(price, (int, float)) else "price n/a"
                )
                lines.append(
                    f"- [{other['site_name']}]({other['url']}) — {price_text}"
                )
            lines.append("")

        if analysis.score_breakdown:
            lines.append("**📊 Score breakdown**")
            lines.append("")
            lines.append("| Criterion | Score |")
            lines.append("|-----------|-------|")
            for label, score_value in analysis.score_breakdown.items():
                lines.append(f"| {label} | {score_value:.0f}/100 |")
            lines.append("")

        lines.append("**Before you buy**")
        for check in self._checklist(deal, analysis, prompt):
            lines.append(f"- {check}")
        lines += ["", "---", ""]
        return lines

    @staticmethod
    def _checklist(
        deal: Deal, analysis: DealAnalysis, prompt: str | None = None
    ) -> list[str]:
        pc = wants_pc_details(analysis.domain, prompt)
        if deal.condition in (Condition.NEW, Condition.OPEN_BOX):
            items = [
                "Confirm the warranty length and who honours it.",
                "Check the return window and who pays return shipping.",
            ]
            if pc:
                items.append(
                    "Verify the box contains the power adapter and mounting kit."
                )
            else:
                items.append("Verify the box contains all listed accessories and parts.")
        else:
            items = [
                (
                    "Test the device before paying (boot, ports, Wi-Fi, thermals)."
                    if pc
                    else "Inspect the item in person before paying — check for "
                    "damage, wear and missing parts."
                ),
                "Ask for the purchase receipt and any remaining warranty.",
                "Check the seller's history and prefer in-person pickup.",
            ]
            if pc:
                items.append("Confirm the exact RAM and SSD configuration in person.")
                if not analysis.specs.get("ram"):
                    items.append(
                        "Ask for a screenshot of the memory configuration."
                    )
        return items

    @staticmethod
    def _site_plan_lines(site_plan: SitePlan) -> list[str]:
        lines = ["## Shops searched", ""]
        if site_plan.selected:
            label = (
                "Selected (requested by the user)"
                if site_plan.requested
                else "Selected automatically"
            )
            lines.append(label + ": " + ", ".join(site_plan.selected) + ".")
        else:
            lines.append("No shop was selected.")
        if site_plan.reasoning:
            lines.append("")
            lines.append(f"Reason: {site_plan.reasoning}.")
        if site_plan.skipped:
            lines.append("")
            skipped = "; ".join(
                f"{item.get('name', '?')} ({item.get('reason', 'skipped')})"
                for item in site_plan.skipped
            )
            lines.append(f"Skipped: {skipped}.")
        lines.append("")
        return lines

    @staticmethod
    def _filtered_lines(filtered: list[DealAnalysis]) -> list[str]:
        lines = [
            "These listings were removed from the ranking:",
            "",
        ]
        lines.append("| Product | Price | Site | Reason | Link |")
        lines.append("|---------|-------|------|--------|------|")
        for analysis in filtered:
            deal = analysis.deal
            reason = analysis.filter_reason or "Form factor does not match the request"
            lines.append(
                f"| {ReportMixin._escape(deal.title)} | "
                f"{comparable_price(deal):.0f} € | {deal.site_name} | "
                f"{ReportMixin._escape(reason)} | [open]({deal.url}) |"
            )
        lines.append("")
        return lines

    @staticmethod
    def _escape(text: str) -> str:
        return (text or "").replace("|", "\\|")

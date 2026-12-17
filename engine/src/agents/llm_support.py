"""Shared LLM plumbing for Diamond Search agents.

Agents must keep working when no LLM is reachable (local model still loading,
all providers down). Every helper here degrades to ``None`` instead of
raising, so each agent can fall back to its deterministic heuristic.
"""

from __future__ import annotations

import logging
import re

from src.llm.formatting import extract_json

logger = logging.getLogger(__name__)


class LLMBackedAgent:
    """Mixin giving an agent optional access to the shared LLMClient."""

    def __init__(self, llm=None, name: str = "", role: str = "") -> None:
        self.llm = llm
        if name:
            self.name = name
        if role:
            self.role = role

    async def _ask(self, system: str, user: str, max_tokens: int = 400) -> str | None:
        """One LLM round-trip. Returns None when no LLM is available/failed."""
        if self.llm is None:
            return None
        try:
            chat = getattr(self.llm, "chat", None)
            if chat is None:
                return None
            result = chat(system, user, max_tokens)
            if hasattr(result, "__await__"):
                result = await result
            text = (result or "").strip()
            return text or None
        except Exception as e:  # noqa: BLE001 - agents must never hard-fail
            logger.warning(f"[{self.name}] LLM call failed: {type(e).__name__}: {e}")
            return None

    async def _ask_json(self, system: str, user: str, max_tokens: int = 400, default=None):
        """Ask for JSON and parse it, tolerating markdown fences and prose."""
        raw = await self._ask(system, user, max_tokens)
        if not raw:
            return default
        parsed = extract_json(raw)
        return parsed if parsed is not None else default


def as_list(value, limit: int) -> list[str]:
    """Coerce an LLM reply into a clean, de-duplicated list of strings."""
    items: list[str] = []
    if isinstance(value, str):
        candidates = re.split(r"[\n;]", value)
    elif isinstance(value, list):
        candidates = value
    else:
        return items

    for c in candidates:
        if isinstance(c, dict):
            c = c.get("query") or c.get("title") or c.get("name") or ""
        if not isinstance(c, str):
            continue
        # Strip list bullets, quotes and brackets from either end.
        c = re.sub(r'^[\s\-*"\'\[\]()]+|[\s\-*"\'\[\]()]+$', "", c)
        c = " ".join(c.split())
        if 2 < len(c) <= 120 and c not in items:
            items.append(c)
    return items[:limit]
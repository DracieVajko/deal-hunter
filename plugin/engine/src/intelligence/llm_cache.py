"""File-based LLM response cache.

Caches LLM responses keyed by (provider, model, prompt_hash) to avoid
re-paying for identical extractions across runs. Cache entries expire after
a configurable TTL (default 24 hours).
"""

from __future__ import annotations

import logging
import time
from pathlib import Path

from src.utils.file_cache import FileJsonCache

logger = logging.getLogger(__name__)


class LLMCache(FileJsonCache):
    """File-based JSON cache for LLM responses."""

    def __init__(self, cache_dir: str | Path | None = None, ttl_seconds: int = 86400):
        super().__init__(
            cache_dir,
            Path.home() / ".cache" / "autodeal" / "llm",
            ttl_seconds,
        )

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def get(self, provider: str, model: str, prompt: str) -> str | None:
        """Return cached response for (provider, model, prompt), or None."""
        key = self._cache_key(provider, model, prompt)
        data = self._read_entry(key)
        if data is None:
            return None
        return data.get("response")

    def set(self, provider: str, model: str, prompt: str, response: str) -> None:
        """Store response for (provider, model, prompt)."""
        key = self._cache_key(provider, model, prompt)
        self._write_entry(
            key,
            {"ts": time.time(), "provider": provider, "model": model, "response": response},
        )

    # ------------------------------------------------------------------
    # Internal
    # ------------------------------------------------------------------

    def _cache_key(self, provider: str, model: str, prompt: str) -> str:
        raw = f"{provider}|{model}|{prompt}"
        return self._hash_key(raw)

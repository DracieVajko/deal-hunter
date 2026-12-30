"""File-based search response cache.

Caches adapter search results keyed by (site, query, filters_hash) to avoid
re-hitting marketplaces for identical searches. TTL configurable (default 1
hour).
"""

from __future__ import annotations

import hashlib
import json
import logging
import time
from pathlib import Path

from src.utils.file_cache import FileJsonCache

logger = logging.getLogger(__name__)


class SearchCache(FileJsonCache):
    """File-based JSON cache for search results."""

    def __init__(self, cache_dir: str | Path | None = None, ttl_seconds: int = 3600):
        super().__init__(
            cache_dir,
            Path.home() / ".cache" / "autodeal" / "search",
            ttl_seconds,
        )

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    def get(self, site: str, query: str, filters: dict | None = None) -> list[dict] | None:
        """Return cached deals for (site, query, filters), or None."""
        key = self._cache_key(site, query, filters)
        data = self._read_entry(key, unlink_corrupt=True)
        if data is None:
            return None
        return data.get("deals")

    def set(self, site: str, query: str, deals: list[dict], filters: dict | None = None) -> None:
        """Store deals for (site, query, filters)."""
        if not deals:
            # Don't cache empty results (likely blocked sites)
            return
        key = self._cache_key(site, query, filters)
        self._write_entry(
            key,
            {
                "ts": time.time(),
                "site": site,
                "query": query,
                "deals": deals,
                "count": len(deals),
            },
        )

    def stats(self) -> dict:
        """Return cache statistics."""
        entries = list(self.cache_dir.glob("*.json"))
        total_deals = 0
        for path in entries:
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                total_deals += data.get("count", 0)
            except (json.JSONDecodeError, OSError):
                pass
        return {
            "entries": len(entries),
            "total_deals": total_deals,
            "cache_dir": str(self.cache_dir),
            "ttl_seconds": self.ttl_seconds,
        }

    # ------------------------------------------------------------------
    # Internal
    # ------------------------------------------------------------------

    def _cache_key(self, site: str, query: str, filters: dict | None = None) -> str:
        filters_json = json.dumps(filters or {}, sort_keys=True, ensure_ascii=False)
        filters_hash = hashlib.sha256(filters_json.encode("utf-8")).hexdigest()[:16]
        raw = f"{site}|{query}|{filters_hash}"
        return self._hash_key(raw)

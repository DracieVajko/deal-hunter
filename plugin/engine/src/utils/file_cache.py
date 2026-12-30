"""Small file-backed JSON cache primitives shared by LLM/search caches."""

from __future__ import annotations

import hashlib
import json
import logging
import time
from pathlib import Path
from typing import Any

from src.utils.fileio import write_text_atomic

logger = logging.getLogger(__name__)


class FileJsonCache:
    """JSON file cache with TTL expiry and atomic writes."""

    def __init__(self, cache_dir: str | Path | None, default_dir: Path, ttl_seconds: int):
        self.cache_dir = Path(cache_dir or default_dir)
        self.cache_dir.mkdir(parents=True, exist_ok=True)
        self.ttl_seconds = ttl_seconds

    def _path_for_key(self, key: str) -> Path:
        return self.cache_dir / f"{key}.json"

    def _read_entry(self, key: str, *, unlink_corrupt: bool = False) -> dict[str, Any] | None:
        path = self._path_for_key(key)
        if not path.exists():
            return None
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError):
            if unlink_corrupt:
                try:
                    path.unlink()
                except OSError:
                    pass
            return None
        if not isinstance(data, dict):
            if unlink_corrupt:
                try:
                    path.unlink()
                except OSError:
                    pass
            return None
        if time.time() - float(data.get("ts", 0) or 0) > self.ttl_seconds:
            try:
                path.unlink()
            except OSError:
                pass
            return None
        return data

    def _write_entry(self, key: str, data: dict[str, Any]) -> None:
        path = self._path_for_key(key)
        try:
            write_text_atomic(path, json.dumps(data, ensure_ascii=False))
        except OSError as exc:
            logger.debug("Failed to write cache entry %s: %s", key, exc)

    @staticmethod
    def _hash_key(raw: str) -> str:
        return hashlib.sha256(raw.encode("utf-8")).hexdigest()[:32]

    def clear(self) -> int:
        """Remove all cache entries. Returns count removed."""
        count = 0
        for path in self.cache_dir.glob("*.json"):
            try:
                path.unlink()
                count += 1
            except OSError:
                pass
        return count

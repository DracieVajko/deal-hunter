"""Compatibility re-export of the canonical site catalogue.

The catalogue lives in :mod:`src.domain.site_registry` so agents can depend on
domain data without importing searcher internals.
"""

from src.domain.site_registry import (
    DEFAULT_DISCOVERY_QUERIES,
    SITE_DISCOVERY_OVERRIDES,
    SITES,
    SiteSpec,
    by_id,
    by_status,
    seed_query,
    sites_for,
    summary,
)

__all__ = [
    "DEFAULT_DISCOVERY_QUERIES",
    "SITE_DISCOVERY_OVERRIDES",
    "SITES",
    "SiteSpec",
    "by_id",
    "by_status",
    "seed_query",
    "sites_for",
    "summary",
]

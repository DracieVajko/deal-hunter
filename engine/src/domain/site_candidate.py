"""Candidate site passed to the location-aware selector and agents."""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True)
class SiteCandidate:
    """One site the searcher may open."""

    id: str
    name: str
    country: str
    currency: str
    categories: tuple[str, ...]
    conditions: tuple[str, ...]
    status: str = "planned"
    adapter_class: str = ""
    notes: str = ""
    specialties: tuple[str, ...] = ()

    def carries(self, category: str, condition: str) -> bool:
        """True when the site can serve this category/condition."""
        if category not in ("any",) and category not in self.categories:
            return False
        return not (condition not in ("any",) and condition not in self.conditions)

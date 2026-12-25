"""Build the adapter for a configured shop the same way for every caller."""

from __future__ import annotations

from src.config.website import WebsiteConfig
from src.searcher.site_profiles import load_profiles
from src.searcher.site_registry import by_id

from . import get_adapter
from .base import BaseAdapter
from .profile_adapter import ProfileAdapter


def build_adapter(site: WebsiteConfig) -> BaseAdapter:
    """Adapter bound to *site*'s own address and currency.

    The diagnostics used the bare adapter class: they tested the class default
    (alza.sk for alza_cz) and reported every profile-only shop as broken.
    Raises ValueError when the shop has neither an adapter nor a ready profile.
    """
    currency = (site.currency or "").upper()
    if not currency:
        spec = by_id(site.name)
        currency = spec.currency if spec is not None else "EUR"
    try:
        adapter_cls = get_adapter(site.adapter_class)
    except ValueError:
        profile = load_profiles().get(site.name)
        if (
            profile is None
            or not profile.is_runtime_ready
            or profile.base_url.rstrip("/") != site.base_url.rstrip("/")
        ):
            raise
        return ProfileAdapter(base_url=site.base_url, profile=profile, currency=currency)
    return adapter_cls(base_url=site.base_url, currency=currency)

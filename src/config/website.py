"""Website search configuration model."""

from __future__ import annotations

from typing import Any

from pydantic import BaseModel

from src.config.enums import Category, Condition


class WebsiteConfig(BaseModel):
    name: str
    base_url: str
    enabled: bool = True
    adapter_class: str  # matches ADAPTER_REGISTRY key
    categories: list[Category] = [Category.ANY]
    conditions: list[Condition] = [Condition.ANY]
    requires_login: bool = False
    extra_params: dict[str, Any] = {}
    # Market the site belongs to (SK, CZ, DE, EU) and the currency it lists
    # prices in. Used to rank sites by the user's location and to convert
    # prices to EUR. Empty means "take it from the site registry".
    country: str = ""
    currency: str = ""

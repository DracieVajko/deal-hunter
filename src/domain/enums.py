"""Domain enums shared by config, agents, searcher and storage."""

from __future__ import annotations

from enum import StrEnum


class Condition(StrEnum):
    NEW = "new"
    USED = "used"
    REFURBISHED = "refurbished"
    OPEN_BOX = "open_box"
    MARKETPLACE = "marketplace"
    ANY = "any"


class Category(StrEnum):
    ELECTRONICS = "electronics"
    APPLIANCES = "appliances"
    AUTO = "auto"
    HOME = "home"          # furniture, interior, DIY, garden
    HOBBY = "hobby"        # sport, outdoor, tools, models
    GENERAL = "general"
    ANY = "any"

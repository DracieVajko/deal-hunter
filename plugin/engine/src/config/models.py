"""Configuration models facade.

Submodules own their concerns: :mod:`enums`, :mod:`website`, :mod:`llm` and
:mod:`app`. Existing ``src.config.models`` imports keep working via re-export.
"""

from src.config.app import (
    AppConfig,
    BrowserConfig,
    DiamondSearchConfig,
    NotificationChannelConfig,
    NotificationConfig,
    OutputConfig,
    ScheduleConfig,
    ScheduleTaskConfig,
    SearchConfig,
    SpecsResearchConfig,
    StorageConfig,
)
from src.config.enums import Category, Condition
from src.config.llm import (
    LLMConfig,
    LLMAPIConfig,
    LLMLocalConfig,
    LocalCoordinationConfig,
)
from src.config.website import WebsiteConfig

__all__ = [
    "AppConfig",
    "BrowserConfig",
    "Category",
    "Condition",
    "DiamondSearchConfig",
    "LLMConfig",
    "LLMAPIConfig",
    "LLMLocalConfig",
    "LocalCoordinationConfig",
    "NotificationChannelConfig",
    "NotificationConfig",
    "OutputConfig",
    "ScheduleConfig",
    "ScheduleTaskConfig",
    "SearchConfig",
    "SpecsResearchConfig",
    "StorageConfig",
    "WebsiteConfig",
]

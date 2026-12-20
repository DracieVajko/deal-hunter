"""Top-level application configuration sections and AppConfig."""

from __future__ import annotations

from typing import Any, Literal

from pydantic import BaseModel, Field

from src.config.llm import LLMConfig
from src.config.website import WebsiteConfig


class NotificationChannelConfig(BaseModel):
    name: str = "console"
    type: Literal["console", "webhook", "discord", "email"] = "console"
    cooldown_seconds: int = 3600
    rate_limit: int = 10
    settings: dict[str, Any] = {}


class NotificationConfig(BaseModel):
    channels: list[NotificationChannelConfig] = []
    default_cooldown_seconds: int = 3600


class OutputConfig(BaseModel):
    format: Literal["json", "markdown", "both"] = "both"
    # Reports are written under reports/<slug>/ so each search type has its
    # own folder. Change to "./results" to keep the legacy flat layout.
    directory: str = "./reports"
    # How many historical runs to keep per search type. Older run files are
    # pruned automatically; the deals themselves live in data/deals.db.
    keep_runs: int = 5
    # Force a product domain (bike, computer, phone, car, furniture, generic).
    # Empty means auto-detect from the listing text.
    domain: str = ""
    # Optional spreadsheet exports next to the JSON/Markdown report.
    export_csv: bool = True
    export_xlsx: bool = True


class ScheduleTaskConfig(BaseModel):
    name: str
    prompt_file: str
    times: list[str]  # ["08:00", "20:00"]
    enabled: bool = True


class ScheduleConfig(BaseModel):
    tasks: list[ScheduleTaskConfig] = []


class BrowserConfig(BaseModel):
    cdp_endpoint: str = "http://127.0.0.1:9222"
    browser_id: str | None = None
    browser_executable: str | None = None
    use_persistent_context: bool = True
    user_data_dir: str = "./browser_profile"
    separate_profiles: bool = True
    headless: bool = True  # Run headless by default (no admin prompts)
    slow_mo: int = 0  # Slow down operations by N ms (useful for debugging)
    # Disable the Chrome sandbox. Required in many container/CI environments;
    # opt-in only because it weakens process isolation.
    no_sandbox: bool = True
    # Reuse cookies/credentials between runs instead of a fresh profile.
    storage_state: str | None = None
    # Accept self-signed certificates. Off by default; a MITM proxy that
    # re-signs TLS needs this opt-in.
    ignore_https_errors: bool = False
    # Do not download/decode images when scraping. Text extraction reads image
    # URLs from the DOM, which still works; this only saves bandwidth, renderer
    # memory and CPU. Has no effect when attached to an existing browser (CDP).
    block_images: bool = True
    # Sites that need a manual login on first run (adapter id list).
    login_sites: list[str] = ["facebook", "ebay"]


class StorageConfig(BaseModel):
    db_path: str = "./data/deals.db"


class DiamondSearchConfig(BaseModel):
    """Configuration for Diamond Search 7-agent pipeline."""
    enabled: bool = True
    max_rounds: int = 3
    research_parallel: bool = True
    expertise_parallel: bool = True
    price_sequential: bool = True
    llm_model_override: str | None = None
    confidence_threshold: float = 0.7
    llm_call_budget: int = 50
    llm_token_budget: int = 100000


class SpecsResearchConfig(BaseModel):
    """Configuration for item specs research (replacement finder foundation)."""
    enabled: bool = True
    default_category: str = "auto"
    max_sources: int = 5
    max_review_snippets: int = 8


class SearchConfig(BaseModel):
    websites: list[WebsiteConfig] = []
    default_filters: dict[str, str | float] = Field(default_factory=dict)
    winners_count: int = 3
    max_rounds: int = 3
    retry_on_empty: bool = True
    prune_after_days: int = 30
    user_country: str = "SK"
    user_city: str = ""
    max_sites: int = 0
    concurrency: int = 3
    sources: bool = True
    source_count: int = 5
    default_currency: str = ""
    currency_rates: dict[str, float] = Field(default_factory=dict)
    enrich_limit: int = 20
    diamond_search: DiamondSearchConfig = DiamondSearchConfig()
    specs_research: SpecsResearchConfig = SpecsResearchConfig()
    pages_per_site: int = 3
    cache_ttl_seconds: int = 3600


class AppConfig(BaseModel):
    search: SearchConfig = SearchConfig()
    llm: LLMConfig = LLMConfig()
    output: OutputConfig = OutputConfig()
    schedule: ScheduleConfig = ScheduleConfig()
    browser: BrowserConfig = BrowserConfig()
    storage: StorageConfig = StorageConfig()
    notifications: NotificationConfig = NotificationConfig()


DiamondSearchConfig.model_rebuild()
SearchConfig.model_rebuild()
AppConfig.model_rebuild()

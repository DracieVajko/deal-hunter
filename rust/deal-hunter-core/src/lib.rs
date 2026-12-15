//! Deal Hunter Core - Lightweight multi-marketplace deal finder
//!
//! This crate provides the core functionality for searching deals across
//! multiple marketplaces, with support for MCP servers, plugins, and desktop tools.

pub mod models;
pub mod config;
pub mod storage;
pub mod search;
pub mod adapters;
pub mod browser;
pub mod scheduler;
pub mod mcp;
pub mod plugin;
pub mod vision;
pub mod ai_search;
pub mod error;

// Re-export error types
pub use error::{DealHunterError, Result};

// Re-export model types
pub use models::{
    Deal, DealId, Condition, Category, SellerType, ShippingType, SortOrder,
    SearchFilters, SearchResult, SiteConfig, SiteSelectors,
    SearchRequest, SearchResponse,
    ScheduledJob, ScheduleConfig, JobPriority,
    WatchlistItem, PricePoint, AlertRule, PriceAlert,
    MarketplaceAdapter, BrowserSession, ElementHandle,
};

// Re-export config types (excluding those that conflict with browser/vision)
pub use config::{
    AppConfig, SearchConfig, StorageConfig, 
    LlmConfig, NotificationConfig, SchedulerConfig,
    McpConfig, PluginConfig, DesktopConfig, DiamondSearchConfig,
    LocalCoordinationConfig, LocalLlmConfig, ApiLlmConfig, NotificationChannelConfig,
    ScheduledTaskConfig,
};

// Re-export storage
pub use storage::StorageManager;

// Re-export search
pub use search::{SearchEngine, SearchService};

// Re-export adapters
pub use adapters::{AdapterRegistry};

// Re-export browser
pub use browser::{BrowserManager, BrowserConfig, BrowserBackend,
    DesktopCapability, DesktopToolType, DesktopTool, DesktopSession};

// Re-export scheduler
pub use scheduler::{SchedulerService, ScheduleInstaller};

// Re-export MCP
pub use mcp::{McpServer, McpTool, McpToolCall, McpToolResult, McpContent, stdio};

// Re-export plugin
pub use plugin::{CindyPlugin, PluginContext, PluginSettings, PluginToolCall, PluginToolResult, cindy_entry};

// Re-export vision
pub use vision::{VisionAnalyzer, VisionConfig, VisionFactory, GpuSpecs, OpenAIVisionAnalyzer, LocalVisionAnalyzer};

// Re-export AI search
pub use ai_search::{AiSearchConfig, AiConfigExtractor, run_ai_search, SpecType, SearchStrategy, SpecFilter, PriceRange};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deal_serialization() {
        let deal = Deal::new(
            "https://example.com/item/123".to_string(),
            "RTX 3060 12GB".to_string(),
            150.0,
            "EUR".to_string(),
            "bazos".to_string(),
        );
        let json = serde_json::to_string(&deal).unwrap();
        let parsed: Deal = serde_json::from_str(&json).unwrap();
        assert_eq!(deal.url, parsed.url);
        assert_eq!(deal.title, parsed.title);
    }
}
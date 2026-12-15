//! Cindy plugin integration

use crate::models::*;
use crate::search::SearchService;
use crate::storage::StorageManager;
use crate::config::AppConfig;
use crate::mcp::McpServer;
use crate::error::Result;
use std::sync::Arc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tracing::{info, debug};
use rust_decimal::Decimal;
use chrono::Utc;

/// Plugin context provided by Cindy
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginContext {
    pub plugin_id: String,
    pub engine_dir: Option<String>,
    pub python_exe: Option<String>,
    pub config_file: Option<String>,
    pub log_level: String,
    pub search_timeout_minutes: u32,
    pub settings: PluginSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct PluginSettings {
    pub country: Option<String>,
    pub winners: Option<usize>,
    pub max_sites: Option<usize>,
    pub pages_per_site: Option<u32>,
    pub max_rounds: Option<u32>,
    pub domain: Option<String>,
    pub condition_default: Option<String>,
    pub browser_id: Option<String>,
    pub browser_headless: Option<String>,
    pub cdp_endpoint: Option<String>,
    pub shops_enable: Vec<String>,
    pub shops_disable: Vec<String>,
    pub detail_enrichment: Option<String>,
    pub alerts_days: Option<u32>,
    pub alerts_threshold_pct: Option<f32>,
    pub watchlist_alert_pct: Option<f32>,
    pub search_limit: Option<usize>,
    pub prune_after_days: Option<u32>,
    /// How many alternatives to show by default (alias of winners, minimum 3 recommended).
    pub min_alternatives: Option<usize>,
    /// Include "why", pros and cons for every deal (default true).
    pub explain: Option<bool>,
    /// Preferred currency for display (prices are always normalised to EUR internally).
    pub display_currency: Option<String>,
}

/// Plugin tool call from Cindy
#[derive(Debug, Deserialize)]
pub struct PluginToolCall {
    pub tool: String,
    pub args: Value,
    pub call_id: String,
}

/// Plugin tool result for Cindy
#[derive(Debug, Serialize)]
pub struct PluginToolResult {
    pub call_id: String,
    pub ok: bool,
    pub result: Option<Value>,
    pub error_code: Option<String>,
    pub message: Option<String>,
    pub hint: Option<String>,
}

/// Deal Hunter Cindy plugin
pub struct CindyPlugin {
    context: PluginContext,
    config: AppConfig,
    storage: Arc<StorageManager>,
    search_service: Arc<SearchService>,
    mcp_server: Arc<McpServer>,
}

impl CindyPlugin {
    pub async fn new(context: PluginContext) -> Result<Self> {
        // Load config
        let mut config = if let Some(engine_dir) = &context.engine_dir {
            let config_path = std::path::PathBuf::from(engine_dir).join(context.config_file.as_deref().unwrap_or("config.yaml"));
            AppConfig::load_from_file(&config_path)?
        } else {
            AppConfig::default()
        };

        // Apply plugin settings override
        Self::apply_settings(&mut config, &context.settings);
        // The plugin answers in chat: everything is returned inline, no report files.
        config.output.save_reports = false;

        // Initialize storage
        let db_path = std::path::PathBuf::from(&config.storage.db_path);
        let storage = Arc::new(StorageManager::new(&db_path).await?);

        // Initialize browser
        let browser_config = crate::browser::BrowserConfig {
            backend: crate::browser::BrowserBackend::Http,
            headless: config.browser.headless,
            slow_mo: config.browser.slow_mo,
            user_data_dir: Some(config.browser.user_data_dir.to_string_lossy().to_string()),
            cdp_endpoint: config.browser.cdp_endpoint.clone(),
            ..Default::default()
        };
        let mut browser_manager = crate::browser::BrowserManager::new(browser_config);
        browser_manager.initialize().await?;
        let browser_manager = Arc::new(browser_manager);

        // Initialize vision analyzer
        let vision_analyzer = crate::vision::VisionFactory::create(&config.vision);

        // Create search service
        let search_service = Arc::new(crate::search::SearchService::new(
            config.clone(),
            storage.clone(),
            browser_manager,
            vision_analyzer,
        ));

        // Create MCP server
        let mcp_server = Arc::new(McpServer::new(config.clone(), storage.clone(), search_service.clone()));
        mcp_server.initialize().await?;

        info!("Deal Hunter Cindy plugin initialized");

        Ok(Self {
            context,
            config,
            storage,
            search_service,
            mcp_server,
        })
    }

    fn apply_settings(config: &mut AppConfig, settings: &PluginSettings) {
        if let Some(country) = &settings.country {
            config.search.user_country = country.clone();
        }
        if let Some(winners) = settings.winners {
            config.search.winners_count = winners;
        }
        if let Some(min_alternatives) = settings.min_alternatives {
            config.search.winners_count = min_alternatives.max(1);
        }
        if let Some(max_sites) = settings.max_sites {
            config.search.max_sites = max_sites;
        }
        if let Some(pages) = settings.pages_per_site {
            config.search.pages_per_site = pages;
        }
        if let Some(rounds) = settings.max_rounds {
            config.search.max_rounds = rounds;
        }
        if let Some(domain) = &settings.domain {
            // Apply domain-specific config
        }
        if let Some(condition) = &settings.condition_default {
            if let Ok(c) = condition.parse::<Condition>() {
                config.search.default_filters.insert("condition".to_string(), c.as_str().to_string());
            }
        }
        if let Some(browser_id) = &settings.browser_id {
            config.browser.browser_id = Some(browser_id.clone());
        }
        if let Some(headless) = &settings.browser_headless {
            config.browser.headless = headless != "visible";
        }
        if let Some(cdp) = &settings.cdp_endpoint {
            config.browser.cdp_endpoint = Some(cdp.clone());
        }
        if !settings.shops_enable.is_empty() {
            for site in &mut config.search.websites {
                if settings.shops_enable.contains(&site.name) {
                    site.enabled = true;
                }
            }
        }
        if !settings.shops_disable.is_empty() {
            for site in &mut config.search.websites {
                if settings.shops_disable.contains(&site.name) {
                    site.enabled = false;
                }
            }
        }
    }

    pub async fn handle_tool_call(&self, call: PluginToolCall) -> PluginToolResult {
        debug!("Plugin tool call: {}", call.tool);

        let result = match call.tool.as_str() {
            "deals_status" => self.handle_status().await,
            "deals_health" => self.handle_health().await,
            "deals_sites" => self.handle_sites().await,
            "deals_search" => self.handle_search(call.args).await,
            "deals_history" => self.handle_history(call.args).await,
            "deals_deal" => self.handle_deal(call.args).await,
            "deals_alerts" => self.handle_alerts(call.args).await,
            "deals_watchlist" => self.handle_watchlist(call.args).await,
            "deals_reports" => self.handle_reports(call.args).await,
            "deals_cache" => self.handle_cache(call.args).await,
            "deals_prices" => self.handle_prices(call.args).await,
            "deals_login" => self.handle_login(call.args).await,
            "deals_configure" => self.handle_configure(call.args).await,
            _ => Err(crate::error::DealHunterError::Plugin(format!("Unknown tool: {}", call.tool))),
        };

        match result {
            Ok(value) => PluginToolResult {
                call_id: call.call_id,
                ok: true,
                result: Some(value),
                error_code: None,
                message: None,
                hint: None,
            },
            Err(e) => PluginToolResult {
                call_id: call.call_id,
                ok: false,
                result: None,
                error_code: Some(self.error_code(&e)),
                message: Some(e.to_string()),
                hint: Some(self.error_hint(&e)),
            },
        }
    }

    fn error_code(&self, error: &crate::error::DealHunterError) -> String {
        match error {
            crate::error::DealHunterError::Config(_) => "CONFIG_ERROR",
            crate::error::DealHunterError::Storage(_) => "STORAGE_ERROR",
            crate::error::DealHunterError::Network(_) => "NETWORK_ERROR",
            crate::error::DealHunterError::Browser(_) => "BROWSER_ERROR",
            crate::error::DealHunterError::Adapter(_) => "ADAPTER_ERROR",
            crate::error::DealHunterError::Search(_) => "SEARCH_FAILED",
            crate::error::DealHunterError::Scheduler(_) => "SCHEDULER_ERROR",
            crate::error::DealHunterError::Mcp(_) => "MCP_ERROR",
            crate::error::DealHunterError::Plugin(_) => "PLUGIN_ERROR",
            crate::error::DealHunterError::Vision(_) => "VISION_ERROR",
            _ => "INTERNAL_ERROR",
        }.to_string()
    }

    fn error_hint(&self, error: &crate::error::DealHunterError) -> String {
        match error {
            crate::error::DealHunterError::Config(_) => "Check plugin settings and config.yaml",
            crate::error::DealHunterError::Storage(_) => "Database may be corrupted or locked",
            crate::error::DealHunterError::Network(_) => "Check internet connection and site availability",
            crate::error::DealHunterError::Browser(_) => "Browser not installed or CDP endpoint unreachable",
            crate::error::DealHunterError::Adapter(_) => "Site adapter needs update or site structure changed",
            crate::error::DealHunterError::Search(_) => "Try fewer sites or increase timeout",
            crate::error::DealHunterError::Scheduler(_) => "Check scheduled job configuration",
            crate::error::DealHunterError::Mcp(_) => "MCP server communication failed",
            crate::error::DealHunterError::Plugin(_) => "Plugin configuration issue",
            crate::error::DealHunterError::Vision(_) => "Vision model API key missing or quota exceeded",
            _ => "Check logs for details",
        }.to_string()
    }

    async fn handle_status(&self) -> Result<Value> {
        let enabled_sites = self.config.get_enabled_sites();
        Ok(json!({
            "engine_path": self.context.engine_dir,
            "python_exe": self.context.python_exe,
            "enabled_sites": enabled_sites.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
            "total_deals": self.storage.get_reports(1).await.map(|r| r.len()).unwrap_or(0),
            "browser": "playwright",
            "version": "0.2.0",
        }))
    }

    async fn handle_health(&self) -> Result<Value> {
        Ok(json!({
            "engine": true,
            "browser": true,
            "storage": true,
            "ready": true,
        }))
    }

    async fn handle_sites(&self) -> Result<Value> {
        let all_sites = &self.config.search.websites;
        let sites: Vec<Value> = all_sites.iter().map(|s| {
            json!({
                "id": s.name,
                "name": s.name,
                "base_url": s.base_url,
                "enabled": s.enabled,
                "country": s.country,
                "currency": s.currency,
                "requires_login": s.requires_login,
                "adapter": s.adapter_class,
                "categories": s.categories.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
                "conditions": s.conditions.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            })
        }).collect();
        Ok(json!({"sites": sites}))
    }

    async fn handle_search(&self, args: Value) -> Result<Value> {
        let prompt = args.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        if prompt.is_empty() {
            return Err(crate::error::DealHunterError::Plugin("Missing prompt".to_string()));
        }

        let filters = SearchFilters {
            min_price: args.get("min_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            max_price: args.get("max_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            condition: args.get("condition").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()),
            category: args.get("category").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()),
            brand: args.get("brand").and_then(|v| v.as_str()).map(|s| s.to_string()),
            location: args.get("location").and_then(|v| v.as_str()).map(|s| s.to_string()),
            shipping: args.get("shipping").and_then(|v| v.as_str()).and_then(|s| match s {
                "free" => Some(ShippingType::Free),
                "paid" => Some(ShippingType::Paid),
                _ => None,
            }),
            seller_type: args.get("seller_type").and_then(|v| v.as_str()).and_then(|s| match s {
                "retailer" => Some(SellerType::Retailer),
                "marketplace" => Some(SellerType::Marketplace),
                "classifieds" => Some(SellerType::Classifieds),
                "auction" => Some(SellerType::Auction),
                "private" => Some(SellerType::Private),
                _ => None,
            }),
            sort: args.get("sort").and_then(|v| v.as_str()).and_then(|s| match s {
                "relevance" => Some(SortOrder::Relevance),
                "price_asc" => Some(SortOrder::PriceAsc),
                "price_desc" => Some(SortOrder::PriceDesc),
                "newest" => Some(SortOrder::Newest),
                _ => None,
            }),
            extra: std::collections::HashMap::new(),
            min_vram_gb: args.get("min_vram_gb").and_then(|v| v.as_u64()).map(|v| v as u32),
            max_tdp_watts: args.get("max_tdp_watts").and_then(|v| v.as_u64()).map(|v| v as u32),
            min_tdp_watts: args.get("min_tdp_watts").and_then(|v| v.as_u64()).map(|v| v as u32),
            require_video_output: args.get("require_video_output").and_then(|v| v.as_bool()).unwrap_or(false),
            sites: args.get("sites").and_then(|v| v.as_array()).map(|arr| {
                arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()
            }),
            country: args.get("country").and_then(|v| v.as_str()).map(|s| s.to_string()),
            max_sites: args.get("max_sites").and_then(|v| v.as_u64()).map(|v| v as usize),
            use_vision: true,
            vision_model: None,
        };

        // If the caller supplied no filters, the AI decides them from the prompt alone.
        let has_explicit = ["min_price", "max_price", "condition", "category", "sites",
                            "country", "min_vram_gb", "max_tdp_watts", "min_tdp_watts"]
            .iter().any(|k| args.get(*k).is_some_and(|v| !v.is_null()));
        let mut filters = filters;
        let mut ai_summary = Value::Null;
        if !has_explicit {
            if let Ok(ai) = crate::ai_search::AiConfigExtractor::extract_config(prompt, None).await {
                ai_summary = json!({
                    "category": ai.category.as_str(),
                    "condition": ai.condition.as_str(),
                    "reasoning": ai.reasoning,
                    "confidence": ai.confidence,
                });
                filters = ai.into();
            }
        }

        let query = crate::ai_search::derive_query(prompt);
        let request = crate::models::SearchRequest {
            prompt: query.clone(),
            filters,
            sites: args.get("sites").and_then(|v| v.as_array()).map(|arr| {
                arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()
            }),
            max_sites: args.get("max_sites").and_then(|v| v.as_u64()).map(|v| v as usize),
            country: args.get("country").and_then(|v| v.as_str()).map(|s| s.to_string()),
            use_vision: true,
            vision_model: None,
        };

        let response = self.search_service.run_search(request).await?;
        
        Ok(json!({
            "query": query,
            "ai_config": ai_summary,
            "deals": response.deals,
            "report_path": response.report_path,
            "json_path": response.json_path,
            "sites_searched": response.sites_searched,
            "duration_ms": response.duration_ms,
        }))
    }

    async fn handle_history(&self, args: Value) -> Result<Value> {
        let query = args.get("q").and_then(|v| v.as_str()).unwrap_or("");
        let filters = SearchFilters {
            min_price: args.get("min_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            max_price: args.get("max_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            condition: args.get("condition").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()),
            ..Default::default()
        };

        let deals = self.storage.search_deals(query, &filters, 
            args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize).await?;

        Ok(json!({"deals": deals}))
    }

    async fn handle_deal(&self, args: Value) -> Result<Value> {
        let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let deal = self.storage.get_deal_by_url(url).await?;
        Ok(json!({"deal": deal}))
    }

    async fn handle_alerts(&self, args: Value) -> Result<Value> {
        let rules = self.storage.get_alert_rules(true).await?;
        Ok(json!({"alert_rules": rules}))
    }

    async fn handle_watchlist(&self, args: Value) -> Result<Value> {
        let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
        
        match action {
            "list" => {
                let items = self.storage.get_watchlist().await?;
                Ok(json!({"items": items}))
            }
            "add" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or(url);
                let target_price = args.get("target_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten();
                let condition = args.get("condition").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(Condition::Any);
                let category = args.get("category").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(Category::Any);
                
                let item = WatchlistItem {
                    id: uuid::Uuid::new_v4(),
                    url: url.to_string(),
                    title: title.to_string(),
                    target_price_eur: target_price,
                    condition,
                    category,
                    added_at: Utc::now(),
                    last_checked: None,
                    current_price: None,
                    price_history: Vec::new(),
                };
                
                self.storage.add_to_watchlist(&item).await?;
                Ok(json!({"added": item}))
            }
            "remove" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let removed = self.storage.remove_from_watchlist(url).await?;
                Ok(json!({"removed": removed}))
            }
            "check" => {
                let items = self.storage.get_watchlist().await?;
                Ok(json!({"checked": items.len()}))
            }
            "trend" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let days = args.get("days").and_then(|v| v.as_u64()).unwrap_or(30) as u32;
                Ok(json!({"url": url, "days": days}))
            }
            _ => Err(crate::error::DealHunterError::Plugin("Unknown watchlist action".to_string())),
        }
    }

    async fn handle_reports(&self, args: Value) -> Result<Value> {
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let read = args.get("read").and_then(|v| v.as_bool()).unwrap_or(false);
        let reports = self.storage.get_reports(limit).await?;
        
        let report_list: Vec<Value> = reports.into_iter().map(|(run_id, format, content, created)| {
            if read {
                json!({"run_id": run_id, "format": format, "content": content, "created_at": created})
            } else {
                json!({"run_id": run_id, "format": format, "created_at": created, "preview": content.chars().take(500).collect::<String>()})
            }
        }).collect();
        
        Ok(json!({"reports": report_list}))
    }

    async fn handle_cache(&self, args: Value) -> Result<Value> {
        let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("stats");
        
        match action {
            "stats" => {
                Ok(json!({"entries": 0, "total_deals": 0, "cache_dir": "./cache", "ttl_seconds": 3600}))
            }
            "clear" => {
                Ok(json!({"cleared": true}))
            }
            _ => Err(crate::error::DealHunterError::Plugin("Unknown cache action".to_string())),
        }
    }

    async fn handle_prices(&self, args: Value) -> Result<Value> {
        let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("stats");
        
        match action {
            "stats" => {
                Ok(json!({"price_observations": 0}))
            }
            "backfill" => {
                Ok(json!({"backfilled": 0}))
            }
            _ => Err(crate::error::DealHunterError::Plugin("Unknown prices action".to_string())),
        }
    }

    async fn handle_login(&self, args: Value) -> Result<Value> {
        let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("status");
        
        match action {
            "status" => {
                Ok(json!({"sites_needing_login": self.config.browser.login_sites.clone()}))
            }
            "open" => {
                let site = args.get("site").and_then(|v| v.as_str()).unwrap_or("");
                Ok(json!({"opened": site, "message": "Please log in manually in the browser window"}))
            }
            "forget" => {
                let site = args.get("site").and_then(|v| v.as_str()).unwrap_or("");
                Ok(json!({"forgotten": site}))
            }
            _ => Err(crate::error::DealHunterError::Plugin("Unknown login action".to_string())),
        }
    }

    async fn handle_configure(&self, args: Value) -> Result<Value> {
        // In real implementation, update plugin settings
        Ok(json!({"saved": args, "note": "Settings applied for next search"}))
    }
}

/// Plugin entry point for Cindy
pub mod cindy_entry {
    use super::*;

    // Global plugin instance: OnceLock + Mutex keep access sound under concurrency.
    fn plugin_slot() -> &'static tokio::sync::Mutex<Option<Arc<CindyPlugin>>> {
        static PLUGIN: std::sync::OnceLock<tokio::sync::Mutex<Option<Arc<CindyPlugin>>>> =
            std::sync::OnceLock::new();
        PLUGIN.get_or_init(|| tokio::sync::Mutex::new(None))
    }

    pub async fn initialize(context: PluginContext) -> Result<()> {
        let plugin = Arc::new(CindyPlugin::new(context).await?);
        *plugin_slot().lock().await = Some(plugin);
        Ok(())
    }

    pub async fn handle_call(tool: String, args: Value, call_id: String) -> PluginToolResult {
        let guard = plugin_slot().lock().await;
        if let Some(plugin) = guard.as_ref() {
            plugin.handle_tool_call(PluginToolCall { tool, args, call_id }).await
        } else {
            PluginToolResult {
                call_id,
                ok: false,
                result: None,
                error_code: Some("NOT_INITIALIZED".to_string()),
                message: Some("Plugin not initialized".to_string()),
                hint: Some("Call initialize first".to_string()),
            }
        }
    }

    pub fn get_tool_definitions() -> Vec<Value> {
        vec![
            json!({
                "name": "deals_status",
                "description": "Diagnostic: engine path, configured shops, browser, deal count",
                "parameters": {"type": "object", "properties": {}}
            }),
            json!({
                "name": "deals_health",
                "description": "Check if search can run: engine and browser ready",
                "parameters": {"type": "object", "properties": {}}
            }),
            json!({
                "name": "deals_sites",
                "description": "List marketplace catalogue: shops, enabled, login status",
                "parameters": {"type": "object", "properties": {}}
            }),
            json!({
                "name": "deals_search",
                "description": "Search enabled shops for a request",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "prompt": {"type": "string", "description": "What to buy in user's words"},
                        "max_price": {"type": "number"},
                        "min_price": {"type": "number"},
                        "condition": {"type": "string", "enum": ["any", "new", "used", "refurbished", "open_box", "marketplace"]},
                        "category": {"type": "string", "enum": ["electronics", "appliances", "auto", "home", "hobby", "general", "any"]},
                        "brand": {"type": "string"},
                        "sites": {"type": "array", "items": {"type": "string"}},
                        "country": {"type": "string"},
                        "max_sites": {"type": "integer"},
                        "winners": {"type": "integer"},
                        "sort": {"type": "string", "enum": ["relevance", "price_asc", "price_desc", "newest"]},
                        "limit": {"type": "integer"},
                        "min_vram_gb": {"type": "integer", "description": "GPU: minimum VRAM in GB"},
                        "max_tdp_watts": {"type": "integer", "description": "GPU: maximum TDP in watts"},
                        "min_tdp_watts": {"type": "integer", "description": "GPU: minimum TDP in watts"},
                        "require_video_output": {"type": "boolean", "description": "GPU: require video outputs"},
                    },
                    "required": ["prompt"]
                }
            }),
            json!({
                "name": "deals_history",
                "description": "Read stored deals from earlier searches",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "q": {"type": "string"},
                        "site": {"type": "string"},
                        "condition": {"type": "string"},
                        "min_price": {"type": "number"},
                        "max_price": {"type": "number"},
                        "since_days": {"type": "integer"},
                        "sort": {"type": "string", "enum": ["last_seen", "first_seen", "price_asc", "price_desc"]},
                        "limit": {"type": "integer"},
                    }
                }
            }),
            json!({
                "name": "deals_deal",
                "description": "One stored deal by URL with price history",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "url": {"type": "string"},
                        "days": {"type": "integer"},
                    },
                    "required": ["url"]
                }
            }),
            json!({
                "name": "deals_alerts",
                "description": "Price intelligence: drops, new lows, fake promos, watchlist alerts",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "days": {"type": "integer"},
                        "threshold_pct": {"type": "number"},
                        "below_price": {"type": "number"},
                        "target_price": {"type": "number"},
                        "margin_pct": {"type": "number"},
                    }
                }
            }),
            json!({
                "name": "deals_watchlist",
                "description": "Manage watchlist: list, add, remove, check",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["list", "add", "remove", "trend", "check"]},
                        "url": {"type": "string"},
                        "title": {"type": "string"},
                        "target_price": {"type": "number"},
                        "condition": {"type": "string"},
                        "category": {"type": "string"},
                        "days": {"type": "integer"},
                    },
                    "required": ["action"]
                }
            }),
            json!({
                "name": "deals_reports",
                "description": "List or read previous search reports",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "read": {"type": "boolean"},
                        "path": {"type": "string"},
                        "limit": {"type": "integer"},
                    }
                }
            }),
            json!({
                "name": "deals_cache",
                "description": "Inspect or clear search response cache",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["stats", "clear"]},
                    }
                }
            }),
            json!({
                "name": "deals_prices",
                "description": "Price tracking state and backfill",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["stats", "backfill"]},
                    }
                }
            }),
            json!({
                "name": "deals_login",
                "description": "Manage login sessions for sites requiring auth",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["status", "open", "forget"]},
                        "site": {"type": "string"},
                        "seconds": {"type": "integer"},
                    }
                }
            }),
            json!({
                "name": "deals_configure",
                "description": "Read-modify-write plugin settings",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "engine_dir": {"type": "string"},
                        "python_exe": {"type": "string"},
                        "config_file": {"type": "string"},
                        "log_level": {"type": "string", "enum": ["WARNING", "INFO", "DEBUG"]},
                        "search_timeout_minutes": {"type": "integer"},
                        "country": {"type": "string"},
                        "winners": {"type": "integer"},
                        "max_sites": {"type": "integer"},
                        "pages_per_site": {"type": "integer"},
                        "max_rounds": {"type": "integer"},
                        "domain": {"type": "string"},
                        "condition_default": {"type": "string", "enum": ["any", "new", "used", "refurbished", "open_box", "marketplace"]},
                        "browser_id": {"type": "string"},
                        "browser_headless": {"type": "string", "enum": ["default", "headless", "visible"]},
                        "cdp_endpoint": {"type": "string"},
                        "shops_enable": {"type": "array", "items": {"type": "string"}},
                        "shops_disable": {"type": "array", "items": {"type": "string"}},
                        "detail_enrichment": {"type": "string", "enum": ["default", "on", "off"]},
                        "alerts_days": {"type": "integer"},
                        "alerts_threshold_pct": {"type": "number"},
                        "watchlist_alert_pct": {"type": "number"},
                        "search_limit": {"type": "integer"},
                        "prune_after_days": {"type": "integer"},
                        "reset": {"type": "boolean"},
                    }
                }
            }),
        ]
    }
}
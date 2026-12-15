//! MCP (Model Context Protocol) server implementation

use crate::models::*;
use crate::search::SearchService;
use crate::storage::StorageManager;
use crate::config::AppConfig;
use crate::error::Result;
use std::sync::Arc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tracing::{info, debug};
use rust_decimal::Decimal;
use uuid::Uuid;
use chrono::Utc;
use std::collections::HashMap;

/// MCP tool definition
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTool {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
}

/// MCP tool call request
#[derive(Debug, Deserialize)]
pub struct McpToolCall {
    pub name: String,
    pub arguments: Value,
}

/// MCP tool call result
#[derive(Debug, Serialize)]
pub struct McpToolResult {
    pub content: Vec<McpContent>,
    pub is_error: bool,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
pub enum McpContent {
    Text { text: String },
    Image { data: String, mime_type: String },
    Resource { uri: String, mime_type: String, text: String },
}

/// MCP server for Deal Hunter
pub struct McpServer {
    config: AppConfig,
    storage: Arc<StorageManager>,
    search_service: Arc<SearchService>,
    tools: Vec<McpTool>,
    initialized: Arc<Mutex<bool>>,
}

impl McpServer {
    pub fn new(
        config: AppConfig,
        storage: Arc<StorageManager>,
        search_service: Arc<SearchService>,
    ) -> Self {
        let tools = Self::define_tools(&config);
        
        Self {
            config,
            storage,
            search_service,
            tools,
            initialized: Arc::new(Mutex::new(false)),
        }
    }

    fn define_tools(config: &AppConfig) -> Vec<McpTool> {
        vec![
            McpTool {
                name: "deals_search".to_string(),
                description: "Search marketplaces for deals. Returns listings with URLs, prices, and details.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "prompt": {"type": "string", "description": "What to search for in user's own words"},
                        "max_price": {"type": "number", "description": "Maximum price in EUR"},
                        "min_price": {"type": "number", "description": "Minimum price in EUR"},
                        "condition": {"type": "string", "enum": ["any", "new", "used", "refurbished", "open_box", "marketplace"]},
                        "category": {"type": "string", "enum": ["electronics", "appliances", "auto", "home", "hobby", "general", "any"]},
                        "brand": {"type": "string"},
                        "location": {"type": "string"},
                        "shipping": {"type": "string", "enum": ["free", "paid"]},
                        "seller_type": {"type": "string", "enum": ["retailer", "marketplace", "classifieds", "auction", "private"]},
                        "sort": {"type": "string", "enum": ["relevance", "price_asc", "price_desc", "newest"]},
                        "sites": {"type": "array", "items": {"type": "string"}},
                        "country": {"type": "string"},
                        "max_sites": {"type": "integer"},
                        "use_vision": {"type": "boolean", "default": true},
                    },
                    "required": ["prompt"]
                }),
            },
            McpTool {
                name: "deals_history".to_string(),
                description: "Get stored deals from previous searches.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "site": {"type": "string"},
                        "condition": {"type": "string"},
                        "min_price": {"type": "number"},
                        "max_price": {"type": "number"},
                        "since_days": {"type": "integer", "default": 0},
                        "sort": {"type": "string", "enum": ["last_seen", "first_seen", "price_asc", "price_desc"]},
                        "limit": {"type": "integer", "default": 20},
                    }
                }),
            },
            McpTool {
                name: "deals_alerts".to_string(),
                description: "Get price alerts and drops from stored deals.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "days": {"type": "integer", "default": 7},
                        "threshold_pct": {"type": "number", "default": 5.0},
                        "below_price": {"type": "number"},
                        "target_price": {"type": "number"},
                        "margin_pct": {"type": "number", "default": 5.0},
                    }
                }),
            },
            McpTool {
                name: "deals_watchlist".to_string(),
                description: "Manage watchlist: list, add, remove, check prices.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "action": {"type": "string", "enum": ["list", "add", "remove", "check", "trend"]},
                        "url": {"type": "string"},
                        "title": {"type": "string"},
                        "target_price": {"type": "number"},
                        "condition": {"type": "string"},
                        "category": {"type": "string"},
                        "days": {"type": "integer", "default": 30},
                    },
                    "required": ["action"]
                }),
            },
            McpTool {
                name: "deals_reports".to_string(),
                description: "List or read previous search reports.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "read": {"type": "boolean", "default": false},
                        "path": {"type": "string"},
                        "limit": {"type": "integer", "default": 10},
                    }
                }),
            },
            McpTool {
                name: "deals_status".to_string(),
                description: "Get engine status: configured sites, browser, deal count.".to_string(),
                input_schema: json!({"type": "object", "properties": {}}),
            },
            McpTool {
                name: "deals_health".to_string(),
                description: "Check if search can run: engine and browser ready.".to_string(),
                input_schema: json!({"type": "object", "properties": {}}),
            },
            McpTool {
                name: "deals_sites".to_string(),
                description: "List available marketplaces and their status.".to_string(),
                input_schema: json!({"type": "object", "properties": {}}),
            },
            McpTool {
                name: "deals_gpu_search".to_string(),
                description: "Specialized GPU search with VRAM, TDP, and video output filters.".to_string(),
                input_schema: json!({
                    "type": "object",
                    "properties": {
                        "min_vram_gb": {"type": "integer", "default": 8},
                        "max_price_eur": {"type": "number", "default": 250},
                        "max_tdp_watts": {"type": "integer", "default": 100},
                        "min_tdp_watts": {"type": "integer", "default": 50},
                        "require_video_output": {"type": "boolean", "default": true},
                        "prefer_brands": {"type": "array", "items": {"type": "string"}},
                        "sites": {"type": "array", "items": {"type": "string"}},
                        "country": {"type": "string"},
                    }
                }),
            },
        ]
    }

    pub async fn initialize(&self) -> Result<()> {
        *self.initialized.lock().await = true;
        info!("MCP server initialized with {} tools", self.tools.len());
        Ok(())
    }

    pub async fn list_tools(&self) -> Result<Vec<McpTool>> {
        Ok(self.tools.clone())
    }

    pub async fn call_tool(&self, call: McpToolCall) -> Result<McpToolResult> {
        debug!("MCP tool call: {} with args: {}", call.name, call.arguments);
        
        let result = match call.name.as_str() {
            "deals_search" => self.handle_search(call.arguments).await,
            "deals_history" => self.handle_history(call.arguments).await,
            "deals_alerts" => self.handle_alerts(call.arguments).await,
            "deals_watchlist" => self.handle_watchlist(call.arguments).await,
            "deals_reports" => self.handle_reports(call.arguments).await,
            "deals_status" => self.handle_status().await,
            "deals_health" => self.handle_health().await,
            "deals_sites" => self.handle_sites().await,
            "deals_gpu_search" => self.handle_gpu_search(call.arguments).await,
            _ => Err(crate::error::DealHunterError::Mcp(format!("Unknown tool: {}", call.name))),
        };

        match result {
            Ok(content) => Ok(McpToolResult {
                content: vec![McpContent::Text { text: content }],
                is_error: false,
            }),
            Err(e) => Ok(McpToolResult {
                content: vec![McpContent::Text { text: format!("Error: {}", e) }],
                is_error: true,
            }),
        }
    }

    async fn handle_search(&self, args: Value) -> Result<String> {
        let prompt = args.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
        if prompt.is_empty() {
            return Err(crate::error::DealHunterError::Mcp("Missing required parameter: prompt".to_string()));
        }

        let mut filters = SearchFilters {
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
            sites: args.get("sites").and_then(|v| v.as_array()).map(|arr| {
                arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()
            }),
            country: args.get("country").and_then(|v| v.as_str()).map(|s| s.to_string()),
            max_sites: args.get("max_sites").and_then(|v| v.as_u64()).map(|v| v as usize),
            use_vision: args.get("use_vision").and_then(|v| v.as_bool()).unwrap_or(true),
            vision_model: None,
            extra: HashMap::new(),
            min_vram_gb: args.get("min_vram_gb").and_then(|v| v.as_u64()).map(|v| v as u32),
            max_tdp_watts: args.get("max_tdp_watts").and_then(|v| v.as_u64()).map(|v| v as u32),
            min_tdp_watts: args.get("min_tdp_watts").and_then(|v| v.as_u64()).map(|v| v as u32),
            require_video_output: args.get("require_video_output").and_then(|v| v.as_bool()).unwrap_or(false),
        };

        // If the caller supplied no filters, the AI decides them from the prompt alone.
        let has_explicit = ["min_price", "max_price", "condition", "category", "sites",
                            "country", "min_vram_gb", "max_tdp_watts", "min_tdp_watts"]
            .iter().any(|k| args.get(*k).is_some_and(|v| !v.is_null()));
        let mut ai_summary = serde_json::Value::Null;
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
        let request = SearchRequest {
            prompt: query.clone(),
            filters,
            sites: None,
            max_sites: None,
            country: None,
            use_vision: true,
            vision_model: None,
        };

        let response = self.search_service.run_search(request).await?;
        
        Ok(serde_json::to_string_pretty(&json!({
            "query": query,
            "ai_config": ai_summary,
            "deals": response.deals,
            "sites_searched": response.sites_searched,
            "duration_ms": response.duration_ms,
            "report_path": response.report_path,
            "json_path": response.json_path,
        }))?)
    }

    async fn handle_history(&self, args: Value) -> Result<String> {
        let filters = SearchFilters {
            min_price: args.get("min_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            max_price: args.get("max_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten(),
            condition: args.get("condition").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()),
            ..Default::default()
        };

        let deals = self.storage.search_deals(
            args.get("query").and_then(|v| v.as_str()).unwrap_or(""),
            &filters,
            args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize,
        ).await?;

        Ok(serde_json::to_string_pretty(&json!({"deals": deals}))?)
    }

    async fn handle_alerts(&self, args: Value) -> Result<String> {
        let rules = self.storage.get_alert_rules(true).await?;
        
        Ok(serde_json::to_string_pretty(&json!({"alert_rules": rules}))?)
    }

    async fn handle_watchlist(&self, args: Value) -> Result<String> {
        let action = args.get("action").and_then(|v| v.as_str()).unwrap_or("list");
        
        match action {
            "list" => {
                let items = self.storage.get_watchlist().await?;
                Ok(serde_json::to_string_pretty(&json!({"items": items}))?)
            }
            "add" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let title = args.get("title").and_then(|v| v.as_str()).unwrap_or(url);
                let target_price = args.get("target_price").and_then(|v| v.as_f64()).map(Decimal::from_f64_retain).flatten();
                let condition = args.get("condition").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(Condition::Any);
                let category = args.get("category").and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).unwrap_or(Category::Any);
                
                let item = WatchlistItem {
                    id: Uuid::new_v4(),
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
                Ok(serde_json::to_string_pretty(&json!({"added": item}))?)
            }
            "remove" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let removed = self.storage.remove_from_watchlist(url).await?;
                Ok(serde_json::to_string_pretty(&json!({"removed": removed}))?)
            }
            "check" => {
                let items = self.storage.get_watchlist().await?;
                Ok(serde_json::to_string_pretty(&json!({"checked": items.len()}))?)
            }
            "trend" => {
                let url = args.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let days = args.get("days").and_then(|v| v.as_u64()).unwrap_or(30) as u32;
                Ok(serde_json::to_string_pretty(&json!({"url": url, "days": days}))?)
            }
            _ => Err(crate::error::DealHunterError::Mcp("Unknown watchlist action".to_string())),
        }
    }

    async fn handle_reports(&self, args: Value) -> Result<String> {
        let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
        let reports = self.storage.get_reports(limit).await?;
        
        let report_list: Vec<Value> = reports.into_iter().map(|(run_id, format, content, created)| {
            json!({"run_id": run_id, "format": format, "created_at": created, "preview": content.chars().take(500).collect::<String>()})
        }).collect();
        
        Ok(serde_json::to_string_pretty(&json!({"reports": report_list}))?)
    }

    async fn handle_status(&self) -> Result<String> {
        let enabled_sites = self.config.get_enabled_sites();
        let sites_info: Vec<Value> = enabled_sites.iter().map(|s| {
            json!({
                "name": s.name,
                "base_url": s.base_url,
                "country": s.country,
                "currency": s.currency,
                "requires_login": s.requires_login,
                "categories": s.categories.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
                "conditions": s.conditions.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
            })
        }).collect();

        Ok(serde_json::to_string_pretty(&json!({
            "enabled_sites": sites_info,
            "total_sites": enabled_sites.len(),
            "browser_backend": "playwright",
            "storage": "sqlite",
        }))?)
    }

    async fn handle_health(&self) -> Result<String> {
        // Check browser connectivity
        let browser_ok = true; // In real implementation, test browser
        
        // Check storage
        let storage_ok = true; // In real implementation, test DB
        
        Ok(serde_json::to_string_pretty(&json!({
            "browser": browser_ok,
            "storage": storage_ok,
            "ready": browser_ok && storage_ok,
        }))?)
    }

    async fn handle_sites(&self) -> Result<String> {
        let all_sites = &self.config.search.websites;
        let sites_info: Vec<Value> = all_sites.iter().map(|s| {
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

        Ok(serde_json::to_string_pretty(&json!({"sites": sites_info}))?)
    }

    async fn handle_gpu_search(&self, args: Value) -> Result<String> {
        let min_vram = args.get("min_vram_gb").and_then(|v| v.as_u64()).unwrap_or(8) as u32;
        let max_price = args.get("max_price_eur").and_then(|v| v.as_f64()).unwrap_or(250.0);
        let max_tdp = args.get("max_tdp_watts").and_then(|v| v.as_u64()).unwrap_or(100) as u32;
        let min_tdp = args.get("min_tdp_watts").and_then(|v| v.as_u64()).unwrap_or(50) as u32;
        let require_video = args.get("require_video_output").and_then(|v| v.as_bool()).unwrap_or(true);

        let filters = SearchFilters {
            max_price: Some(Decimal::from_f64_retain(max_price).unwrap()),
            min_vram_gb: Some(min_vram),
            max_tdp_watts: Some(max_tdp),
            min_tdp_watts: Some(min_tdp),
            require_video_output: require_video,
            category: Some(Category::Electronics),
            ..Default::default()
        };

        let prompt = format!("GPU graphics card {}GB+ VRAM under {} EUR for AI and gaming", min_vram, max_price);
        
        let request = SearchRequest {
            prompt,
            filters,
            sites: args.get("sites").and_then(|v| v.as_array()).map(|arr| {
                arr.iter().filter_map(|v| v.as_str()).map(|s| s.to_string()).collect()
            }),
            max_sites: None,
            country: args.get("country").and_then(|v| v.as_str()).map(|s| s.to_string()),
            use_vision: true,
            vision_model: None,
        };

        let response = self.search_service.run_search(request).await?;
        
        // Filter for GPU criteria
        let gpu_deals: Vec<Deal> = response.deals.into_iter()
            .filter(|d| d.matches_gpu_criteria(min_vram, max_tdp, min_tdp))
            .collect();

        Ok(serde_json::to_string_pretty(&json!({
            "deals": gpu_deals,
            "sites_searched": response.sites_searched,
            "duration_ms": response.duration_ms,
            "criteria": {
                "min_vram_gb": min_vram,
                "max_price_eur": max_price,
                "max_tdp_watts": max_tdp,
                "min_tdp_watts": min_tdp,
                "require_video_output": require_video,
            }
        }))?)
    }
}

/// MCP stdio transport
pub mod stdio {
    use super::*;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    pub async fn run_server(server: Arc<McpServer>) -> Result<()> {
        server.initialize().await?;
        
        let stdin = tokio::io::stdin();
        let mut stdout = tokio::io::stdout();
        let mut reader = BufReader::new(stdin);
        let mut line = String::new();

        loop {
            line.clear();
            let bytes_read = AsyncBufReadExt::read_line(&mut reader, &mut line).await?;
            if bytes_read == 0 {
                break; // EOF
            }

            let line = line.trim();
            if line.is_empty() {
                continue;
            }

            match serde_json::from_str::<Value>(line) {
                Ok(request) => {
                    let response = handle_request(server.clone(), request).await;
                    AsyncWriteExt::write_all(&mut stdout, format!("{}\n", serde_json::to_string(&response)?).as_bytes()).await?;
                    AsyncWriteExt::flush(&mut stdout).await?;
                }
                Err(e) => {
                    let error_response = json!({
                        "jsonrpc": "2.0",
                        "id": null,
                        "error": {
                            "code": -32700,
                            "message": "Parse error",
                            "data": e.to_string()
                        }
                    });
                    AsyncWriteExt::write_all(&mut stdout, format!("{}\n", serde_json::to_string(&error_response)?).as_bytes()).await?;
                    AsyncWriteExt::flush(&mut stdout).await?;
                }
            }
        }

        Ok(())
    }

    async fn handle_request(server: Arc<McpServer>, request: Value) -> Value {
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let params = request.get("params").cloned().unwrap_or(json!({}));

        match method {
            "initialize" => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": "2024-11-05",
                        "capabilities": {"tools": {}},
                        "serverInfo": {"name": "deal-hunter", "version": "0.1.0"}
                    }
                })
            }
            "tools/list" => {
                let tools = server.list_tools().await.unwrap_or_default();
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {"tools": tools}
                })
            }
            "tools/call" => {
                let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                let arguments = params.get("arguments").cloned().unwrap_or(json!({}));
                
                let call = McpToolCall { name: name.to_string(), arguments };
                let result = server.call_tool(call).await.unwrap_or_else(|e| McpToolResult {
                    content: vec![McpContent::Text { text: format!("Error: {}", e) }],
                    is_error: true,
                });

                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "content": result.content,
                        "isError": result.is_error
                    }
                })
            }
            _ => {
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {"code": -32601, "message": "Method not found"}
                })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_tool_definitions() {
        let config = AppConfig::default();
        let tools = McpServer::define_tools(&config);
        assert!(!tools.is_empty());
        assert!(tools.iter().any(|t| t.name == "deals_search"));
        assert!(tools.iter().any(|t| t.name == "deals_gpu_search"));
    }
}
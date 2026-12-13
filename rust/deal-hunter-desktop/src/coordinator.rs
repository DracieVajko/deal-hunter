//! Coordinator for managing desktop tools with automatic fallback

use super::*;
use deal_hunter_core::error::Result;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::collections::HashMap;
use std::time::Instant;

pub struct DesktopCoordinator {
    factory: Arc<RwLock<DesktopToolFactory>>,
    current_tool: Arc<RwLock<Option<DesktopToolType>>>,
    fallback_enabled: bool,
    stats: Arc<RwLock<ToolStats>>,
}

#[derive(Debug, Default, Clone)]
struct ToolStats {
    attempts: HashMap<DesktopToolType, u64>,
    successes: HashMap<DesktopToolType, u64>,
    failures: HashMap<DesktopToolType, u64>,
    total_latency_ms: HashMap<DesktopToolType, u64>,
}

impl DesktopCoordinator {
    pub fn new(factory: DesktopToolFactory) -> Self {
        Self {
            factory: Arc::new(RwLock::new(factory)),
            current_tool: Arc::new(RwLock::new(None)),
            fallback_enabled: true,
            stats: Arc::new(RwLock::new(ToolStats::default())),
        }
    }

    pub fn with_fallback(mut self, enabled: bool) -> Self {
        self.fallback_enabled = enabled;
        self
    }

    /// Execute an operation with automatic fallback between tools
    pub async fn execute_with_fallback<F, R>(&self, operation: F) -> Result<R>
    where
        F: Fn(Arc<dyn DesktopTool>) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<R>> + Send>> + Send + Sync,
        R: Send + 'static,
    {
        let factory = self.factory.read().await;
        let preferred_order = factory.preferred_order.clone();
        let tools: Vec<(DesktopToolType, Arc<dyn DesktopTool>)> = preferred_order
            .iter()
            .filter_map(|t| factory.tools.get(t).map(|tool| (t.clone(), tool.clone())))
            .collect();
        drop(factory);

        let mut last_error = None;

        for (tool_type, tool) in tools {
            // Record attempt
            self.record_attempt(&tool_type).await;

            let start = Instant::now();
            match operation(tool.clone()).await {
                Ok(result) => {
                    let latency = start.elapsed().as_millis() as u64;
                    self.record_success(&tool_type, latency).await;
                    *self.current_tool.write().await = Some(tool_type.clone());
                    return Ok(result);
                }
                Err(e) => {
                    let latency = start.elapsed().as_millis() as u64;
                    self.record_failure(&tool_type, latency).await;
                    tracing::warn!("Tool {:?} failed: {}, trying fallback", tool_type, e);
                    last_error = Some(e);
                    
                    if !self.fallback_enabled {
                        break;
                    }
                }
            }
        }

        Err(last_error.unwrap_or_else(|| 
            deal_hunter_core::error::DealHunterError::Browser("All desktop tools failed".to_string())
        ))
    }

    /// Get a session from the best available tool
    pub async fn get_session(&self, session_id: &str, required_caps: &[DesktopCapability]) -> Result<Box<dyn DesktopSession>> {
        let tool = {
            let factory = self.factory.read().await;
            factory.get_best_tool(required_caps).await?
        };
        
        tool.create_session(session_id).await
    }

    /// Execute a search operation across multiple sites using the best available tool
    pub async fn search_sites<F, R>(&self, sites: &[crate::SiteConfig], operation: F) -> Result<Vec<R>>
    where
        F: Fn(&dyn DesktopSession, &crate::SiteConfig) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<Vec<R>>> + Send>> + Send + Sync,
        R: Send + 'static,
    {
        let mut all_results = Vec::new();
        
        for site in sites {
            let required_caps = vec![
                DesktopCapability::BrowserAutomation,
                DesktopCapability::Screenshots,
            ];

            let session = self.get_session(&format!("search-{}", site.name), &required_caps).await?;
            
            match operation(session.as_ref(), site).await {
                Ok(results) => all_results.extend(results),
                Err(e) => {
                    tracing::warn!("Search failed for site {}: {}", site.name, e);
                    // Continue with other sites
                }
            }
            
            session.close().await.ok();
        }

        Ok(all_results)
    }

    /// Health check all tools
    pub async fn health_check_all(&self) -> HashMap<DesktopToolType, ToolHealth> {
        let factory = self.factory.read().await;
        let mut results = HashMap::new();
        
        for (tool_type, tool) in &factory.tools {
            let start = Instant::now();
            let healthy = tool.health_check().await.unwrap_or(false);
            let latency = start.elapsed().as_millis() as u64;
            
            let stats = self.stats.read().await;
            let attempts = stats.attempts.get(tool_type).copied().unwrap_or(0);
            let successes = stats.successes.get(tool_type).copied().unwrap_or(0);
            let failures = stats.failures.get(tool_type).copied().unwrap_or(0);
            
            results.insert(tool_type.clone(), ToolHealth {
                healthy,
                latency_ms: latency,
                attempts,
                successes,
                failures,
                success_rate: if attempts > 0 { successes as f64 / attempts as f64 } else { 0.0 },
            });
        }
        
        results
    }

    /// Get current tool statistics
    pub async fn get_stats(&self) -> HashMap<DesktopToolType, ToolStatsEntry> {
        let stats = self.stats.read().await;
        let mut result = HashMap::new();
        
        for tool_type in stats.attempts.keys() {
            let attempts = stats.attempts.get(tool_type).copied().unwrap_or(0);
            let successes = stats.successes.get(tool_type).copied().unwrap_or(0);
            let failures = stats.failures.get(tool_type).copied().unwrap_or(0);
            let total_latency = stats.total_latency_ms.get(tool_type).copied().unwrap_or(0);
            
            result.insert(tool_type.clone(), ToolStatsEntry {
                attempts,
                successes,
                failures,
                success_rate: if attempts > 0 { successes as f64 / attempts as f64 } else { 0.0 },
                avg_latency_ms: if successes > 0 { total_latency / successes } else { 0 },
            });
        }
        
        result
    }

    /// Register a new tool at runtime
    pub async fn register_tool(&self, tool: Arc<dyn DesktopTool>) {
        let mut factory = self.factory.write().await;
        factory.register(tool);
    }

    /// Set preferred tool order
    pub async fn set_preferred_order(&self, order: Vec<DesktopToolType>) {
        let mut factory = self.factory.write().await;
        factory.set_preferred_order(order);
    }

    /// Get currently active tool
    pub async fn get_current_tool(&self) -> Option<DesktopToolType> {
        self.current_tool.read().await.clone()
    }

    async fn record_attempt(&self, tool_type: &DesktopToolType) {
        let mut stats = self.stats.write().await;
        *stats.attempts.entry(tool_type.clone()).or_insert(0) += 1;
    }

    async fn record_success(&self, tool_type: &DesktopToolType, latency_ms: u64) {
        let mut stats = self.stats.write().await;
        *stats.successes.entry(tool_type.clone()).or_insert(0) += 1;
        *stats.total_latency_ms.entry(tool_type.clone()).or_insert(0) += latency_ms;
    }

    async fn record_failure(&self, tool_type: &DesktopToolType, latency_ms: u64) {
        let mut stats = self.stats.write().await;
        *stats.failures.entry(tool_type.clone()).or_insert(0) += 1;
        *stats.total_latency_ms.entry(tool_type.clone()).or_insert(0) += latency_ms;
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolHealth {
    pub healthy: bool,
    pub latency_ms: u64,
    pub attempts: u64,
    pub successes: u64,
    pub failures: u64,
    pub success_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatsEntry {
    pub attempts: u64,
    pub successes: u64,
    pub failures: u64,
    pub success_rate: f64,
    pub avg_latency_ms: u64,
}

/// High-level search coordinator that uses the desktop coordinator
pub struct SearchCoordinator {
    desktop: DesktopCoordinator,
    search_service: Arc<deal_hunter_core::SearchService>,
}

impl SearchCoordinator {
    pub fn new(
        desktop: DesktopCoordinator,
        search_service: Arc<deal_hunter_core::SearchService>,
    ) -> Self {
        Self { desktop, search_service }
    }

    pub async fn search_with_fallback(&self, request: deal_hunter_core::models::SearchRequest) -> Result<deal_hunter_core::models::SearchResponse> {
        // The search service already handles browser sessions internally
        // This coordinator would be used for custom browser operations
        self.search_service.run_search(request).await
    }

    pub async fn get_desktop_health(&self) -> HashMap<DesktopToolType, ToolHealth> {
        self.desktop.health_check_all().await
    }

    pub async fn get_tool_stats(&self) -> HashMap<DesktopToolType, ToolStatsEntry> {
        self.desktop.get_stats().await
    }
}
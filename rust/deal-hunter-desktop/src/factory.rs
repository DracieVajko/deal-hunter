//! Factory for creating desktop tools

use super::*;
use deal_hunter_core::error::Result;
use std::collections::HashMap;
use std::sync::Arc;

pub struct DesktopToolFactory {
    pub tools: HashMap<DesktopToolType, Arc<dyn DesktopTool>>,
    pub preferred_order: Vec<DesktopToolType>,
}

impl DesktopToolFactory {
    pub fn new() -> Self {
        Self {
            tools: HashMap::new(),
            preferred_order: vec![
                DesktopToolType::Playwright,
                DesktopToolType::CDP,
                DesktopToolType::Selenium,
                DesktopToolType::Puppeteer,
                DesktopToolType::Vision,
            ],
        }
    }

    pub fn register(&mut self, tool: Arc<dyn DesktopTool>) {
        self.tools.insert(tool.tool_type(), tool);
    }

    pub fn register_boxed(&mut self, tool: Box<dyn DesktopTool>) {
        self.register(Arc::from(tool));
    }

    pub async fn get_best_tool(&self, required_capabilities: &[DesktopCapability]) -> Result<Arc<dyn DesktopTool>> {
        for tool_type in &self.preferred_order {
            if let Some(tool) = self.tools.get(tool_type) {
                let caps = tool.capabilities();
                if required_capabilities.iter().all(|c| caps.contains(c)) {
                    // Check health
                    if tool.health_check().await.unwrap_or(false) {
                        return Ok(tool.clone());
                    }
                }
            }
        }
        Err(deal_hunter_core::error::DealHunterError::Browser(
            "No suitable desktop tool found".to_string()
        ))
    }

    pub async fn initialize_all(&mut self) -> Result<()> {
        for tool in self.tools.values() {
            // We can't mutate through Arc, so we need a different approach
            // In real implementation, use Arc<Mutex<dyn DesktopTool>>
        }
        Ok(())
    }

    pub fn list_tools(&self) -> Vec<(String, DesktopToolType, Vec<DesktopCapability>, i32)> {
        self.tools.values()
            .map(|t| (t.name().to_string(), t.tool_type(), t.capabilities(), t.priority()))
            .collect()
    }

    pub fn get_tool(&self, tool_type: DesktopToolType) -> Option<Arc<dyn DesktopTool>> {
        self.tools.get(&tool_type).cloned()
    }

    pub fn set_preferred_order(&mut self, order: Vec<DesktopToolType>) {
        self.preferred_order = order;
    }
}

impl Default for DesktopToolFactory {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for creating a configured factory
pub struct DesktopToolFactoryBuilder {
    factory: DesktopToolFactory,
}

impl DesktopToolFactoryBuilder {
    pub fn new() -> Self {
        Self { factory: DesktopToolFactory::new() }
    }

    pub fn with_playwright(mut self, config: crate::playwright::PlaywrightConfig) -> Self {
        let tool = Arc::new(crate::playwright::PlaywrightTool::new(config));
        self.factory.register(tool);
        self
    }

    pub fn with_cdp(mut self, endpoint: String) -> Self {
        let tool = Arc::new(crate::cdp::CDPTool::new(endpoint));
        self.factory.register(tool);
        self
    }

    pub fn with_selenium(mut self, hub_url: String) -> Self {
        let tool = Arc::new(crate::selenium::SeleniumTool::new(hub_url));
        self.factory.register(tool);
        self
    }

    pub fn with_puppeteer(mut self, endpoint: String) -> Self {
        let tool = Arc::new(crate::puppeteer::PuppeteerTool::new(endpoint));
        self.factory.register(tool);
        self
    }

    pub fn with_vision(mut self, analyzer: Option<Arc<dyn deal_hunter_core::vision::VisionAnalyzer>>) -> Self {
        let mut tool = crate::vision::VisionTool::new();
        if let Some(analyzer) = analyzer {
            tool = crate::vision::VisionTool::with_analyzer(analyzer);
        }
        self.factory.register(Arc::new(tool));
        self
    }

    pub fn with_preferred_order(mut self, order: Vec<DesktopToolType>) -> Self {
        self.factory.set_preferred_order(order);
        self
    }

    pub fn build(self) -> DesktopToolFactory {
        self.factory
    }
}

impl Default for DesktopToolFactoryBuilder {
    fn default() -> Self {
        Self::new()
    }
}
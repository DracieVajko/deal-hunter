//! Vision-only desktop tool for servers without display

use super::*;
use deal_hunter_core::vision::{VisionAnalyzer, VisionFactory, GpuSpecs};
use deal_hunter_core::config::VisionConfig;
use std::sync::Arc;
use crate::{DesktopTool, DesktopSession, DesktopElement, DesktopCapability, DesktopCookie, DesktopToolType};
use deal_hunter_core::error::Result;
use async_trait::async_trait;

/// Vision-only desktop tool for servers without display
pub struct VisionTool {
    analyzer: Option<Arc<dyn VisionAnalyzer>>,
    initialized: bool,
}

impl VisionTool {
    pub fn new() -> Self {
        Self { analyzer: None, initialized: false }
    }

    pub fn with_analyzer(analyzer: Arc<dyn VisionAnalyzer>) -> Self {
        Self { analyzer: Some(analyzer), initialized: true }
    }
}

#[async_trait]
impl DesktopTool for VisionTool {
    fn name(&self) -> &str { "vision" }
    fn tool_type(&self) -> DesktopToolType { DesktopToolType::Vision }
    
    fn capabilities(&self) -> Vec<DesktopCapability> {
        vec![DesktopCapability::VisionAnalysis, DesktopCapability::HeadlessMode]
    }

    async fn initialize(&mut self) -> Result<()> {
        if self.analyzer.is_none() {
            // Try to create from environment
            if let Some(analyzer) = VisionFactory::create(&VisionConfig::default()) {
                self.analyzer = Some(analyzer);
            }
        }
        self.initialized = true;
        Ok(())
    }

    async fn create_session(&self, _session_id: &str) -> Result<Box<dyn DesktopSession>> {
        Ok(Box::new(VisionSession { analyzer: self.analyzer.clone() }))
    }

    async fn health_check(&self) -> Result<bool> {
        Ok(self.analyzer.is_some())
    }

    fn priority(&self) -> i32 { 50 }
}

/// Vision session - analyzes images without browser
pub struct VisionSession {
    analyzer: Option<Arc<dyn VisionAnalyzer>>,
}

#[async_trait]
impl DesktopSession for VisionSession {
    async fn navigate(&self, _url: &str) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool cannot navigate".to_string()))
    }

    async fn wait_for_selector(&self, _selector: &str, _timeout_ms: u64) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool has no DOM".to_string()))
    }

    async fn query_selector_all(&self, _selector: &str) -> Result<Vec<DesktopElement>> {
        Ok(Vec::new())
    }

    async fn query_selector(&self, _selector: &str) -> Result<Option<DesktopElement>> {
        Ok(None)
    }

    async fn get_text(&self, _element: &DesktopElement) -> Result<String> {
        Ok(String::new())
    }

    async fn get_attribute(&self, _element: &DesktopElement, _attr: &str) -> Result<Option<String>> {
        Ok(None)
    }

    async fn click(&self, _element: &DesktopElement) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool cannot click".to_string()))
    }

    async fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool cannot type".to_string()))
    }

    async fn evaluate(&self, _script: &str) -> Result<serde_json::Value> {
        Ok(serde_json::Value::Null)
    }

    async fn screenshot(&self, _path: &str) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool cannot screenshot".to_string()))
    }

    async fn pdf(&self, _path: &str) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("Vision tool cannot generate PDF".to_string()))
    }

    async fn get_cookies(&self) -> Result<Vec<DesktopCookie>> {
        Ok(Vec::new())
    }

    async fn set_cookies(&self, _cookies: &[DesktopCookie]) -> Result<()> {
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        Ok(())
    }
}
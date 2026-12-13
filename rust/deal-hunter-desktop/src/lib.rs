//! Desktop integration for Deal Hunter
//!
//! This crate provides integration with various desktop automation tools:
//! - Playwright (primary)
//! - Chrome DevTools Protocol (CDP)
//! - Selenium WebDriver
//! - Puppeteer
//! - Vision-only mode (for headless servers)

pub mod playwright;
pub mod cdp;
pub mod selenium;
pub mod puppeteer;
pub mod factory;
pub mod coordinator;
pub mod vision;

pub use factory::DesktopToolFactory;
pub use coordinator::DesktopCoordinator;
pub use vision::{VisionTool, VisionSession};
pub use deal_hunter_core::models::*;

use deal_hunter_core::{
    models::*, browser::{BrowserConfig, BrowserBackend, BrowserManager}, error::Result
};
use std::sync::Arc;
use async_trait::async_trait;
use serde::{Serialize, Deserialize};

/// Desktop automation tool trait
#[async_trait]
pub trait DesktopTool: Send + Sync {
    fn name(&self) -> &str;
    fn tool_type(&self) -> DesktopToolType;
    fn capabilities(&self) -> Vec<DesktopCapability>;
    async fn initialize(&mut self) -> Result<()>;
    async fn create_session(&self, session_id: &str) -> Result<Box<dyn DesktopSession>>;
    async fn health_check(&self) -> Result<bool>;
    fn priority(&self) -> i32;
}

/// Desktop tool types
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DesktopToolType {
    Playwright,
    CDP,
    Selenium,
    Puppeteer,
    Vision,
    Custom(String),
}

/// Desktop capabilities
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopCapability {
    BrowserAutomation,
    Screenshots,
    PDFGeneration,
    NetworkInterception,
    ConsoleLogs,
    FileUpload,
    FileDownload,
    ClipboardAccess,
    Geolocation,
    Permissions,
    Authentication,
    VisionAnalysis,
    HeadlessMode,
    VisibleMode,
    MobileEmulation,
    TouchEmulation,
}

/// Desktop session trait
#[async_trait]
pub trait DesktopSession: Send + Sync {
    async fn navigate(&self, url: &str) -> Result<()>;
    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> Result<()>;
    async fn query_selector_all(&self, selector: &str) -> Result<Vec<DesktopElement>>;
    async fn query_selector(&self, selector: &str) -> Result<Option<DesktopElement>>;
    async fn get_text(&self, element: &DesktopElement) -> Result<String>;
    async fn get_attribute(&self, element: &DesktopElement, attr: &str) -> Result<Option<String>>;
    async fn click(&self, element: &DesktopElement) -> Result<()>;
    async fn type_text(&self, selector: &str, text: &str) -> Result<()>;
    async fn evaluate(&self, script: &str) -> Result<serde_json::Value>;
    async fn screenshot(&self, path: &str) -> Result<()>;
    async fn pdf(&self, path: &str) -> Result<()>;
    async fn get_cookies(&self) -> Result<Vec<DesktopCookie>>;
    async fn set_cookies(&self, cookies: &[DesktopCookie]) -> Result<()>;
    async fn close(&self) -> Result<()>;
}

/// Desktop element handle
#[derive(Debug, Clone)]
pub struct DesktopElement {
    pub id: String,
    pub selector: String,
    pub tool_type: DesktopToolType,
}

/// Desktop cookie
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires: Option<i64>,
    pub http_only: bool,
    pub secure: bool,
    pub same_site: Option<String>,
}
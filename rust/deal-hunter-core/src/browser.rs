//! Browser abstraction layer supporting multiple backends

use async_trait::async_trait;
use crate::models::{ElementHandle, BrowserSession};
use crate::error::Result;
use std::sync::Arc;
use serde::{Deserialize, Serialize};

/// Browser backend type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserBackend {
    Playwright,
    CDP,
    Selenium,
    Puppeteer,
    Vision, // Vision-only mode (no browser)
}

/// Browser configuration
#[derive(Debug, Clone)]
pub struct BrowserConfig {
    pub backend: BrowserBackend,
    pub headless: bool,
    pub slow_mo: u32,
    pub user_data_dir: Option<String>,
    pub cdp_endpoint: Option<String>,
    pub browser_executable: Option<String>,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub timeout_ms: u64,
    pub ignore_https_errors: bool,
    pub extra_args: Vec<String>,
}

impl Default for BrowserConfig {
    fn default() -> Self {
        Self {
            backend: BrowserBackend::Playwright,
            headless: true,
            slow_mo: 0,
            user_data_dir: None,
            cdp_endpoint: Some("http://127.0.0.1:9222".to_string()),
            browser_executable: None,
            viewport_width: 1920,
            viewport_height: 1080,
            timeout_ms: 30000,
            ignore_https_errors: false,
            extra_args: Vec::new(),
        }
    }
}

/// Browser manager - creates and manages browser sessions
pub struct BrowserManager {
    config: BrowserConfig,
    playwright: Option<Arc<playwright::Playwright>>,
    cdp_client: Option<Arc<cdp::Client>>,
}

impl BrowserManager {
    pub fn new(config: BrowserConfig) -> Self {
        Self {
            config,
            playwright: None,
            cdp_client: None,
        }
    }

    pub async fn initialize(&mut self) -> Result<()> {
        match self.config.backend {
            BrowserBackend::Playwright => {
                let playwright = playwright::Playwright::initialize()
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Playwright init failed: {}", e)))?;
                self.playwright = Some(Arc::new(playwright));
            }
            BrowserBackend::CDP => {
                if let Some(endpoint) = &self.config.cdp_endpoint {
                    let client = cdp::Client::new(endpoint)
                        .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP connect failed: {}", e)))?;
                    self.cdp_client = Some(Arc::new(client));
                } else {
                    return Err(crate::error::DealHunterError::Browser("CDP endpoint required".to_string()));
                }
            }
            BrowserBackend::Vision => {
                // Vision mode - no browser needed
            }
            _ => {
                return Err(crate::error::DealHunterError::Browser("Backend not yet implemented".to_string()));
            }
        }
        Ok(())
    }

    pub async fn new_session(&self, session_id: &str) -> Result<Box<dyn BrowserSession>> {
        match self.config.backend {
            BrowserBackend::Playwright => {
                let playwright = self.playwright.as_ref()
                    .ok_or_else(|| crate::error::DealHunterError::Browser("Playwright not initialized".to_string()))?;
                
                let browser_type = playwright.chromium();
                let mut launch_options = playwright::LaunchOptions::default();
                launch_options.headless = self.config.headless;
                launch_options.slow_mo = self.config.slow_mo;
                launch_options.args = self.config.extra_args.clone();
                
                if let Some(exec) = &self.config.browser_executable {
                    launch_options.executable_path = Some(exec.clone());
                }
                if let Some(user_data) = &self.config.user_data_dir {
                    launch_options.user_data_dir = Some(user_data.clone());
                }

                let browser = browser_type.launch(launch_options)
                    .await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Browser launch failed: {}", e)))?;

                let context = browser.new_context(playwright::BrowserNewContextOptions::default())
                    .await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Context creation failed: {}", e)))?;

                let page = context.new_page()
                    .await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Page creation failed: {}", e)))?;

                page.set_viewport_size(self.config.viewport_width, self.config.viewport_height)
                    .await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Viewport set failed: {}", e)))?;

                page.set_default_timeout(self.config.timeout_ms)
                    .await;

                Ok(Box::new(PlaywrightSession {
                    page,
                    context,
                    browser,
                }))
            }
            BrowserBackend::CDP => {
                let client = self.cdp_client.as_ref()
                    .ok_or_else(|| crate::error::DealHunterError::Browser("CDP not initialized".to_string()))?;
                
                // Create a new target/page via CDP
                let target = client.create_target("about:blank").await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP target creation failed: {}", e)))?;
                
                let session = client.connect_to_target(&target.target_id).await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP session failed: {}", e)))?;

                Ok(Box::new(CDPSession {
                    client: client.clone(),
                    session_id: session.session_id.clone(),
                    target_id: target.target_id.clone(),
                }))
            }
            BrowserBackend::Vision => {
                Ok(Box::new(VisionSession::new()))
            }
            _ => Err(crate::error::DealHunterError::Browser("Backend not implemented".to_string())),
        }
    }

    pub async fn close(&self) -> Result<()> {
        // Browser sessions handle their own cleanup
        Ok(())
    }
}

/// Playwright browser session
struct PlaywrightSession {
    page: playwright::Page,
    context: playwright::BrowserContext,
    browser: playwright::Browser,
}

#[async_trait]
impl BrowserSession for PlaywrightSession {
    async fn goto(&self, url: &str) -> Result<()> {
        self.page.goto(url, playwright::GotoOptions::default())
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Navigation failed: {}", e)))?;
        Ok(())
    }

    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> Result<()> {
        self.page.wait_for_selector(selector, playwright::WaitForSelectorOptions::default())
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Wait for selector failed: {}", e)))?;
        Ok(())
    }

    async fn query_selector_all(&self, selector: &str) -> Result<Vec<ElementHandle>> {
        let elements = self.page.query_selector_all(selector)
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Query selector all failed: {}", e)))?;

        Ok(elements.into_iter().enumerate().map(|(i, _)| ElementHandle {
            id: format!("pw_{}", i),
            selector: selector.to_string(),
        }).collect())
    }

    async fn query_selector(&self, selector: &str) -> Result<Option<ElementHandle>> {
        let element = self.page.query_selector(selector)
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Query selector failed: {}", e)))?;

        Ok(element.map(|_| ElementHandle {
            id: "pw_single".to_string(),
            selector: selector.to_string(),
        }))
    }

    async fn get_text(&self, element: &ElementHandle) -> Result<String> {
        // In Playwright, we'd need the actual element handle
        // This is simplified - real implementation would store element handles
        Ok(String::new())
    }

    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> Result<Option<String>> {
        Ok(None)
    }

    async fn click(&self, element: &ElementHandle) -> Result<()> {
        self.page.click(&element.selector, playwright::ClickOptions::default())
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Click failed: {}", e)))?;
        Ok(())
    }

    async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        self.page.fill(selector, text, playwright::FillOptions::default())
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Type failed: {}", e)))?;
        Ok(())
    }

    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        let result = self.page.evaluate(script)
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Evaluate failed: {}", e)))?;
        Ok(result)
    }

    async fn screenshot(&self, path: &str) -> Result<()> {
        self.page.screenshot(playwright::PageScreenshotOptions::default())
            .await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Screenshot failed: {}", e)))?;
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        self.context.close().await.ok();
        self.browser.close().await.ok();
        Ok(())
    }
}

/// CDP browser session
struct CDPSession {
    client: Arc<cdp::Client>,
    session_id: String,
    target_id: String,
}

#[async_trait]
impl BrowserSession for CDPSession {
    async fn goto(&self, url: &str) -> Result<()> {
        self.client.navigate(self.session_id.clone(), url.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP navigation failed: {}", e)))?;
        Ok(())
    }

    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> Result<()> {
        // CDP doesn't have built-in wait, implement polling
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < timeout_ms as u128 {
            if let Ok(Some(_)) = self.query_selector(selector).await {
                return Ok(());
            }
            tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        }
        Err(crate::error::DealHunterError::Browser("Timeout waiting for selector".to_string()))
    }

    async fn query_selector_all(&self, selector: &str) -> Result<Vec<ElementHandle>> {
        let result = self.client.query_selector_all(self.session_id.clone(), selector.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP query failed: {}", e)))?;
        
        Ok(result.into_iter().enumerate().map(|(i, node_id)| ElementHandle {
            id: format!("cdp_{}_{}", node_id, i),
            selector: selector.to_string(),
        }).collect())
    }

    async fn query_selector(&self, selector: &str) -> Result<Option<ElementHandle>> {
        let result = self.client.query_selector(self.session_id.clone(), selector.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP query failed: {}", e)))?;
        
        Ok(result.map(|node_id| ElementHandle {
            id: format!("cdp_{}", node_id),
            selector: selector.to_string(),
        }))
    }

    async fn get_text(&self, element: &ElementHandle) -> Result<String> {
        let result = self.client.get_text(self.session_id.clone(), element.id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP get text failed: {}", e)))?;
        Ok(result)
    }

    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> Result<Option<String>> {
        let result = self.client.get_attribute(self.session_id.clone(), element.id.clone(), attr.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP get attribute failed: {}", e)))?;
        Ok(result)
    }

    async fn click(&self, element: &ElementHandle) -> Result<()> {
        self.client.click(self.session_id.clone(), element.id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP click failed: {}", e)))?;
        Ok(())
    }

    async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        self.client.type_text(self.session_id.clone(), selector.to_string(), text.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP type failed: {}", e)))?;
        Ok(())
    }

    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        let result = self.client.evaluate(self.session_id.clone(), script.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP evaluate failed: {}", e)))?;
        Ok(result)
    }

    async fn screenshot(&self, path: &str) -> Result<()> {
        let data = self.client.screenshot(self.session_id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP screenshot failed: {}", e)))?;
        std::fs::write(path, data)?;
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        self.client.close_target(self.target_id.clone()).await.ok();
        Ok(())
    }
}

/// Vision-only session (for image analysis without browser)
struct VisionSession {
    // In a real implementation, this would connect to a vision model
}

impl VisionSession {
    fn new() -> Self {
        Self {}
    }
}

#[async_trait]
impl BrowserSession for VisionSession {
    async fn goto(&self, _url: &str) -> Result<()> {
        Err(crate::error::DealHunterError::Browser("Vision session cannot navigate".to_string()))
    }

    async fn wait_for_selector(&self, _selector: &str, _timeout_ms: u64) -> Result<()> {
        Err(crate::error::DealHunterError::Browser("Vision session has no DOM".to_string()))
    }

    async fn query_selector_all(&self, _selector: &str) -> Result<Vec<ElementHandle>> {
        Ok(Vec::new())
    }

    async fn query_selector(&self, _selector: &str) -> Result<Option<ElementHandle>> {
        Ok(None)
    }

    async fn get_text(&self, _element: &ElementHandle) -> Result<String> {
        Ok(String::new())
    }

    async fn get_attribute(&self, _element: &ElementHandle, _attr: &str) -> Result<Option<String>> {
        Ok(None)
    }

    async fn click(&self, _element: &ElementHandle) -> Result<()> {
        Err(crate::error::DealHunterError::Browser("Vision session cannot click".to_string()))
    }

    async fn type_text(&self, _selector: &str, _text: &str) -> Result<()> {
        Err(crate::error::DealHunterError::Browser("Vision session cannot type".to_string()))
    }

    async fn evaluate(&self, _script: &str) -> Result<serde_json::Value> {
        Ok(serde_json::Value::Null)
    }

    async fn screenshot(&self, _path: &str) -> Result<()> {
        Err(crate::error::DealHunterError::Browser("Vision session cannot screenshot".to_string()))
    }

    async fn close(&self) -> Result<()> {
        Ok(())
    }
}

/// Factory for creating browser managers with fallback
pub struct BrowserFactory;

impl BrowserFactory {
    pub fn create_with_fallback(configs: Vec<BrowserConfig>) -> BrowserManager {
        // Try each config in order until one works
        for config in configs {
            let mut manager = BrowserManager::new(config);
            // In real implementation, we'd try to initialize and catch errors
            return manager;
        }
        // Default fallback
        BrowserManager::new(BrowserConfig::default())
    }

    pub async fn detect_available_backends() -> Vec<BrowserBackend> {
        let mut backends = Vec::new();
        
        // Check for Playwright
        if std::process::Command::new("playwright").arg("--version").output().is_ok() {
            backends.push(BrowserBackend::Playwright);
        }
        
        // Check for Chrome/Chromium with CDP
        if Self::is_chrome_running_with_cdp().await {
            backends.push(BrowserBackend::CDP);
        }
        
        // Vision is always available if API key is set
        if std::env::var("OPENAI_API_KEY").is_ok() || std::env::var("ANTHROPIC_API_KEY").is_ok() {
            backends.push(BrowserBackend::Vision);
        }
        
        backends
    }

    async fn is_chrome_running_with_cdp() -> bool {
        // Try to connect to CDP endpoint
        reqwest::get("http://127.0.0.1:9222/json/version").await.is_ok()
    }
}

// Placeholder modules for external dependencies
// In real implementation, these would be actual dependencies
mod playwright {
    use std::default::Default;

    #[derive(Default)]
    pub struct Playwright;
    #[derive(Default)]
    pub struct Browser;
    #[derive(Default)]
    pub struct BrowserContext;
    #[derive(Default)]
    pub struct Page;
    #[derive(Default)]
    pub struct LaunchOptions {
        pub headless: bool,
        pub slow_mo: u32,
        pub args: Vec<String>,
        pub executable_path: Option<String>,
        pub user_data_dir: Option<String>,
    }
    #[derive(Default)]
    pub struct BrowserNewContextOptions;
    #[derive(Default)]
    pub struct GotoOptions;
    #[derive(Default)]
    pub struct WaitForSelectorOptions;
    #[derive(Default)]
    pub struct ClickOptions;
    #[derive(Default)]
    pub struct FillOptions;
    #[derive(Default)]
    pub struct PageScreenshotOptions;

    impl Playwright {
        pub fn initialize() -> Result<Self, String> { Ok(Self) }
        pub fn chromium(&self) -> BrowserType { BrowserType }
    }

    #[derive(Default)]
    pub struct BrowserType;
    impl BrowserType {
        pub fn launch(&self, _opts: LaunchOptions) -> impl std::future::Future<Output = Result<Browser, String>> {
            async { Ok(Browser) }
        }
    }

    impl Browser {
        pub fn new_context(&self, _opts: BrowserNewContextOptions) -> impl std::future::Future<Output = Result<BrowserContext, String>> {
            async { Ok(BrowserContext) }
        }
        pub fn close(&self) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
    }

    impl BrowserContext {
        pub fn new_page(&self) -> impl std::future::Future<Output = Result<Page, String>> {
            async { Ok(Page) }
        }
        pub fn close(&self) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
    }

    impl Page {
        pub fn goto(&self, _url: &str, _opts: GotoOptions) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn wait_for_selector(&self, _selector: &str, _opts: WaitForSelectorOptions) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn query_selector_all(&self, _selector: &str) -> impl std::future::Future<Output = Result<Vec<()>, String>> {
            async { Ok(Vec::new()) }
        }
        pub fn query_selector(&self, _selector: &str) -> impl std::future::Future<Output = Result<Option<()>, String>> {
            async { Ok(None) }
        }
        pub fn click(&self, _selector: &str, _opts: ClickOptions) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn fill(&self, _selector: &str, _text: &str, _opts: FillOptions) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn evaluate(&self, _script: &str) -> impl std::future::Future<Output = Result<serde_json::Value, String>> {
            async { Ok(serde_json::Value::Null) }
        }
        pub fn screenshot(&self, _opts: PageScreenshotOptions) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn set_viewport_size(&self, _w: u32, _h: u32) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn set_default_timeout(&self, _ms: u64) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
    }
}

mod cdp {
    #[derive(Default)]
    pub struct Client;
    #[derive(Default)]
    pub struct Session { pub session_id: String }
    #[derive(Default)]
    pub struct Target { pub target_id: String, pub session_id: String }

    impl Client {
        pub fn new(_endpoint: &str) -> Result<Self, String> { Ok(Self) }
        pub fn create_target(&self, _url: &str) -> impl std::future::Future<Output = Result<Target, String>> {
            async { Ok(Target { target_id: "1".to_string(), session_id: "1".to_string() }) }
        }
        pub fn connect_to_target(&self, _target_id: &str) -> impl std::future::Future<Output = Result<Session, String>> {
            async { Ok(Session { session_id: "1".to_string() }) }
        }
        pub fn navigate(&self, _session_id: String, _url: String) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn query_selector_all(&self, _session_id: String, _selector: String) -> impl std::future::Future<Output = Result<Vec<String>, String>> {
            async { Ok(Vec::new()) }
        }
        pub fn query_selector(&self, _session_id: String, _selector: String) -> impl std::future::Future<Output = Result<Option<String>, String>> {
            async { Ok(None) }
        }
        pub fn get_text(&self, _session_id: String, _element_id: String) -> impl std::future::Future<Output = Result<String, String>> {
            async { Ok(String::new()) }
        }
        pub fn get_attribute(&self, _session_id: String, _element_id: String, _attr: String) -> impl std::future::Future<Output = Result<Option<String>, String>> {
            async { Ok(None) }
        }
        pub fn click(&self, _session_id: String, _element_id: String) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn type_text(&self, _session_id: String, _selector: String, _text: String) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
        pub fn evaluate(&self, _session_id: String, _script: String) -> impl std::future::Future<Output = Result<serde_json::Value, String>> {
            async { Ok(serde_json::Value::Null) }
        }
        pub fn screenshot(&self, _session_id: String) -> impl std::future::Future<Output = Result<Vec<u8>, String>> {
            async { Ok(Vec::new()) }
        }
        pub fn close_target(&self, _target_id: String) -> impl std::future::Future<Output = Result<(), String>> {
            async { Ok(()) }
        }
    }
}

// Desktop automation types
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

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DesktopToolType {
    Playwright,
    CDP,
    Selenium,
    Puppeteer,
    Vision,
    Custom(String),
}

#[derive(Debug, Clone)]
pub struct DesktopElement {
    pub id: String,
    pub selector: String,
    pub tool_type: DesktopToolType,
}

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

#[derive(Debug, Clone)]
pub struct DesktopTool {
    pub name: String,
    pub tool_type: DesktopToolType,
    pub capabilities: Vec<DesktopCapability>,
    pub priority: i32,
}

#[derive(Debug, Clone)]
pub struct DesktopSession {
    pub session_id: String,
    pub tool_type: DesktopToolType,
}

#[async_trait::async_trait]
pub trait DesktopToolTrait: Send + Sync {
    fn name(&self) -> &str;
    fn tool_type(&self) -> DesktopToolType;
    fn capabilities(&self) -> Vec<DesktopCapability>;
    async fn initialize(&mut self) -> crate::error::Result<()>;
    async fn create_session(&self, session_id: &str) -> crate::error::Result<Box<dyn DesktopSessionTrait>>;
    async fn health_check(&self) -> crate::error::Result<bool>;
    fn priority(&self) -> i32;
}

#[async_trait::async_trait]
pub trait DesktopSessionTrait: Send + Sync {
    async fn navigate(&self, url: &str) -> crate::error::Result<()>;
    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> crate::error::Result<()>;
    async fn query_selector_all(&self, selector: &str) -> crate::error::Result<Vec<DesktopElement>>;
    async fn query_selector(&self, selector: &str) -> crate::error::Result<Option<DesktopElement>>;
    async fn get_text(&self, element: &DesktopElement) -> crate::error::Result<String>;
    async fn get_attribute(&self, element: &DesktopElement, attr: &str) -> crate::error::Result<Option<String>>;
    async fn click(&self, element: &DesktopElement) -> crate::error::Result<()>;
    async fn type_text(&self, selector: &str, text: &str) -> crate::error::Result<()>;
    async fn evaluate(&self, script: &str) -> crate::error::Result<serde_json::Value>;
    async fn screenshot(&self, path: &str) -> crate::error::Result<()>;
    async fn pdf(&self, path: &str) -> crate::error::Result<()>;
    async fn get_cookies(&self) -> crate::error::Result<Vec<DesktopCookie>>;
    async fn set_cookies(&self, cookies: &[DesktopCookie]) -> crate::error::Result<()>;
    async fn close(&self) -> crate::error::Result<()>;
}
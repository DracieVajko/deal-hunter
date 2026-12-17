//! Browser abstraction layer supporting multiple backends

use async_trait::async_trait;
use crate::models::{ElementHandle, BrowserSession};
use crate::error::Result;
use std::sync::Arc;

/// Browser backend type
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrowserBackend {
    Playwright,
    CDP,
    Selenium,
    Puppeteer,
    Vision,
    /// Plain HTTP fetches (reqwest) - no real browser required
    Http,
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
        Self { config, playwright: None, cdp_client: None }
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
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub async fn new_session(&self, _session_id: &str) -> Result<Box<dyn BrowserSession>> {
        match self.config.backend {
            BrowserBackend::Playwright => {
                let playwright = self.playwright.as_ref()
                    .ok_or_else(|| crate::error::DealHunterError::Browser("Playwright not initialized".to_string()))?;
                let browser_type = playwright.chromium();
                let mut launch_options = playwright::LaunchOptions::default();
                launch_options.headless = self.config.headless;
                launch_options.slow_mo = self.config.slow_mo;
                launch_options.args = self.config.extra_args.clone();
                launch_options.executable_path = self.config.browser_executable.clone();
                launch_options.user_data_dir = self.config.user_data_dir.clone();

                let browser = browser_type.launch(launch_options).await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Browser launch failed: {}", e)))?;
                let context = browser.new_context(playwright::BrowserNewContextOptions::default()).await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Context creation failed: {}", e)))?;
                let page = context.new_page().await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Page creation failed: {}", e)))?;
                page.set_viewport_size(self.config.viewport_width, self.config.viewport_height).await
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("Viewport set failed: {}", e)))?;
                page.set_default_timeout(self.config.timeout_ms).await;

                Ok(Box::new(PlaywrightSession {
                    page,
                    context,
                    browser,
                    element_handles: std::sync::Mutex::new(std::collections::HashMap::new()),
                    next_id: std::sync::atomic::AtomicUsize::new(0),
                }))
            }
            BrowserBackend::CDP => {
                let client = self.cdp_client.as_ref()
                    .ok_or_else(|| crate::error::DealHunterError::Browser("CDP not initialized".to_string()))?;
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
            BrowserBackend::Selenium => Err(crate::error::DealHunterError::Browser("Selenium not implemented".to_string())),
            BrowserBackend::Puppeteer => Err(crate::error::DealHunterError::Browser("Puppeteer not implemented".to_string())),
            BrowserBackend::Http => Ok(Box::new(HttpSession {
                client: reqwest::Client::builder()
                    .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0 Safari/537.36")
                    .timeout(std::time::Duration::from_millis(self.config.timeout_ms))
                    .redirect(reqwest::redirect::Policy::custom(|attempt| {
                        if attempt.previous().len() >= 10 {
                            return attempt.error("too many redirects");
                        }
                        let next = attempt.url().as_str();
                        if is_public_http_url(next) && host_resolves_publicly(next) {
                            attempt.follow()
                        } else {
                            attempt.error("redirect to non-public URL blocked")
                        }
                    }))
                    .build()
                    .map_err(|e| crate::error::DealHunterError::Browser(format!("HTTP client failed: {}", e)))?,
                html: std::sync::Mutex::new(String::new()),
            })),
            BrowserBackend::Vision => Ok(Box::new(VisionSession)),
        }
    }

    pub fn backend(&self) -> BrowserBackend {
        self.config.backend
    }
}

/// Playwright browser session
struct PlaywrightSession {
    page: playwright::Page,
    context: playwright::BrowserContext,
    browser: playwright::Browser,
    element_handles: std::sync::Mutex<std::collections::HashMap<String, playwright::ElementHandle>>,
    next_id: std::sync::atomic::AtomicUsize,
}

#[async_trait]
impl BrowserSession for PlaywrightSession {
    async fn goto(&self, url: &str) -> Result<()> {
        self.page.goto(url, playwright::GotoOptions::default()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Navigation failed: {}", e)))?;
        Ok(())
    }
    async fn wait_for_selector(&self, selector: &str, _timeout_ms: u64) -> Result<()> {
        self.page.wait_for_selector(selector, playwright::WaitForSelectorOptions::default()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Wait for selector failed: {}", e)))?;
        Ok(())
    }
    async fn query_selector_all(&self, selector: &str) -> Result<Vec<ElementHandle>> {
        let elements = self.page.query_selector_all(selector).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Query selector all failed: {}", e)))?;
        let mut handles = self.element_handles.lock().unwrap();
        let mut results = Vec::new();
        for element in elements.into_iter() {
            let id = format!("pw_{}", self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            handles.insert(id.clone(), element);
            results.push(ElementHandle { id, selector: selector.to_string() });
        }
        Ok(results)
    }
    async fn query_selector(&self, selector: &str) -> Result<Option<ElementHandle>> {
        let element = self.page.query_selector(selector).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Query selector failed: {}", e)))?;
        if let Some(element) = element {
            let id = format!("pw_{}", self.next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
            self.element_handles.lock().unwrap().insert(id.clone(), element);
            Ok(Some(ElementHandle { id, selector: selector.to_string() }))
        } else {
            Ok(None)
        }
    }
    async fn get_text(&self, element: &ElementHandle) -> Result<String> {
        let handle = { self.element_handles.lock().unwrap().get(&element.id).cloned() };
        if let Some(handle) = handle {
            handle.text_content().await
                .map_err(|e| crate::error::DealHunterError::Browser(format!("Get text failed: {}", e)))
        } else {
            Ok(String::new())
        }
    }
    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> Result<Option<String>> {
        let handle = { self.element_handles.lock().unwrap().get(&element.id).cloned() };
        if let Some(handle) = handle {
            handle.get_attribute(attr).await
                .map_err(|e| crate::error::DealHunterError::Browser(format!("Get attribute failed: {}", e)))
        } else {
            Ok(None)
        }
    }
    async fn click(&self, element: &ElementHandle) -> Result<()> {
        self.page.click(&element.selector, playwright::ClickOptions::default()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Click failed: {}", e)))?;
        Ok(())
    }
    async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        self.page.fill(selector, text, playwright::FillOptions::default()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Type failed: {}", e)))?;
        Ok(())
    }
    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        self.page.evaluate(script).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Evaluate failed: {}", e)))
    }
    async fn screenshot(&self, path: &str) -> Result<()> {
        self.page.screenshot(playwright::PageScreenshotOptions {
            path: Some(path.into()),
            full_page: Some(true),
        }).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Screenshot failed: {}", e)))?;
        Ok(())
    }
    async fn close(&self) -> Result<()> {
        self.context.close().await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Context close failed: {}", e)))?;
        self.browser.close().await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Browser close failed: {}", e)))?;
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
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP navigation failed: {}", e)))
    }
    async fn wait_for_selector(&self, _selector: &str, _timeout_ms: u64) -> Result<()> {
        tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
        Ok(())
    }
    async fn query_selector_all(&self, selector: &str) -> Result<Vec<ElementHandle>> {
        let elements = self.client.query_selector_all(self.session_id.clone(), selector.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP query selector all failed: {}", e)))?;
        Ok(elements.into_iter().enumerate().map(|(i, _)| ElementHandle {
            id: format!("cdp_{}", i),
            selector: selector.to_string(),
        }).collect())
    }
    async fn query_selector(&self, selector: &str) -> Result<Option<ElementHandle>> {
        let element = self.client.query_selector(self.session_id.clone(), selector.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP query selector failed: {}", e)))?;
        Ok(element.map(|_| ElementHandle { id: "cdp_single".to_string(), selector: selector.to_string() }))
    }
    async fn get_text(&self, element: &ElementHandle) -> Result<String> {
        self.client.get_text(self.session_id.clone(), element.id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP get text failed: {}", e)))
    }
    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> Result<Option<String>> {
        self.client.get_attribute(self.session_id.clone(), element.id.clone(), attr.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP get attribute failed: {}", e)))
    }
    async fn click(&self, element: &ElementHandle) -> Result<()> {
        self.client.click(self.session_id.clone(), element.id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP click failed: {}", e)))
    }
    async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        self.client.type_text(self.session_id.clone(), selector.to_string(), text.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP type failed: {}", e)))
    }
    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        self.client.evaluate(self.session_id.clone(), script.to_string()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP evaluate failed: {}", e)))
    }
    async fn screenshot(&self, path: &str) -> Result<()> {
        let bytes = self.client.screenshot(self.session_id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP screenshot failed: {}", e)))?;
        std::fs::write(path, bytes)
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Screenshot save failed: {}", e)))?;
        Ok(())
    }
    async fn close(&self) -> Result<()> {
        self.client.close_target(self.target_id.clone()).await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("CDP close failed: {}", e)))
    }
}


/// Only fetch public http(s) URLs: scraped links must not reach loopback,
/// private or link-local hosts (SSRF).
fn is_public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v4) => !(
            v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
        ),
        std::net::IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(std::net::IpAddr::V4(v4));
            }
            let seg = v6.segments();
            let unique_local = (seg[0] & 0xfe00) == 0xfc00;
            let link_local = (seg[0] & 0xffc0) == 0xfe80;
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || unique_local
                || link_local)
        }
    }
}

fn is_public_http_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else { return false };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    match parsed.host_str().map(|h| h.to_ascii_lowercase()) {
        Some(host) => {
            if host == "localhost"
                || host.ends_with(".localhost")
                || host.ends_with(".local")
                || host.ends_with(".internal")
            {
                return false;
            }
            let ip_host = host.trim_start_matches('[').trim_end_matches(']');
            match ip_host.parse::<std::net::IpAddr>() {
                Ok(ip) => is_public_ip(ip),
                // Require a dotted public-style hostname; single-label names
                // usually point at local network services.
                Err(_) => host.contains('.'),
            }
        }
        None => false,
    }
}

/// Resolve the hostname and require every address to be public.
fn host_resolves_publicly(url: &str) -> bool {
    use std::net::ToSocketAddrs;
    let Ok(parsed) = url::Url::parse(url) else { return false };
    let Some(host) = parsed.host_str() else { return false };
    let trimmed = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = trimmed.parse::<std::net::IpAddr>() {
        return is_public_ip(ip);
    }
    let port = parsed.port_or_known_default().unwrap_or(443);
    match (host, port).to_socket_addrs() {
        Ok(addrs) => {
            let mut saw_any = false;
            for addr in addrs {
                saw_any = true;
                if !is_public_ip(addr.ip()) {
                    return false;
                }
            }
            saw_any
        }
        Err(_) => false,
    }
}

/// Plain-HTTP session: fetches pages with reqwest, serves the HTML to adapters
struct HttpSession {
    client: reqwest::Client,
    html: std::sync::Mutex<String>,
}

#[async_trait]
impl BrowserSession for HttpSession {
    async fn goto(&self, url: &str) -> Result<()> {
        if !is_public_http_url(url) || !host_resolves_publicly(url) {
            return Err(crate::error::DealHunterError::Browser(format!(
                "Refusing to fetch non-public or non-http(s) URL: {}", url)));
        }
        let resp = self.client.get(url).send().await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("HTTP fetch failed: {}", e)))?;
        if !resp.status().is_success() {
            return Err(crate::error::DealHunterError::Browser(format!("HTTP {} for {}", resp.status(), url)));
        }
        let bytes = resp.bytes().await
            .map_err(|e| crate::error::DealHunterError::Browser(format!("HTTP body read failed: {}", e)))?;
        // Marketplaces mix UTF-8 and legacy encodings; prefer UTF-8, fall back to CP1250.
        let text = match String::from_utf8(bytes.to_vec()) {
            Ok(t) => t,
            Err(e) => encoding_rs::WINDOWS_1250.decode(e.as_bytes()).0.into_owned(),
        };
        *self.html.lock().unwrap() = text;
        Ok(())
    }
    async fn wait_for_selector(&self, selector: &str, _timeout_ms: u64) -> Result<()> {
        let html = self.html.lock().unwrap().clone();
        if !html.is_empty() {
            let document = scraper::Html::parse_document(&html);
            if let Ok(sel) = scraper::Selector::parse(selector) {
                let _ = document.select(&sel).next();
            }
        }
        Ok(())
    }
    async fn query_selector_all(&self, selector: &str) -> Result<Vec<ElementHandle>> {
        let html = self.html.lock().unwrap().clone();
        let document = scraper::Html::parse_document(&html);
        let sel = scraper::Selector::parse(selector)
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Bad selector {}: {:?}", selector, e)))?;
        Ok(document.select(&sel).enumerate().map(|(i, el)| ElementHandle {
            id: format!("http_{}", i),
            selector: el.html(),
        }).collect())
    }
    async fn query_selector(&self, selector: &str) -> Result<Option<ElementHandle>> {
        let html = self.html.lock().unwrap().clone();
        let document = scraper::Html::parse_document(&html);
        let sel = scraper::Selector::parse(selector)
            .map_err(|e| crate::error::DealHunterError::Browser(format!("Bad selector {}: {:?}", selector, e)))?;
        Ok(document.select(&sel).next().map(|el| ElementHandle {
            id: "http_first".to_string(),
            selector: el.html(),
        }))
    }
    async fn get_text(&self, element: &ElementHandle) -> Result<String> {
        let fragment = scraper::Html::parse_fragment(&element.selector);
        Ok(fragment.root_element().text().collect::<String>())
    }
    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> Result<Option<String>> {
        let fragment = scraper::Html::parse_fragment(&element.selector);
        Ok(fragment.root_element().value().attr(attr).map(|v| v.to_string()))
    }
    async fn click(&self, _element: &ElementHandle) -> Result<()> { Ok(()) }
    async fn type_text(&self, _selector: &str, _text: &str) -> Result<()> { Ok(()) }
    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        if script.contains("outerHTML") || script.contains("documentElement") {
            Ok(serde_json::Value::String(self.html.lock().unwrap().clone()))
        } else {
            Ok(serde_json::Value::Null)
        }
    }
    async fn screenshot(&self, _path: &str) -> Result<()> { Ok(()) }
    async fn close(&self) -> Result<()> { Ok(()) }
}

/// Vision-only session (no browser)
struct VisionSession;

#[async_trait]
impl BrowserSession for VisionSession {
    async fn goto(&self, _url: &str) -> Result<()> { Ok(()) }
    async fn wait_for_selector(&self, _selector: &str, _timeout_ms: u64) -> Result<()> { Ok(()) }
    async fn query_selector_all(&self, _selector: &str) -> Result<Vec<ElementHandle>> { Ok(Vec::new()) }
    async fn query_selector(&self, _selector: &str) -> Result<Option<ElementHandle>> { Ok(None) }
    async fn get_text(&self, _element: &ElementHandle) -> Result<String> { Ok(String::new()) }
    async fn get_attribute(&self, _element: &ElementHandle, _attr: &str) -> Result<Option<String>> { Ok(None) }
    async fn click(&self, _element: &ElementHandle) -> Result<()> { Ok(()) }
    async fn type_text(&self, _selector: &str, _text: &str) -> Result<()> { Ok(()) }
    async fn evaluate(&self, _script: &str) -> Result<serde_json::Value> { Ok(serde_json::Value::Null) }
    async fn screenshot(&self, _path: &str) -> Result<()> { Ok(()) }
    async fn close(&self) -> Result<()> { Ok(()) }
}

/// Desktop automation capability types
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopCapability {
    BrowserAutomation,
    Screenshots,
    PDFGeneration,
    NetworkInterception,
    ConsoleLogs,
    FileUpload,
    OCR,
    KeyboardInput,
    MouseInput,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DesktopToolType {
    Playwright,
    CDP,
    Selenium,
    Puppeteer,
    Vision,
    WindowsAutomation,
    MacAutomation,
    LinuxAutomation,
}

#[derive(Debug, Clone)]
pub struct DesktopTool {
    pub name: String,
    pub tool_type: DesktopToolType,
    pub capabilities: Vec<DesktopCapability>,
    pub config: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct DesktopSession {
    pub tool: DesktopTool,
    pub session_id: String,
    pub started_at: chrono::DateTime<chrono::Utc>,
}

/// Lightweight stand-in for the playwright crate surface used by this module.
/// Swap for the real `playwright` crate when it is available on the target platform.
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
    #[derive(Default, Clone)]
    pub struct ElementHandle;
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
    pub struct PageScreenshotOptions {
        pub path: Option<String>,
        pub full_page: Option<bool>,
    }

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
        pub fn query_selector_all(&self, _selector: &str) -> impl std::future::Future<Output = Result<Vec<ElementHandle>, String>> {
            async { Ok(Vec::new()) }
        }
        pub fn query_selector(&self, _selector: &str) -> impl std::future::Future<Output = Result<Option<ElementHandle>, String>> {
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

    impl ElementHandle {
        pub fn text_content(&self) -> impl std::future::Future<Output = Result<String, String>> {
            async { Ok(String::new()) }
        }
        pub fn get_attribute(&self, _attr: &str) -> impl std::future::Future<Output = Result<Option<String>, String>> {
            async { Ok(None) }
        }
    }
}

/// Lightweight stand-in for the Chrome DevTools Protocol client surface used here.
mod cdp {
    #[derive(Default)]
    pub struct Client;
    #[derive(Default)]
    pub struct Session { pub session_id: String }
    #[derive(Default)]
    pub struct Target { pub target_id: String }

    impl Client {
        pub fn new(_endpoint: &str) -> Result<Self, String> { Ok(Self) }
        pub fn create_target(&self, _url: &str) -> impl std::future::Future<Output = Result<Target, String>> {
            async { Ok(Target { target_id: "1".to_string() }) }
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

impl BrowserManager {
    pub fn get_desktop_capabilities(&self) -> Vec<DesktopCapability> {
        match self.config.backend {
            BrowserBackend::Playwright => vec![
                DesktopCapability::BrowserAutomation,
                DesktopCapability::Screenshots,
                DesktopCapability::PDFGeneration,
                DesktopCapability::NetworkInterception,
                DesktopCapability::ConsoleLogs,
            ],
            BrowserBackend::CDP => vec![
                DesktopCapability::BrowserAutomation,
                DesktopCapability::Screenshots,
                DesktopCapability::NetworkInterception,
                DesktopCapability::ConsoleLogs,
            ],
            BrowserBackend::Selenium | BrowserBackend::Puppeteer => vec![
                DesktopCapability::BrowserAutomation,
                DesktopCapability::Screenshots,
            ],
            BrowserBackend::Vision => vec![
                DesktopCapability::Screenshots,
                DesktopCapability::OCR,
            ],
            BrowserBackend::Http => vec![
                DesktopCapability::BrowserAutomation,
            ],
        }
    }
}

#[cfg(test)]
mod security_tests {
    use super::is_public_http_url;

    #[test]
    fn blocks_local_and_private_targets() {
        for url in [
            "http://localhost:8080/admin",
            "http://127.0.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.1/",
            "http://10.0.0.5/",
            "http://[::1]/",
            "file:///etc/passwd",
            "ftp://example.com/file",
            "http://printer.local/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://intranet/",
        ] {
            assert!(!is_public_http_url(url), "should block {}", url);
        }
    }

    #[test]
    fn allows_public_http_urls() {
        for url in [
            "https://www.bazos.sk/search.php?hledat=gpu",
            "http://www.ebay.de/sch/i.html?_nkw=rtx",
            "https://pc.bazos.sk/inzerat/123/x.php",
        ] {
            assert!(is_public_http_url(url), "should allow {}", url);
        }
    }
}

//! Selenium WebDriver desktop tool implementation

use super::*;
use deal_hunter_core::error::Result;
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use std::collections::HashMap;

pub struct SeleniumTool {
    client: Option<Client>,
    hub_url: String,
    session_id: Option<String>,
    capabilities: serde_json::Value,
    initialized: bool,
}

impl SeleniumTool {
    pub fn new(hub_url: String) -> Self {
        Self {
            client: None,
            hub_url,
            session_id: None,
            capabilities: serde_json::json!({
                "browserName": "chrome",
                "goog:chromeOptions": {
                    "args": ["--no-sandbox", "--disable-dev-shm-usage"]
                }
            }),
            initialized: false,
        }
    }

    pub fn with_default_hub() -> Self {
        Self::new("http://127.0.0.1:4444".to_string())
    }

    pub fn with_capabilities(mut self, capabilities: serde_json::Value) -> Self {
        self.capabilities = capabilities;
        self
    }
}

#[async_trait]
impl DesktopTool for SeleniumTool {
    fn name(&self) -> &str { "selenium" }
    fn tool_type(&self) -> DesktopToolType { DesktopToolType::Selenium }
    
    fn capabilities(&self) -> Vec<DesktopCapability> {
        vec![
            DesktopCapability::BrowserAutomation,
            DesktopCapability::Screenshots,
            DesktopCapability::FileUpload,
            DesktopCapability::FileDownload,
            DesktopCapability::HeadlessMode,
            DesktopCapability::VisibleMode,
            DesktopCapability::MobileEmulation,
        ]
    }

    async fn initialize(&mut self) -> Result<()> {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;

        // Test connection to Selenium hub
        let response = client.get(format!("{}/status", self.hub_url))
            .send()
            .await?;

        if response.status().is_success() {
            self.client = Some(client);
            self.initialized = true;
            Ok(())
        } else {
            Err(deal_hunter_core::error::DealHunterError::Browser(
                format!("Selenium hub not accessible: {}", self.hub_url)
            ))
        }
    }

    async fn create_session(&self, session_id: &str) -> Result<Box<dyn DesktopSession>> {
        if !self.initialized {
            return Err(deal_hunter_core::error::DealHunterError::Browser("Selenium not initialized".to_string()));
        }

        let client = self.client.as_ref().unwrap();
        
        // Create new session
        let response = client.post(format!("{}/session", self.hub_url))
            .json(&serde_json::json!({
                "capabilities": {
                    "alwaysMatch": self.capabilities
                }
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(deal_hunter_core::error::DealHunterError::Browser(
                "Failed to create Selenium session".to_string()
            ));
        }

        let session_data: SeleniumSessionResponse = response.json().await?;
        
        Ok(Box::new(SeleniumSession {
            client: client.clone(),
            hub_url: self.hub_url.clone(),
            session_id: session_data.value.session_id,
        }))
    }

    async fn health_check(&self) -> Result<bool> {
        if let Some(client) = &self.client {
            let response = client.get(format!("{}/status", self.hub_url))
                .timeout(std::time::Duration::from_secs(5))
                .send()
                .await;
            Ok(response.is_ok() && response.unwrap().status().is_success())
        } else {
            Ok(false)
        }
    }

    fn priority(&self) -> i32 { 80 }
}

#[derive(Deserialize)]
struct SeleniumSessionResponse {
    value: SeleniumSessionValue,
}

#[derive(Deserialize)]
struct SeleniumSessionValue {
    session_id: String,
    capabilities: serde_json::Value,
}

pub struct SeleniumSession {
    client: Client,
    hub_url: String,
    session_id: String,
}

#[async_trait]
impl DesktopSession for SeleniumSession {
    async fn navigate(&self, url: &str) -> Result<()> {
        let _ = self.client.post(format!("{}/session/{}/url", self.hub_url, self.session_id))
            .json(&serde_json::json!({"url": url}))
            .send()
            .await?;
        tracing::debug!("[Selenium {}] Navigate to: {}", self.session_id, url);
        Ok(())
    }

    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> Result<()> {
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < timeout_ms as u128 {
            if let Ok(Some(_)) = self.query_selector(selector).await {
                return Ok(());
            }
            tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
        }
        Err(deal_hunter_core::error::DealHunterError::Browser("Timeout waiting for selector".to_string()))
    }

    async fn query_selector_all(&self, selector: &str) -> Result<Vec<DesktopElement>> {
        let response = self.client.post(format!("{}/session/{}/elements", self.hub_url, self.session_id))
            .json(&serde_json::json!({
                "using": "css selector",
                "value": selector
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            return Ok(Vec::new());
        }

        let result: SeleniumElementsResponse = response.json().await?;
        
        Ok(result.value.into_iter().enumerate().map(|(i, elem)| DesktopElement {
            id: elem.element_id,
            selector: selector.to_string(),
            tool_type: DesktopToolType::Selenium,
        }).collect())
    }

    async fn query_selector(&self, selector: &str) -> Result<Option<DesktopElement>> {
        let response = self.client.post(format!("{}/session/{}/element", self.hub_url, self.session_id))
            .json(&serde_json::json!({
                "using": "css selector",
                "value": selector
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            return Ok(None);
        }

        let result: SeleniumElementResponse = response.json().await?;
        
        Ok(Some(DesktopElement {
            id: result.value.element_id,
            selector: selector.to_string(),
            tool_type: DesktopToolType::Selenium,
        }))
    }

    async fn get_text(&self, element: &DesktopElement) -> Result<String> {
        let response = self.client.get(format!(
            "{}/session/{}/element/{}/text",
            self.hub_url, self.session_id, element.id
        )).send().await?;

        if !response.status().is_success() {
            return Ok(String::new());
        }

        let result: SeleniumTextResponse = response.json().await?;
        Ok(result.value)
    }

    async fn get_attribute(&self, element: &DesktopElement, attr: &str) -> Result<Option<String>> {
        let response = self.client.get(format!(
            "{}/session/{}/element/{}/attribute/{}",
            self.hub_url, self.session_id, element.id, attr
        )).send().await?;

        if !response.status().is_success() {
            return Ok(None);
        }

        let result: SeleniumAttributeResponse = response.json().await?;
        Ok(result.value)
    }

    async fn click(&self, element: &DesktopElement) -> Result<()> {
        let _ = self.client.post(format!(
            "{}/session/{}/element/{}/click",
            self.hub_url, self.session_id, element.id
        )).send().await?;
        
        tracing::debug!("[Selenium {}] Click: {}", self.session_id, element.selector);
        Ok(())
    }

    async fn type_text(&self, selector: &str, text: &str) -> Result<()> {
        // First find element
        if let Some(element) = self.query_selector(selector).await? {
            let _ = self.client.post(format!(
                "{}/session/{}/element/{}/value",
                self.hub_url, self.session_id, element.id
            )).json(&serde_json::json!({
                "text": text,
                "value": text.chars().collect::<Vec<_>>()
            })).send().await?;
        }
        
        tracing::debug!("[Selenium {}] Type: {} -> {}", self.session_id, selector, text);
        Ok(())
    }

    async fn evaluate(&self, script: &str) -> Result<serde_json::Value> {
        let response = self.client.post(format!("{}/session/{}/execute/sync", self.hub_url, self.session_id))
            .json(&serde_json::json!({
                "script": script,
                "args": []
            }))
            .send()
            .await?;

        if !response.status().is_success() {
            return Ok(serde_json::Value::Null);
        }

        let result: SeleniumExecuteResponse = response.json().await?;
        Ok(result.value)
    }

    async fn screenshot(&self, path: &str) -> Result<()> {
        let response = self.client.get(format!(
            "{}/session/{}/screenshot",
            self.hub_url, self.session_id
        )).send().await?;

        if !response.status().is_success() {
            return Err(deal_hunter_core::error::DealHunterError::Browser("Screenshot failed".to_string()));
        }

        let result: SeleniumScreenshotResponse = response.json().await?;
        
        // Decode base64
        use base64::{Engine as _, engine::general_purpose};
        let image_data = general_purpose::STANDARD.decode(&result.value)?;
        std::fs::write(path, image_data)?;
        
        tracing::debug!("[Selenium {}] Screenshot saved: {}", self.session_id, path);
        Ok(())
    }

    async fn pdf(&self, _path: &str) -> Result<()> {
        Err(deal_hunter_core::error::DealHunterError::Browser("PDF not supported via Selenium".to_string()))
    }

    async fn get_cookies(&self) -> Result<Vec<DesktopCookie>> {
        let response = self.client.get(format!("{}/session/{}/cookie", self.hub_url, self.session_id))
            .send()
            .await?;

        if !response.status().is_success() {
            return Ok(Vec::new());
        }

        let result: SeleniumCookiesResponse = response.json().await?;
        
        Ok(result.value.into_iter().map(|c| DesktopCookie {
            name: c.name,
            value: c.value,
            domain: c.domain.unwrap_or_default(),
            path: c.path.unwrap_or_default(),
            expires: c.expiry,
            http_only: c.http_only.unwrap_or(false),
            secure: c.secure.unwrap_or(false),
            same_site: c.same_site,
        }).collect())
    }

    async fn set_cookies(&self, cookies: &[DesktopCookie]) -> Result<()> {
        for cookie in cookies {
            let _ = self.client.post(format!("{}/session/{}/cookie", self.hub_url, self.session_id))
                .json(&serde_json::json!({
                    "name": cookie.name,
                    "value": cookie.value,
                    "domain": cookie.domain,
                    "path": cookie.path,
                    "expiry": cookie.expires,
                    "httpOnly": cookie.http_only,
                    "secure": cookie.secure,
                    "sameSite": cookie.same_site,
                }))
                .send()
                .await?;
        }
        Ok(())
    }

    async fn close(&self) -> Result<()> {
        let _ = self.client.delete(format!("{}/session/{}", self.hub_url, self.session_id))
            .send()
            .await;
        tracing::debug!("[Selenium {}] Session closed", self.session_id);
        Ok(())
    }
}

#[derive(Deserialize)]
struct SeleniumElementsResponse {
    value: Vec<SeleniumElement>,
}

#[derive(Deserialize)]
struct SeleniumElement {
    #[serde(rename = "ELEMENT")]
    element_id: String,
    #[serde(rename = "element-6066-11e4-a52e-4f735466cecf")]
    element_id_alt: Option<String>,
}

#[derive(Deserialize)]
struct SeleniumElementResponse {
    value: SeleniumElement,
}

#[derive(Deserialize)]
struct SeleniumTextResponse {
    value: String,
}

#[derive(Deserialize)]
struct SeleniumAttributeResponse {
    value: Option<String>,
}

#[derive(Deserialize)]
struct SeleniumExecuteResponse {
    value: serde_json::Value,
}

#[derive(Deserialize)]
struct SeleniumScreenshotResponse {
    value: String, // base64 encoded
}

#[derive(Deserialize)]
struct SeleniumCookiesResponse {
    value: Vec<SeleniumCookie>,
}

#[derive(Deserialize)]
struct SeleniumCookie {
    name: String,
    value: String,
    domain: Option<String>,
    path: Option<String>,
    expiry: Option<i64>,
    http_only: Option<bool>,
    secure: Option<bool>,
    same_site: Option<String>,
}
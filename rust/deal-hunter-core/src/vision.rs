//! Vision model integration for image analysis and spec extraction

use crate::models::Deal;
use crate::error::Result;
use std::sync::Arc;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use reqwest::Client;
use base64::{Engine as _, engine::general_purpose};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisionConfig {
    pub model: String,
    pub endpoint: Option<String>,
    pub api_key: Option<String>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub analyze_images: bool,
    pub extract_specs: bool,
}

impl Default for VisionConfig {
    fn default() -> Self {
        Self {
            model: "gpt-4-vision-preview".to_string(),
            endpoint: Some("https://api.openai.com/v1/chat/completions".to_string()),
            api_key: std::env::var("OPENAI_API_KEY").ok(),
            max_tokens: 4096,
            temperature: 0.1,
            analyze_images: true,
            extract_specs: true,
        }
    }
}

#[derive(Debug, Serialize)]
struct VisionRequest {
    model: String,
    messages: Vec<VisionMessage>,
    max_tokens: u32,
    temperature: f32,
}

#[derive(Debug, Serialize)]
struct VisionMessage {
    role: String,
    content: Vec<VisionContent>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type")]
enum VisionContent {
    Text { text: String },
    ImageUrl { image_url: ImageUrl },
}

#[derive(Debug, Serialize)]
struct ImageUrl {
    url: String,
    detail: String,
}

#[derive(Debug, Deserialize)]
struct VisionResponse {
    choices: Vec<VisionChoice>,
}

#[derive(Debug, Deserialize)]
struct VisionChoice {
    message: VisionResponseMessage,
}

#[derive(Debug, Deserialize)]
struct VisionResponseMessage {
    content: String,
}

/// Trait for vision analysis
#[async_trait]
pub trait VisionAnalyzer: Send + Sync {
    async fn analyze_deals(&self, deals: Vec<Deal>) -> Result<Vec<Deal>>;
    async fn analyze_image(&self, image_url: &str, prompt: &str) -> Result<String>;
    async fn extract_gpu_specs(&self, images: &[String]) -> Result<GpuSpecs>;
}

/// GPU specifications extracted from images
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GpuSpecs {
    pub model: Option<String>,
    pub vram_gb: Option<u32>,
    pub vram_type: Option<String>, // GDDR6, GDDR6X, HBM2, etc.
    pub tdp_watts: Option<u32>,
    pub video_outputs: Vec<String>,
    pub power_connectors: Vec<String>,
    pub length_mm: Option<u32>,
    pub slots: Option<f32>,
    pub manufacturer: Option<String>,
    pub chipset: Option<String>,
    pub cuda_cores: Option<u32>,
    pub boost_clock_mhz: Option<u32>,
    pub memory_bus_bits: Option<u32>,
    pub memory_bandwidth_gbps: Option<f32>,
}

/// OpenAI Vision analyzer implementation
pub struct OpenAIVisionAnalyzer {
    config: VisionConfig,
    client: Client,
}

impl OpenAIVisionAnalyzer {
    pub fn new(config: VisionConfig) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("Failed to create HTTP client");
        
        Self { config, client }
    }

    pub fn from_env() -> Option<Self> {
        let api_key = std::env::var("OPENAI_API_KEY").ok()?;
        let config = VisionConfig {
            api_key: Some(api_key),
            ..Default::default()
        };
        Some(Self::new(config))
    }

    async fn call_vision(&self, messages: Vec<VisionMessage>) -> Result<String> {
        let api_key = self.config.api_key.as_ref()
            .ok_or_else(|| crate::error::DealHunterError::Vision("No API key configured".to_string()))?;

        let request = VisionRequest {
            model: self.config.model.clone(),
            messages,
            max_tokens: self.config.max_tokens,
            temperature: self.config.temperature,
        };

        let endpoint = self.config.endpoint.as_deref()
            .unwrap_or("https://api.openai.com/v1/chat/completions");

        let response = self.client
            .post(endpoint)
            .header("Authorization", format!("Bearer {}", api_key))
            .header("Content-Type", "application/json")
            .json(&request)
            .send()
            .await?;

        if !response.status().is_success() {
            let error_text = response.text().await?;
            return Err(crate::error::DealHunterError::Vision(format!("API error: {}", error_text)));
        }

        let vision_response: VisionResponse = response.json().await?;
        
        Ok(vision_response.choices.first()
            .map(|c| c.message.content.clone())
            .unwrap_or_default())
    }

    async fn download_image(&self, url: &str) -> Result<Vec<u8>> {
        let response = self.client.get(url).send().await?;
        if !response.status().is_success() {
            return Err(crate::error::DealHunterError::Vision(format!("Failed to download image: {}", url)));
        }
        Ok(response.bytes().await?.to_vec())
    }

    fn image_to_data_url(&self, image_data: &[u8], mime_type: &str) -> String {
        let base64 = general_purpose::STANDARD.encode(image_data);
        format!("data:{};base64,{}", mime_type, base64)
    }
}

#[async_trait]
impl VisionAnalyzer for OpenAIVisionAnalyzer {
    async fn analyze_deals(&self, deals: Vec<Deal>) -> Result<Vec<Deal>> {
        if !self.config.analyze_images {
            return Ok(deals);
        }

        let mut analyzed = Vec::new();
        
        for mut deal in deals {
            if deal.images.is_empty() {
                analyzed.push(deal);
                continue;
            }

            // Analyze first few images
            let images_to_analyze = deal.images.iter().take(3).cloned().collect::<Vec<_>>();
            
            if let Ok(mut specs) = self.extract_gpu_specs(&images_to_analyze).await {
                // Update deal with extracted specs
                if deal.vram_gb.is_none() {
                    deal.vram_gb = specs.vram_gb;
                }
                if deal.tdp_watts.is_none() {
                    deal.tdp_watts = specs.tdp_watts;
                }
                if deal.video_outputs.is_empty() {
                    deal.video_outputs = specs.video_outputs.clone();
                }
                // Store full specs in metadata
                deal.metadata.insert("vision_specs".to_string(), serde_json::to_value(&specs)?);
            }

            analyzed.push(deal);
        }

        Ok(analyzed)
    }

    async fn analyze_image(&self, image_url: &str, prompt: &str) -> Result<String> {
        let image_data = self.download_image(image_url).await?;
        let data_url = self.image_to_data_url(&image_data, "image/jpeg");

        let messages = vec![VisionMessage {
            role: "user".to_string(),
            content: vec![
                VisionContent::Text { text: prompt.to_string() },
                VisionContent::ImageUrl { image_url: ImageUrl { url: data_url, detail: "high".to_string() } },
            ],
        }];

        self.call_vision(messages).await
    }

    async fn extract_gpu_specs(&self, images: &[String]) -> Result<GpuSpecs> {
        if images.is_empty() {
            return Ok(GpuSpecs::default());
        }

        let prompt = r#"Analyze these GPU images and extract specifications. Return JSON with:
{
  "model": "exact model name if visible",
  "vram_gb": number,
  "vram_type": "GDDR6/GDDR6X/HBM2/etc",
  "tdp_watts": number,
  "video_outputs": ["HDMI", "DisplayPort", "DVI", "VGA", "USB-C"],
  "power_connectors": ["8-pin", "12-pin", "6-pin", "12VHPWR"],
  "length_mm": number,
  "slots": number (e.g. 2.0, 2.5, 3.0),
  "manufacturer": "ASUS/MSI/Gigabyte/etc",
  "chipset": "NVIDIA/AMD/Intel",
  "cuda_cores": number,
  "boost_clock_mhz": number,
  "memory_bus_bits": number,
  "memory_bandwidth_gbps": number
}

Look for: model stickers, spec labels, PCB text, cooler branding, box text, I/O shield ports, power connectors."#;

        let mut all_content = Vec::new();
        for (i, image_url) in images.iter().enumerate() {
            let image_data = self.download_image(image_url).await?;
            let data_url = self.image_to_data_url(&image_data, "image/jpeg");
            
            all_content.push(VisionContent::Text { 
                text: format!("Image {}:", i + 1) 
            });
            all_content.push(VisionContent::ImageUrl { 
                image_url: ImageUrl { url: data_url, detail: "high".to_string() } 
            });
        }
        
        all_content.insert(0, VisionContent::Text { text: prompt.to_string() });

        let messages = vec![VisionMessage {
            role: "user".to_string(),
            content: all_content,
        }];

        let response = self.call_vision(messages).await?;
        
        // Parse JSON from response
        let json_start = response.find('{').unwrap_or(0);
        let json_end = response.rfind('}').map(|i| i + 1).unwrap_or(response.len());
        let json_str = &response[json_start..json_end];
        
        serde_json::from_str(json_str)
            .map_err(|e| crate::error::DealHunterError::Vision(format!("Failed to parse vision response: {}", e)))
    }
}

/// Local vision analyzer (for Ollama/LM Studio with vision models)
pub struct LocalVisionAnalyzer {
    endpoint: String,
    model: String,
    client: Client,
}

impl LocalVisionAnalyzer {
    pub fn new(endpoint: String, model: String) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()
            .expect("Failed to create HTTP client");
        
        Self { endpoint, model, client }
    }
}

#[async_trait]
impl VisionAnalyzer for LocalVisionAnalyzer {
    async fn analyze_deals(&self, deals: Vec<Deal>) -> Result<Vec<Deal>> {
        // Similar to OpenAI but using local endpoint
        Ok(deals)
    }

    async fn analyze_image(&self, _image_url: &str, _prompt: &str) -> Result<String> {
        Ok(String::new())
    }

    async fn extract_gpu_specs(&self, _images: &[String]) -> Result<GpuSpecs> {
        Ok(GpuSpecs::default())
    }
}

/// Factory for creating vision analyzers
pub struct VisionFactory;

impl VisionFactory {
    pub fn create(config: &crate::config::VisionConfig) -> Option<Arc<dyn VisionAnalyzer>> {
        // Try OpenAI first
        if let Some(api_key) = &config.api_key_env {
            if std::env::var(api_key).is_ok() {
                return Some(Arc::new(OpenAIVisionAnalyzer::new(VisionConfig {
                    api_key: std::env::var(api_key).ok(),
                    model: config.model.clone(),
                    endpoint: config.endpoint.clone(),
                    max_tokens: config.max_tokens,
                    temperature: config.temperature,
                    analyze_images: config.analyze_images,
                    extract_specs: config.extract_specs,
                })));
            }
        }

        // Try local endpoint
        if let Some(endpoint) = &config.endpoint {
            return Some(Arc::new(LocalVisionAnalyzer::new(
                endpoint.clone(),
                config.model.clone(),
            )));
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gpu_specs_default() {
        let specs = GpuSpecs::default();
        assert!(specs.model.is_none());
        assert!(specs.vram_gb.is_none());
    }

    #[test]
    fn test_vision_config_default() {
        let config = VisionConfig::default();
        assert_eq!(config.model, "gpt-4-vision-preview");
        assert!(config.analyze_images);
        assert!(config.extract_specs);
    }
}
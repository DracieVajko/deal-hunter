//! AI-driven dynamic search configuration
//!
//! This module provides AI-powered automatic search configuration based on natural language prompts.
//! The AI extracts intent, determines filters, selects sites, and builds search parameters automatically.

use crate::models::*;
use crate::error::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use regex::Regex;

/// AI-generated search configuration from a natural language prompt
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSearchConfig {
    pub prompt: String,
    pub category: Category,
    pub condition: Condition,
    pub price_range: Option<PriceRange>,
    pub specs: HashMap<String, SpecFilter>,
    pub sites: Vec<String>,
    pub country: Option<String>,
    pub strategy: SearchStrategy,
    pub confidence: f32,
    pub reasoning: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceRange { 
    pub min: Option<f64>, 
    pub max: Option<f64>, 
    pub currency: String 
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecFilter { 
    pub spec_type: SpecType, 
    pub min: Option<f64>, 
    pub max: Option<f64>, 
    pub unit: String, 
    pub description: String 
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecType { 
    VramGb, TdpWatts, Horsepower, Kilowatts, EngineCc, MileageKm, 
    Year, WidthCm, HeightCm, DepthCm, WheelSizeInch, 
    ScreenSizeInch, RefreshRateHz, CpuCores, RamGb, StorageGb, Custom(String) 
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchStrategy { 
    Broad, Targeted, Comparison, DeepDive 
}

impl Default for AiSearchConfig { 
    fn default() -> Self { 
        Self { 
            prompt: String::new(), 
            category: Category::Any, 
            condition: Condition::Any, 
            price_range: None, 
            specs: HashMap::new(), 
            sites: vec!["bazos".to_string(), "bazos_cz".to_string(), "aukro".to_string(), "ebay".to_string()], 
            country: Some("EU".to_string()), 
            strategy: SearchStrategy::Targeted, 
            confidence: 0.8, 
            reasoning: "Default".to_string() 
        } 
    } 
}

/// Internal extractor that uses rule-based NLP to parse prompts into search configs
pub struct AiConfigExtractor;

impl AiConfigExtractor {
    /// Extract search configuration from a natural language prompt (public for CLI use)
    pub async fn extract_config(prompt: &str, _context: Option<&str>) -> Result<AiSearchConfig> {
        let config = Self::rule_based_extract(prompt);
        Ok(config)
    }

    fn rule_based_extract(prompt: &str) -> AiSearchConfig {
        let prompt_lower = prompt.to_lowercase();
        let mut config = AiSearchConfig::default();
        config.prompt = prompt.to_string();
        config.category = Self::detect_category(&prompt_lower);
        config.condition = Self::detect_condition(&prompt_lower);
        config.price_range = Self::extract_price_range(&prompt_lower);
        config.specs = Self::extract_specs(&prompt_lower, config.category);
        config.sites = Self::select_sites(config.category, &prompt_lower);
        config.country = Self::detect_country(&prompt_lower);
        config.strategy = Self::determine_strategy(&prompt_lower, config.specs.len());
        config.confidence = Self::calculate_confidence(&config);
        config.reasoning = Self::generate_reasoning(&config);
        config
    }

    fn detect_category(prompt: &str) -> Category {
        if prompt.contains("gpu") || prompt.contains("graphics card") || prompt.contains("rtx") || prompt.contains("gtx") || prompt.contains("radeon") || prompt.contains("video card") {
            Category::Electronics
        } else if prompt.contains("car") || prompt.contains("bmw") || prompt.contains("audi") || prompt.contains("mercedes") || prompt.contains("volkswagen") || prompt.contains("toyota") || prompt.contains("honda") || prompt.contains("ford") || prompt.contains("hp") || prompt.contains("kw") || prompt.contains("mileage") || prompt.contains("ccm") || prompt.contains("horsepower") {
            Category::Auto
        } else if prompt.contains("chair") || prompt.contains("sofa") || prompt.contains("table") || prompt.contains("desk") || prompt.contains("bed") || prompt.contains("wardrobe") || prompt.contains("width") || prompt.contains("height") || prompt.contains("depth") || prompt.contains("furniture") {
            Category::Home
        } else if prompt.contains("phone") || prompt.contains("iphone") || prompt.contains("samsung") || prompt.contains("laptop") || prompt.contains("monitor") || prompt.contains("electronics") {
            Category::Electronics
        } else {
            Category::Any
        }
    }

    fn detect_condition(prompt: &str) -> Condition {
        if prompt.contains("new") || prompt.contains("brand new") || prompt.contains("sealed") {
            Condition::New
        } else if prompt.contains("refurbished") || prompt.contains("refurb") {
            Condition::Refurbished
        } else if prompt.contains("open box") || prompt.contains("open-box") {
            Condition::OpenBox
        } else if prompt.contains("used") || prompt.contains("second hand") || prompt.contains("pre-owned") {
            Condition::Used
        } else if prompt.contains("marketplace") || prompt.contains("facebook") {
            Condition::Marketplace
        } else {
            Condition::Any
        }
    }

    fn extract_price_range(prompt: &str) -> Option<PriceRange> {
        // An explicit range wins over a bare amount ("100-250 EUR").
        if let Ok(re) = Regex::new(r"(?i)(\d+(?:[.,]\d+)?)\s*(?:-|to|až|az)\s*(\d+(?:[.,]\d+)?)\s*(?:eur|€|euro)") {
            if let Some(caps) = re.captures(prompt) {
                let min = caps.get(1).and_then(|m| m.as_str().replace(',', ".").parse().ok());
                let max = caps.get(2).and_then(|m| m.as_str().replace(',', ".").parse().ok());
                return Some(PriceRange { min, max, currency: "EUR".to_string() });
            }
        }
        // Max price patterns
        let max_patterns = [
            r"(?:under|below|max|maximum|budget)\s*(\d+(?:[.,]\d+)?)\s*(?:eur|€|euro)?",
            r"(\d+(?:[.,]\d+)?)\s*(?:eur|€|euro)",
            r"(\d+(?:[.,]\d+)?)\s*(?:usd|\$|dollar)",
        ];
        
        for pattern in &max_patterns {
            if let Ok(re) = Regex::new(pattern) {
                if let Some(caps) = re.captures(prompt) {
                    if let Some(price_str) = caps.get(1) {
                        let price = price_str.as_str().replace(',', ".").parse::<f64>().ok()?;
                        return Some(PriceRange { 
                            min: None, 
                            max: Some(price), 
                            currency: "EUR".to_string() 
                        });
                    }
                }
            }
        }
        
        // Range pattern
        if let Ok(re) = Regex::new(r"(\d+(?:[.,]\d+)?)\s*(?:-|to)\s*(\d+(?:[.,]\d+)?)\s*(?:eur|€)?") {
            if let Some(caps) = re.captures(prompt) {
                let min = caps.get(1).and_then(|m| m.as_str().replace(',', ".").parse().ok());
                let max = caps.get(2).and_then(|m| m.as_str().replace(',', ".").parse().ok());
                return Some(PriceRange { min, max, currency: "EUR".to_string() });
            }
        }
        
        None
    }

    fn extract_specs(prompt: &str, category: Category) -> HashMap<String, SpecFilter> {
        let mut specs = HashMap::new();
        
        match category {
            Category::Electronics => {
                // VRAM extraction
                if let Some(vram) = Self::extract_number(prompt, &[r"(\d+)\s*gb\s*(?:vram|vram|memory|vr)?"]) {
                    specs.insert("vram_gb".to_string(), SpecFilter { 
                        spec_type: SpecType::VramGb, 
                        min: Some(vram), 
                        max: None, 
                        unit: "GB".to_string(), 
                        description: "VRAM in GB".to_string() 
                    });
                }
                
                // TDP extraction
                if let Some(tdp) = Self::extract_number(prompt, &[r"(\d+)\s*w(?:att)?", r"(\d+)\s*t dp"]) {
                    specs.insert("tdp_watts".to_string(), SpecFilter { 
                        spec_type: SpecType::TdpWatts, 
                        max: Some(tdp), 
                        min: None, 
                        unit: "W".to_string(), 
                        description: "Power consumption in watts".to_string() 
                    });
                }
            }
            
            Category::Auto => {
                if let Some(hp) = Self::extract_number(prompt, &[r"(\d+)\s*hp", r"(\d+)\s*hk", r"(\d+)\s*km"]) {
                    specs.insert("horsepower".to_string(), SpecFilter { 
                        spec_type: SpecType::Horsepower, 
                        min: Some(hp), 
                        max: None, 
                        unit: "HP".to_string(), 
                        description: "Engine power".to_string() 
                    });
                }
            }
            
            Category::Home => {
                if let Some(w) = Self::extract_number(prompt, &[r"(\d+)\s*(?:cm|centimeter)\s*(?:wide|width|w)"]) {
                    specs.insert("width_cm".to_string(), SpecFilter { 
                        spec_type: SpecType::WidthCm, 
                        min: Some(w), 
                        max: Some(w), 
                        unit: "cm".to_string(), 
                        description: "Width".to_string() 
                    });
                }
            }
            
            _ => {}
        }
        
        specs
    }

    fn extract_number(prompt: &str, patterns: &[&str]) -> Option<f64> {
        for pattern in patterns {
            if let Ok(re) = Regex::new(pattern) {
                if let Some(caps) = re.captures(prompt) {
                    if let Some(num_str) = caps.get(1) {
                        return num_str.as_str().replace(',', ".").parse().ok();
                    }
                }
            }
        }
        None
    }

    fn select_sites(category: Category, _prompt: &str) -> Vec<String> {
        let mut sites = vec!["bazos".to_string(), "bazos_cz".to_string(), "aukro".to_string(), "ebay".to_string()];
        
        match category {
            Category::Electronics => { 
                sites.push("facebook".to_string()); 
                sites.push("alza".to_string()); 
            }
            Category::Auto => { 
                sites = vec!["bazos".to_string(), "bazos_cz".to_string(), "aukro".to_string()]; 
                sites.push("ebay".to_string()); 
            }
            Category::Home => { 
                sites.push("facebook".to_string()); 
            }
            _ => { 
                sites.push("facebook".to_string()); 
            }
        }
        
        sites.dedup(); 
        sites
    }

    fn detect_country(prompt: &str) -> Option<String> {
        // Whole words only: "under" or "video" must not be read as "DE".
        let hints: [(&str, &str); 5] = [
            ("SK", r"\b(sk|slovensko|slovakia|bratislava|kosice|košice)\b"),
            ("CZ", r"\b(cz|czech|czechia|prague|praha|brno)\b"),
            ("DE", r"\b(de|germany|deutschland|berlin|munich|münchen)\b"),
            ("US", r"\b(us|usa|america)\b"),
            ("EU", r"\b(eu|europe|europa)\b"),
        ];
        for (code, pattern) in hints {
            if let Ok(re) = Regex::new(pattern) {
                if re.is_match(prompt) {
                    return Some(code.to_string());
                }
            }
        }
        None
    }

    fn determine_strategy(prompt: &str, spec_count: usize) -> SearchStrategy {
        if prompt.contains("compare") || prompt.contains("versus") || prompt.contains("vs ") || prompt.contains("best ") {
            SearchStrategy::Comparison
        } else if spec_count >= 3 || prompt.contains("specific") || prompt.contains("exact") || prompt.contains("particular") {
            SearchStrategy::Targeted
        } else if prompt.contains("detail") || prompt.contains("deep") || prompt.contains("thorough") {
            SearchStrategy::DeepDive
        } else {
            SearchStrategy::Broad
        }
    }

    fn calculate_confidence(config: &AiSearchConfig) -> f32 {
        let mut confidence = 0.5;
        if config.price_range.is_some() { confidence += 0.15; }
        if !config.specs.is_empty() { confidence += 0.1 * config.specs.len() as f32; }
        if config.category != Category::Any { confidence += 0.1; }
        if config.condition != Condition::Any { confidence += 0.05; }
        if config.sites.len() > 2 { confidence += 0.05; }
        confidence.min(0.95)
    }

    fn generate_reasoning(config: &AiSearchConfig) -> String {
        let mut reasons = vec![];
        reasons.push(format!("Category: {} (from keywords)", config.category.as_str()));
        
        if let Some(price) = &config.price_range {
            if let Some(max) = price.max {
                reasons.push(format!("Max price: {} {}", max, price.currency));
            }
        }
        
        for (_name, spec) in &config.specs {
            if let Some(min) = spec.min {
                reasons.push(format!("{} >= {} {}", spec.description, min, spec.unit));
            }
            if let Some(max) = spec.max {
                reasons.push(format!("{} <= {} {}", spec.description, max, spec.unit));
            }
        }
        
        reasons.push(format!("Sites: {} ({})", config.sites.len(), config.sites.join(", ")));
        reasons.push(format!("Strategy: {:?}", config.strategy));
        
        format!("AI config: {}", reasons.join("; "))
    }
}

/// Broaden a query by dropping capacity/unit tokens ("RTX 3060 12GB" -> "RTX 3060").
pub fn broaden_query(prompt: &str) -> String {
    let re = Regex::new(r#"(?i)\b\d+\s*(gb|tb|w|watt|wattov|hz|inch|in)\b"#).unwrap();
    let stripped = re.replace_all(prompt, " ");
    let q = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() { prompt.trim().to_string() } else { q }
}

/// Turn a conversational prompt into a concise marketplace query
/// ("RTX 3060 12GB under 250 EUR" -> "RTX 3060 12GB").
pub fn derive_query(prompt: &str) -> String {
    let mut q = prompt.to_string();
    let patterns = [
        // wattage first ("50-100W TDP" must not leave a dangling "100-")
        r"(?i)\d+(?:[.,]\d+)?\s*(?:-\s*\d+(?:[.,]\d+)?\s*)?w(?:att|attov|atts)?\b",
        // price ranges, then single prices
        r"(?i)\d+(?:[.,]\d+)?\s*(?:-|to|až|az)\s*\d+(?:[.,]\d+)?\s*(?:eur|€|euro)",
        r"(?i)\b(?:under|below|max|maximum|up to|budget|cheaper than)\s*\d+(?:[.,]\d+)?\s*(?:eur|€|euro)?",
        r"(?i)\d+(?:[.,]\d+)?\s*(?:eur|€|euros?)\b",
        r"(?i)\b(?:for|around|about)\s*\d+(?:[.,]\d+)?\b",
        r"(?:€)",
    ];
    for pat in patterns {
        if let Ok(re) = Regex::new(pat) {
            q = re.replace_all(&q, " ").to_string();
        }
    }
    let stop = ["cheap", "cheapest", "best", "deal", "deals", "second hand", "second-hand",
        "used", "brand new", "new", "please", "looking for", "i want", "want"];
    for word in stop {
        if let Ok(re) = Regex::new(&format!(r"(?i)\b{}\b", regex::escape(word))) {
            q = re.replace_all(&q, " ").to_string();
        }
    }
    // Requirement clauses ("with at least 8GB VRAM", "must have ...") add words
    // that marketplaces treat as mandatory keywords - drop them.
    for pat in [r"(?i)\s+(?:with|must|should|at least|that has)\b.*$",
                r"(?i)\s+for\s+(?:ai|gaming|work|home|office)\b.*$"] {
        if let Ok(re) = Regex::new(pat) {
            q = re.replace(&q, "").to_string();
        }
    }

    // Collapse punctuation left behind by removed phrases: "a, , b" -> "a, b".
    let mut q = q.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Ok(re) = Regex::new(r"\s*,\s*(?:,\s*)+") { q = re.replace_all(&q, ", ").to_string(); }
    if let Ok(re) = Regex::new(r"^(?:[\s,.;:-]+)|(?:[\s,.;:-]+)$") { q = re.replace_all(&q, "").to_string(); }
    let q = q.split_whitespace().collect::<Vec<_>>().join(" ");
    if q.is_empty() { prompt.trim().to_string() } else { q }
}

/// Convert AI config to SearchFilters
impl From<AiSearchConfig> for SearchFilters {
    fn from(config: AiSearchConfig) -> Self {
        let mut filters = SearchFilters::default();
        filters.category = Some(config.category);
        filters.condition = Some(config.condition);
        
        if let Some(price) = config.price_range {
            filters.max_price = price.max.map(rust_decimal::Decimal::from_f64_retain).flatten();
            filters.min_price = price.min.map(rust_decimal::Decimal::from_f64_retain).flatten();
        }
        
        for (name, spec) in config.specs {
            match spec.spec_type {
                SpecType::VramGb => { 
                    filters.min_vram_gb = spec.min.map(|v| v as u32); 
                    // Note: SearchFilters only has min_vram_gb, not max_vram_gb
                }
                SpecType::TdpWatts => { 
                    filters.max_tdp_watts = spec.max.map(|v| v as u32); 
                    filters.min_tdp_watts = spec.min.map(|v| v as u32); 
                }
                _ => { 
                    if let Some(min) = spec.min { 
                        filters.extra.insert(format!("{}_min", name), min.to_string()); 
                    } 
                    if let Some(max) = spec.max { 
                        filters.extra.insert(format!("{}_max", name), max.to_string()); 
                    } 
                }
            }
        }
        
        filters.country = config.country;
        filters.sites = Some(config.sites);
        filters
    }
}

/// Run an AI-driven search from a natural language prompt
pub async fn run_ai_search(
    prompt: &str, 
    config: &crate::config::AppConfig, 
    storage: std::sync::Arc<crate::storage::StorageManager>, 
    browser_manager: std::sync::Arc<crate::browser::BrowserManager>, 
    vision_analyzer: Option<std::sync::Arc<dyn crate::vision::VisionAnalyzer>>
) -> Result<String> {
    // Extract AI configuration from prompt
    let ai_config = AiConfigExtractor::extract_config(prompt, None).await?;
    
    // Convert to search filters
    let filters: SearchFilters = ai_config.clone().into();
    
    // Build search request
    let request = SearchRequest {
        prompt: prompt.to_string(),
        filters,
        sites: None,
        max_sites: None,
        country: None,
        use_vision: true,
        vision_model: None,
    };
    
    // Execute search
    let search_service = crate::search::SearchService::new(
        config.clone(), 
        storage, 
        browser_manager, 
        vision_analyzer
    );
    
    let response = search_service.run_search(request).await?;
    
    // Format output for chat display
    let mut output = String::new();
    output.push_str(&format!("🤖 **AI Search: \"{}\"**\n\n", prompt));
    output.push_str(&format!("🧠 **AI Config:** {}\n\n", ai_config.reasoning));
    output.push_str(&format!("📊 **Results:** {} deals found in {}ms\n\n", response.deals.len(), response.duration_ms));
    
    if response.deals.is_empty() {
        output.push_str("❌ No deals found matching criteria.\n");
        if let Some(report) = &response.report_path {
            output.push_str(&format!("📄 Report saved to: {}\n", report));
        }
    } else {
        output.push_str("## 🏆 Top Deals:\n\n");
        
        for (i, deal) in response.deals.iter().take(10).enumerate() {
            output.push_str(&format!("### {}. **{}**\n", i + 1, deal.title));
            output.push_str(&format!("💰 **{:.2} {}** (≈ {:.2} EUR)\n", deal.price, deal.currency, deal.price_eur));
            output.push_str(&format!("🏪 **{}** | 📍 {} | 🏷️ {}\n", deal.site_name, deal.location.as_deref().unwrap_or("N/A"), deal.condition.as_str()));
            
            if let Some(vram) = deal.vram_gb {
                output.push_str(&format!("🎮 **VRAM:** {} GB\n", vram));
            }
            if let Some(tdp) = deal.tdp_watts {
                output.push_str(&format!("⚡ **TDP:** {} W\n", tdp));
            }
            if !deal.video_outputs.is_empty() {
                output.push_str(&format!("🔌 **Outputs:** {}\n", deal.video_outputs.join(", ")));
            }
            
            output.push_str(&format!("🔗 [View Listing]({})\n\n", deal.url));
        }
        
        if let Some(report) = &response.report_path {
            output.push_str(&format!("📄 Full report: {}\n", report));
        }
        if let Some(json) = &response.json_path {
            output.push_str(&format!("💾 JSON data: {}\n", json));
        }
    }
    
    Ok(output)
}
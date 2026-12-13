//! Core data models for Deal Hunter

use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};
use uuid::Uuid;
use rust_decimal::Decimal;
use std::collections::HashMap;

/// Unique identifier for a deal
pub type DealId = Uuid;

/// Condition of an item
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Condition {
    New,
    Used,
    Refurbished,
    OpenBox,
    Marketplace,
    Any,
}

impl Condition {
    pub fn as_str(&self) -> &'static str {
        match self {
            Condition::New => "new",
            Condition::Used => "used",
            Condition::Refurbished => "refurbished",
            Condition::OpenBox => "open_box",
            Condition::Marketplace => "marketplace",
            Condition::Any => "any",
        }
    }
}

impl Default for Condition {
    fn default() -> Self {
        Condition::Any
    }
}

impl std::str::FromStr for Condition {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "new" => Ok(Condition::New),
            "used" => Ok(Condition::Used),
            "refurbished" => Ok(Condition::Refurbished),
            "open_box" | "open-box" => Ok(Condition::OpenBox),
            "marketplace" => Ok(Condition::Marketplace),
            "any" => Ok(Condition::Any),
            _ => Err(format!("Unknown condition: {}", s)),
        }
    }
}

/// Product category
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Electronics,
    Appliances,
    Auto,
    Home,
    Hobby,
    General,
    Any,
}

impl Category {
    pub fn as_str(&self) -> &'static str {
        match self {
            Category::Electronics => "electronics",
            Category::Appliances => "appliances",
            Category::Auto => "auto",
            Category::Home => "home",
            Category::Hobby => "hobby",
            Category::General => "general",
            Category::Any => "any",
        }
    }
}

impl Default for Category {
    fn default() -> Self {
        Category::Any
    }
}

impl std::str::FromStr for Category {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "electronics" => Ok(Category::Electronics),
            "appliances" => Ok(Category::Appliances),
            "auto" => Ok(Category::Auto),
            "home" => Ok(Category::Home),
            "hobby" => Ok(Category::Hobby),
            "general" => Ok(Category::General),
            "any" => Ok(Category::Any),
            _ => Err(format!("Unknown category: {}", s)),
        }
    }
}

/// Seller type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SellerType {
    Retailer,
    Marketplace,
    Classifieds,
    Auction,
    Private,
}

impl SellerType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SellerType::Retailer => "retailer",
            SellerType::Marketplace => "marketplace",
            SellerType::Classifieds => "classifieds",
            SellerType::Auction => "auction",
            SellerType::Private => "private",
        }
    }
}

/// Shipping type
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShippingType {
    Free,
    Paid,
    Unknown,
}

/// Sort order for results
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    Relevance,
    PriceAsc,
    PriceDesc,
    Newest,
}

impl std::str::FromStr for SortOrder {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "relevance" => Ok(SortOrder::Relevance),
            "price_asc" | "priceasc" => Ok(SortOrder::PriceAsc),
            "price_desc" | "pricedesc" => Ok(SortOrder::PriceDesc),
            "newest" => Ok(SortOrder::Newest),
            _ => Err(format!("Unknown sort order: {}", s)),
        }
    }
}

/// A deal listing from a marketplace
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Deal {
    pub id: DealId,
    pub url: String,
    pub title: String,
    pub description: Option<String>,
    pub price: Decimal,
    pub currency: String,
    pub price_eur: Decimal,
    pub shipping_cost_eur: Option<Decimal>,
    pub shipping_type: ShippingType,
    pub condition: Condition,
    pub category: Category,
    pub seller_type: Option<SellerType>,
    pub location: Option<String>,
    pub site_name: String,
    pub site_url: String,
    pub images: Vec<String>,
    pub metadata: HashMap<String, serde_json::Value>,
    pub found_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub relevance_score: Option<f32>,
    pub vram_gb: Option<u32>,
    pub tdp_watts: Option<u32>,
    pub video_outputs: Vec<String>,
}

impl Deal {
    pub fn new(
        url: String,
        title: String,
        price_eur: f64,
        currency: String,
        site_name: String,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            url,
            title,
            description: None,
            price: Decimal::from_f64_retain(price_eur).unwrap_or_default(),
            currency,
            price_eur: Decimal::from_f64_retain(price_eur).unwrap_or_default(),
            shipping_cost_eur: None,
            shipping_type: ShippingType::Unknown,
            condition: Condition::Any,
            category: Category::Any,
            seller_type: None,
            location: None,
            site_name: site_name.clone(),
            site_url: String::new(),
            images: Vec::new(),
            metadata: HashMap::new(),
            found_at: Utc::now(),
            expires_at: None,
            relevance_score: None,
            vram_gb: None,
            tdp_watts: None,
            video_outputs: Vec::new(),
        }
    }

    pub fn effective_price_eur(&self) -> Decimal {
        self.price_eur + self.shipping_cost_eur.unwrap_or(Decimal::ZERO)
    }

    pub fn matches_gpu_criteria(&self, min_vram: u32, max_tdp: u32, min_tdp: u32) -> bool {
        if let Some(vram) = self.vram_gb {
            if vram < min_vram {
                return false;
            }
        } else {
            // If VRAM not specified, try to extract from title
            if !self.title.to_lowercase().contains(&format!("{}gb", min_vram))
                && !self.title.to_lowercase().contains(&format!("{} gb", min_vram)) {
                return false;
            }
        }

        if let Some(tdp) = self.tdp_watts {
            if tdp > max_tdp || tdp < min_tdp {
                return false;
            }
        }

        // Must have video outputs for gaming
        if self.video_outputs.is_empty() {
            // Check title for common video output keywords
            let title_lower = self.title.to_lowercase();
            if !title_lower.contains("hdmi")
                && !title_lower.contains("displayport")
                && !title_lower.contains("dp ")
                && !title_lower.contains("dvi")
                && !title_lower.contains("vga") {
                return false;
            }
        }

        true
    }
}

/// Search filters
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchFilters {
    pub min_price: Option<Decimal>,
    pub max_price: Option<Decimal>,
    pub condition: Option<Condition>,
    pub category: Option<Category>,
    pub brand: Option<String>,
    pub location: Option<String>,
    pub shipping: Option<ShippingType>,
    pub seller_type: Option<SellerType>,
    pub sort: Option<SortOrder>,
    pub extra: HashMap<String, String>,
    pub min_vram_gb: Option<u32>,
    pub max_tdp_watts: Option<u32>,
    pub min_tdp_watts: Option<u32>,
    pub require_video_output: bool,
    pub sites: Option<Vec<String>>,
    pub country: Option<String>,
    pub max_sites: Option<usize>,
    pub use_vision: bool,
    pub vision_model: Option<String>,
}

impl SearchFilters {
    pub fn is_empty(&self) -> bool {
        self.min_price.is_none()
            && self.max_price.is_none()
            && self.condition.is_none()
            && self.category.is_none()
            && self.brand.is_none()
            && self.location.is_none()
            && self.shipping.is_none()
            && self.seller_type.is_none()
            && self.sort.is_none()
            && self.extra.is_empty()
            && self.min_vram_gb.is_none()
            && self.max_tdp_watts.is_none()
            && self.min_tdp_watts.is_none()
            && !self.require_video_output
    }

    pub fn as_dict(&self) -> HashMap<String, String> {
        let mut dict = HashMap::new();
        if let Some(v) = &self.min_price {
            dict.insert("min_price".to_string(), v.to_string());
        }
        if let Some(v) = &self.max_price {
            dict.insert("max_price".to_string(), v.to_string());
        }
        if let Some(v) = &self.condition {
            dict.insert("condition".to_string(), v.as_str().to_string());
        }
        if let Some(v) = &self.category {
            dict.insert("category".to_string(), v.as_str().to_string());
        }
        if let Some(v) = &self.brand {
            dict.insert("brand".to_string(), v.clone());
        }
        if let Some(v) = &self.location {
            dict.insert("location".to_string(), v.clone());
        }
        if let Some(v) = &self.shipping {
            dict.insert("shipping".to_string(), format!("{:?}", v).to_lowercase());
        }
        if let Some(v) = &self.seller_type {
            dict.insert("seller_type".to_string(), v.as_str().to_string());
        }
        if let Some(v) = &self.sort {
            dict.insert("sort".to_string(), format!("{:?}", v).to_lowercase());
        }
        if let Some(v) = &self.min_vram_gb {
            dict.insert("min_vram_gb".to_string(), v.to_string());
        }
        if let Some(v) = &self.max_tdp_watts {
            dict.insert("max_tdp_watts".to_string(), v.to_string());
        }
        if let Some(v) = &self.min_tdp_watts {
            dict.insert("min_tdp_watts".to_string(), v.to_string());
        }
        dict.insert("require_video_output".to_string(), self.require_video_output.to_string());
        dict.extend(self.extra.clone());
        dict
    }
}

/// Search result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub deals: Vec<Deal>,
    pub total_found: usize,
    pub sites_searched: Vec<String>,
    pub search_duration_ms: u64,
    pub timestamp: DateTime<Utc>,
    pub query: String,
    pub filters: SearchFilters,
}

/// Site configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SiteConfig {
    pub name: String,
    pub base_url: String,
    pub enabled: bool,
    pub adapter_class: String,
    pub categories: Vec<Category>,
    pub conditions: Vec<Condition>,
    pub country: String,
    pub currency: String,
    pub requires_login: bool,
    pub login_url: Option<String>,
    pub search_path: Option<String>,
    pub selectors: Option<SiteSelectors>,
    pub rate_limit_ms: Option<u64>,
    pub max_pages: Option<u32>,
}

/// CSS selectors for a site
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SiteSelectors {
    pub listing_container: String,
    pub title: String,
    pub price: String,
    pub url: String,
    pub image: Option<String>,
    pub condition: Option<String>,
    pub location: Option<String>,
    pub next_page: Option<String>,
}

/// Adapter trait for marketplace-specific scraping
#[async_trait::async_trait]
pub trait MarketplaceAdapter: Send + Sync {
    fn name(&self) -> &str;
    fn base_url(&self) -> &str;
    fn supports_condition(&self, condition: Condition) -> bool;
    fn supports_category(&self, category: Category) -> bool;
    fn requires_login(&self) -> bool;

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> crate::error::Result<Vec<Deal>>;

    async fn extract_deal_details(
        &self,
        browser: &dyn BrowserSession,
        deal: &mut Deal,
    ) -> crate::error::Result<()>;

    async fn handle_anti_bot(&self, browser: &dyn BrowserSession) -> crate::error::Result<bool>;
}

/// Browser session abstraction
#[async_trait::async_trait]
pub trait BrowserSession: Send + Sync {
    async fn goto(&self, url: &str) -> crate::error::Result<()>;
    async fn wait_for_selector(&self, selector: &str, timeout_ms: u64) -> crate::error::Result<()>;
    async fn query_selector_all(&self, selector: &str) -> crate::error::Result<Vec<ElementHandle>>;
    async fn query_selector(&self, selector: &str) -> crate::error::Result<Option<ElementHandle>>;
    async fn get_text(&self, element: &ElementHandle) -> crate::error::Result<String>;
    async fn get_attribute(&self, element: &ElementHandle, attr: &str) -> crate::error::Result<Option<String>>;
    async fn click(&self, element: &ElementHandle) -> crate::error::Result<()>;
    async fn type_text(&self, selector: &str, text: &str) -> crate::error::Result<()>;
    async fn evaluate(&self, script: &str) -> crate::error::Result<serde_json::Value>;
    async fn screenshot(&self, path: &str) -> crate::error::Result<()>;
    async fn close(&self) -> crate::error::Result<()>;
}

/// Element handle for browser interaction
#[derive(Debug, Clone)]
pub struct ElementHandle {
    pub id: String,
    pub selector: String,
}

/// Search request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchRequest {
    pub prompt: String,
    pub filters: SearchFilters,
    pub sites: Option<Vec<String>>,
    pub max_sites: Option<usize>,
    pub country: Option<String>,
    pub use_vision: bool,
    pub vision_model: Option<String>,
}

/// Search response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub deals: Vec<Deal>,
    pub report_path: Option<String>,
    pub json_path: Option<String>,
    pub sites_searched: Vec<String>,
    pub duration_ms: u64,
    pub timestamp: DateTime<Utc>,
}

/// Scheduled job
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledJob {
    pub id: String,
    pub prompt: String,
    pub filters: SearchFilters,
    pub schedule: ScheduleConfig,
    pub enabled: bool,
    pub next_run: DateTime<Utc>,
    pub last_run: Option<DateTime<Utc>>,
    pub run_count: u32,
    pub max_runs: Option<u32>,
    pub priority: JobPriority,
}

/// Schedule configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ScheduleConfig {
    Once { at: DateTime<Utc> },
    Interval { hours: u32 },
    Daily { at: String }, // HH:MM format
    Cron { expression: String },
}

impl Default for ScheduleConfig {
    fn default() -> Self {
        ScheduleConfig::Once { at: Utc::now() }
    }
}

/// Job priority
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobPriority {
    Normal,
    High,
    Critical,
}

impl std::str::FromStr for JobPriority {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "normal" => Ok(JobPriority::Normal),
            "high" => Ok(JobPriority::High),
            "critical" => Ok(JobPriority::Critical),
            _ => Err(format!("Unknown job priority: {}", s)),
        }
    }
}

/// Watchlist item
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchlistItem {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub target_price_eur: Option<Decimal>,
    pub condition: Condition,
    pub category: Category,
    pub added_at: DateTime<Utc>,
    pub last_checked: Option<DateTime<Utc>>,
    pub current_price: Option<Decimal>,
    pub price_history: Vec<PricePoint>,
}

/// Price point in history
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub price_eur: Decimal,
    pub timestamp: DateTime<Utc>,
    pub source: String,
}

/// Alert rule
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertRule {
    pub id: Uuid,
    pub url: String,
    pub title: String,
    pub target_price_eur: Decimal,
    pub condition: Condition,
    pub channels: Vec<String>,
    pub cooldown_minutes: u32,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    pub last_triggered: Option<DateTime<Utc>>,
}

/// Price alert
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceAlert {
    pub id: Uuid,
    pub rule_id: Uuid,
    pub deal_id: DealId,
    pub current_price_eur: Decimal,
    pub target_price_eur: Decimal,
    pub drop_percentage: f32,
    pub triggered_at: DateTime<Utc>,
    pub message: String,
}
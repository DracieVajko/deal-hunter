//! Marketplace adapters for different sites

use async_trait::async_trait;
use scraper::{Html, Selector};
use crate::models::{Deal, SearchFilters, Condition, Category, MarketplaceAdapter, BrowserSession, ShippingType, SiteConfig};
use crate::browser::BrowserManager;
use crate::error::Result;
use std::sync::Arc;
use url::Url;
use regex::Regex;
use rust_decimal::Decimal;
use chrono::Utc;
use std::collections::HashMap;
use urlencoding;

/// Registry of all adapters
pub struct AdapterRegistry;

impl AdapterRegistry {
    pub fn get_adapter(site_config: &SiteConfig, browser_manager: Arc<BrowserManager>) -> Box<dyn MarketplaceAdapter> {
        match site_config.adapter_class.as_str() {
            "bazos" => Box::new(BazosAdapter::new(site_config.clone(), browser_manager)),
            "aukro" => Box::new(AukroAdapter::new(site_config.clone(), browser_manager)),
            "ebay" => Box::new(EbayAdapter::new(site_config.clone(), browser_manager)),
            "facebook" => Box::new(FacebookAdapter::new(site_config.clone(), browser_manager)),
            "alza" => Box::new(AlzaAdapter::new(site_config.clone(), browser_manager)),
            "amazon" => Box::new(AmazonAdapter::new(site_config.clone(), browser_manager)),
            _ => Box::new(GenericAdapter::new(site_config.clone(), browser_manager)),
        }
    }
}

/// Base adapter with common functionality

/// Join a base URL and a path with exactly one slash between them.
fn join_url(base: &str, path: &str) -> String {
    format!("{}/{}", base.trim_end_matches('/'), path.trim_start_matches('/'))
}

pub struct BaseAdapter {
    site_config: SiteConfig,
    browser_manager: Arc<BrowserManager>,
    listing_selector: Selector,
    listing_selector_str: String,
    title_selector: Selector,
    price_selector: Selector,
    url_selector: Selector,
    image_selector: Option<Selector>,
    next_page_selector: Option<Selector>,
    next_page_selector_str: Option<String>,
}

impl BaseAdapter {
    fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let selectors = site_config.selectors.clone().unwrap_or_default();
        
        let listing_selector_str = selectors.listing_container.clone();
        let next_page_selector_str = selectors.next_page.clone();
        
        Self {
            listing_selector: Selector::parse(&selectors.listing_container).unwrap_or(Selector::parse(".listing, .item, .product, article, .ad").unwrap()),
            listing_selector_str,
            title_selector: Selector::parse(&selectors.title).unwrap_or(Selector::parse("h2, h3, .title, .name, a").unwrap()),
            price_selector: Selector::parse(&selectors.price).unwrap_or(Selector::parse(".price, .cost, [class*='price']").unwrap()),
            url_selector: Selector::parse(&selectors.url).unwrap_or(Selector::parse("a").unwrap()),
            image_selector: selectors.image.map(|s| Selector::parse(&s).unwrap()),
            next_page_selector: selectors.next_page.map(|s| Selector::parse(&s).unwrap()),
            next_page_selector_str,
            site_config,
            browser_manager,
        }
    }

    fn extract_price(&self, text: &str) -> Option<Decimal> {
        // Extract price from text like "150 €", "7 990 Kč", "1.299,00 €", "150,00 €"
        let mut t = text.replace([' ', '\u{00A0}', '\u{202F}'], "");
        t.retain(|c| c.is_ascii_digit() || c == ',' || c == '.');
        if t.is_empty() {
            return None;
        }
        if t.contains(',') && t.contains('.') {
            if t.rfind(',') > t.rfind('.') {
                t = t.replace('.', "").replace(',', ".");
            } else {
                t = t.replace(',', "");
            }
        } else if t.contains(',') {
            let decimals = t.rsplit(',').next().map(|p| p.len()).unwrap_or(0);
            if decimals <= 2 && decimals > 0 {
                t = t.replace(',', ".");
            } else {
                t = t.replace(',', "");
            }
        } else if t.matches('.').count() > 1 {
            t = t.replace('.', "");
        }
        t.parse().ok()
    }

    fn extract_eur_price(&self, text: &str, currency: &str) -> Decimal {
        let price = self.extract_price(text).unwrap_or(Decimal::ZERO);
        
        // Convert to EUR if needed (simplified - real implementation would use exchange rates)
        match currency {
            "CZK" => price / Decimal::from(25), // Approximate
            "USD" => price / Decimal::from_str_exact("1.08").unwrap_or(Decimal::ONE),
            _ => price,
        }
    }

    fn extract_vram(&self, title: &str) -> Option<u32> {
        let t = title.to_lowercase();

        // 1) Explicit GPU-memory markers always win ("12GB GDDR6", "8 GB VRAM").
        if let Ok(re) = Regex::new(r"(?i)(\d+)\s*gb\s*(?:gddr\d?|vram|graphics memory|grafickej? pam[äa]ti)") {
            if let Some(cap) = re.captures(&t) {
                return cap.get(1)?.as_str().parse().ok();
            }
        }

        // 2) Generic "N GB" is only trusted on GPU-looking titles with no
        //    system-memory/storage context, and only for plausible VRAM sizes.
        let looks_gpu = ["rtx", "gtx", "rx ", "radeon", "geforce", "quadro", "arc a", "gpu", "grafick"]
            .iter().any(|k| t.contains(k));
        if !looks_gpu {
            return None;
        }
        let has_system_context = Regex::new(r"(?i)\b(ram|ddr[45]|ssd|hdd|nvme|riser|kabel|cable|halter|holder|adapter|notebook|laptop)\b")
            .map(|re| re.is_match(&t)).unwrap_or(false);
        if has_system_context {
            return None;
        }
        let plausible = [2u32, 3, 4, 6, 8, 10, 11, 12, 16, 20, 24, 32, 48];
        let re = Regex::new(r"(?i)(\d+)\s*gb").ok()?;
        re.captures_iter(&t)
            .filter_map(|cap| cap.get(1)?.as_str().parse::<u32>().ok())
            .filter(|v| plausible.contains(v))
            .max()
    }

    fn extract_tdp(&self, title: &str) -> Option<u32> {
        let re = Regex::new(r"(?i)(\d+)\s*w(?:att)?").ok()?;
        re.captures_iter(title)
            .filter_map(|cap| cap.get(1)?.as_str().parse().ok())
            .max()
    }

    fn extract_video_outputs(&self, title: &str, description: &Option<String>) -> Vec<String> {
        let mut outputs = Vec::new();
        let text = format!("{} {}", title, description.as_deref().unwrap_or("")).to_lowercase();
        
        if text.contains("hdmi") { outputs.push("HDMI".to_string()); }
        if text.contains("displayport") || text.contains(" dp ") { outputs.push("DisplayPort".to_string()); }
        if text.contains("dvi") { outputs.push("DVI".to_string()); }
        if text.contains("vga") { outputs.push("VGA".to_string()); }
        if text.contains("usb-c") || text.contains("usb c") { outputs.push("USB-C".to_string()); }
        
        outputs
    }

    fn parse_listings(&self, html: &str, base_url: &str) -> Result<Vec<Deal>> {
        let document = Html::parse_document(html);
        let mut deals = Vec::new();

        for element in document.select(&self.listing_selector) {
            if let Some(deal) = self.parse_listing(element, base_url) {
                deals.push(deal);
            }
        }

        Ok(deals)
    }

    fn parse_listing<'a>(&self, element: scraper::ElementRef<'a>, base_url: &str) -> Option<Deal> {
        let title = element.select(&self.title_selector).next()?.text().collect::<String>().trim().to_string();
        if title.is_empty() {
            return None;
        }

        let price_text = element.select(&self.price_selector).next()
            .map(|e| e.text().collect::<String>())
            .unwrap_or_default();
        // Skip listings without a numeric price ("Dohodou" / "V texte"): price can't be compared.
        if !price_text.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        let price_eur = self.extract_eur_price(&price_text, &self.site_config.currency);

        let location = self.site_config.selectors.as_ref()
            .and_then(|s| s.location.as_ref())
            .and_then(|sel| scraper::Selector::parse(sel).ok())
            .and_then(|sel| element.select(&sel).next())
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty());

        let url_element = element.select(&self.url_selector).next()?;
        let href = url_element.value().attr("href")?;
        let url = Url::parse(base_url).ok()?.join(href).ok()?.to_string();

        let image = self.image_selector.as_ref().and_then(|sel| {
            element.select(sel).next().and_then(|img| img.value().attr("src")).map(|s| s.to_string())
        });

        let description = element.text().collect::<String>();
        let description_opt = if description.len() > title.len() + 10 {
            Some(description)
        } else {
            None
        };

        let vram_gb = self.extract_vram(&title);
        let tdp_watts = self.extract_tdp(&title);
        let video_outputs = self.extract_video_outputs(&title, &description_opt);

        Some(Deal {
            id: uuid::Uuid::new_v4(),
            url,
            title,
            description: description_opt,
            price: price_eur,
            currency: self.site_config.currency.clone(),
            price_eur,
            shipping_cost_eur: None,
            shipping_type: ShippingType::Unknown,
            condition: self.site_config.conditions.first().copied().unwrap_or(Condition::Any),
            category: self.site_config.categories.first().copied().unwrap_or(Category::Any),
            seller_type: None,
            location,
            site_name: self.site_config.name.clone(),
            site_url: self.site_config.base_url.clone(),
            images: image.into_iter().collect(),
            metadata: HashMap::new(),
            found_at: Utc::now(),
            expires_at: None,
            relevance_score: None,
            vram_gb,
            tdp_watts,
            video_outputs,
        })
    }
}

/// Bazos.sk / Bazos.cz adapter
pub struct BazosAdapter {
    base: BaseAdapter,
}

impl BazosAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: ".inzeraty.inzeratyflex".to_string(),
                title: "h2.nadpis a".to_string(),
                price: ".inzeratycena".to_string(),
                url: "h2.nadpis a".to_string(),
                image: Some(".obrazek img, img".to_string()),
                condition: None,
                location: Some(".inzeratylok".to_string()),
                next_page: Some(".strankovani a:last-child".to_string()),
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for BazosAdapter {
    fn name(&self) -> &str { "bazos" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { matches!(condition, Condition::Used | Condition::Any) }
    fn supports_category(&self, _category: Category) -> bool { true }
    fn requires_login(&self) -> bool { false }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let mut all_deals = Vec::new();
        let max_pages = self.base.site_config.max_pages.unwrap_or(3);
        
        for page in 1..=max_pages {
            let search_url = format!(
                "{}?hledat={}&rubrika={}&cenaod={}&cenado={}&kitx={}",
                join_url(&self.base.site_config.base_url, "search.php"),
                urlencoding::encode(query),
                filters.category.map(|c| c.as_str()).unwrap_or(""),
                filters.min_price.map(|p| p.to_string()).unwrap_or_default(),
                filters.max_price.map(|p| p.to_string()).unwrap_or_default(),
                page
            );

            browser.goto(&search_url).await?;
            browser.wait_for_selector(&self.base.listing_selector_str, 10000).await?;

            let html = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();

            let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
            
            // Apply filters
            deals.retain(|d| {
                if let Some(max_p) = filters.max_price {
                    if d.price_eur > max_p { return false; }
                }
                if let Some(min_vram) = filters.min_vram_gb {
                    if d.vram_gb.unwrap_or(0) < min_vram { return false; }
                }
                if filters.require_video_output && d.video_outputs.is_empty() {
                    // Check title for video outputs
                    let title_lower = d.title.to_lowercase();
                    if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                        && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                        return false;
                    }
                }
                true
            });

            all_deals.extend(deals);
            
            if all_deals.len() >= max_results {
                break;
            }

            // Check for next page
            let selector_str = self.base.next_page_selector_str.as_ref().unwrap();
            let has_next = browser.query_selector(selector_str).await?.is_some();
            if !has_next { break; }
        }

        all_deals.truncate(max_results);
        Ok(all_deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector(".popis, .description", 5000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        // Extract description
        if let Some(desc_elem) = document.select(&Selector::parse(".popis, .description, .text").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        // Extract location
        if let Some(loc_elem) = document.select(&Selector::parse(".lokace, .mesto, .location").unwrap()).next() {
            deal.location = Some(loc_elem.text().collect::<String>().trim().to_string());
        }

        // Extract images
        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, _browser: &dyn BrowserSession) -> Result<bool> {
        Ok(false) // Bazos doesn't have strong anti-bot
    }
}

/// Aukro.cz adapter
pub struct AukroAdapter {
    base: BaseAdapter,
}

impl AukroAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: ".item, .product-item, [data-testid='item']".to_string(),
                title: "h3, .title, .name, a".to_string(),
                price: ".price, .amount, [class*='price']".to_string(),
                url: "a".to_string(),
                image: Some("img".to_string()),
                condition: Some(".condition, .state".to_string()),
                location: Some(".location, .city".to_string()),
                next_page: Some(".pagination a:last-child, a[rel='next']".to_string()),
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for AukroAdapter {
    fn name(&self) -> &str { "aukro" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        matches!(condition, Condition::New | Condition::Used | Condition::Refurbished | Condition::OpenBox | Condition::Any) 
    }
    fn supports_category(&self, _category: Category) -> bool { true }
    fn requires_login(&self) -> bool { false }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let mut all_deals = Vec::new();
        let max_pages = self.base.site_config.max_pages.unwrap_or(3);
        
        for page in 1..=max_pages {
            let search_url = format!(
                "{}?query={}&page={}",
                join_url(&self.base.site_config.base_url, "search"),
                urlencoding::encode(query),
                page
            );

            browser.goto(&search_url).await?;
            browser.wait_for_selector(&self.base.listing_selector_str, 10000).await?;

            let html = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();

            let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
            
            deals.retain(|d| {
                if let Some(max_p) = filters.max_price {
                    if d.price_eur > max_p { return false; }
                }
                if let Some(min_vram) = filters.min_vram_gb {
                    if d.vram_gb.unwrap_or(0) < min_vram { return false; }
                }
                if filters.require_video_output && d.video_outputs.is_empty() {
                    let title_lower = d.title.to_lowercase();
                    if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                        && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                        return false;
                    }
                }
                true
            });

            all_deals.extend(deals);
            
            if all_deals.len() >= max_results { break; }
            
            let selector_str = self.base.next_page_selector_str.as_ref().unwrap();
            let has_next = browser.query_selector(selector_str).await?.is_some();
            if !has_next { break; }
        }

        all_deals.truncate(max_results);
        Ok(all_deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector(".description, .detail", 5000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse(".description, .detail, .text").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(loc_elem) = document.select(&Selector::parse(".location, .city, .seller-location").unwrap()).next() {
            deal.location = Some(loc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, _browser: &dyn BrowserSession) -> Result<bool> {
        Ok(false)
    }
}

/// eBay.de adapter
pub struct EbayAdapter {
    base: BaseAdapter,
}

impl EbayAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: ".s-item, .li, [data-view='mi:1686|iid:1']".to_string(),
                title: ".s-item__title, h3, .it-ttl".to_string(),
                price: ".s-item__price, .x-price-primary, #prcIsum".to_string(),
                url: ".s-item__link, a".to_string(),
                image: Some(".s-item__image-wrapper img, #icImg".to_string()),
                condition: Some(".SECONDARY_INFO, .u-flL.vi-cond".to_string()),
                location: Some(".s-item__location, .itemLocation".to_string()),
                next_page: Some(".pagination__next, a[aria-label='Next']".to_string()),
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for EbayAdapter {
    fn name(&self) -> &str { "ebay" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        matches!(condition, Condition::New | Condition::Used | Condition::Refurbished | Condition::OpenBox | Condition::Any) 
    }
    fn supports_category(&self, _category: Category) -> bool { true }
    fn requires_login(&self) -> bool { true }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let mut all_deals = Vec::new();
        let max_pages = self.base.site_config.max_pages.unwrap_or(3);
        
        for page in 1..=max_pages {
            let search_url = format!(
                "{}?_nkw={}&_pgn={}&_sop={}",
                join_url(&self.base.site_config.base_url, "sch/i.html"),
                urlencoding::encode(query),
                page,
                match filters.sort {
                    Some(crate::models::SortOrder::PriceAsc) => 15,
                    Some(crate::models::SortOrder::PriceDesc) => 16,
                    Some(crate::models::SortOrder::Newest) => 10,
                    _ => 12, // Relevance
                }
            );

            browser.goto(&search_url).await?;
            browser.wait_for_selector(&self.base.listing_selector_str, 15000).await?;

            let html = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();

            let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
            
            deals.retain(|d| {
                if let Some(max_p) = filters.max_price {
                    if d.price_eur > max_p { return false; }
                }
                if let Some(min_vram) = filters.min_vram_gb {
                    if d.vram_gb.unwrap_or(0) < min_vram { return false; }
                }
                if filters.require_video_output && d.video_outputs.is_empty() {
                    let title_lower = d.title.to_lowercase();
                    if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                        && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                        return false;
                    }
                }
                true
            });

            all_deals.extend(deals);
            
            if all_deals.len() >= max_results { break; }
            
            let selector_str = self.base.next_page_selector_str.as_ref().unwrap();
            let has_next = browser.query_selector(selector_str).await?.is_some();
            if !has_next { break; }
        }

        all_deals.truncate(max_results);
        Ok(all_deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector("#desc_div, .x-item-description", 10000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse("#desc_div, .x-item-description, .description").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(loc_elem) = document.select(&Selector::parse(".itemLocation, .s-item__location").unwrap()).next() {
            deal.location = Some(loc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        // Extract shipping cost
        if let Some(ship_elem) = document.select(&Selector::parse(".shipping-cost, .sh-cst, #fshippingCost").unwrap()).next() {
            let ship_text = ship_elem.text().collect::<String>();
            if let Some(cost) = self.base.extract_price(&ship_text) {
                deal.shipping_cost_eur = Some(cost);
                deal.shipping_type = ShippingType::Paid;
            }
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, browser: &dyn BrowserSession) -> Result<bool> {
        // Check for captcha or challenge
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        if html.contains("captcha") || html.contains("challenge") || html.contains("robot check") {
            // Try to wait and retry
            tokio::time::sleep(tokio::time::Duration::from_secs(5)).await;
            let html2 = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();
            return Ok(!html2.contains("captcha") && !html2.contains("challenge"));
        }
        Ok(false)
    }
}

/// Facebook Marketplace adapter
pub struct FacebookAdapter {
    base: BaseAdapter,
}

impl FacebookAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: "[role='feed'] > div, .x1y332i5, [data-pagelet='MarketplaceFeed'] div".to_string(),
                title: "span[dir='auto'], .x1lliihq".to_string(),
                price: ".x193iq5w".to_string(),
                url: "a[href*='/marketplace/item/']".to_string(),
                image: Some("img[src*='scontent'], img".to_string()),
                condition: None,
                location: Some(".x1lliihq, span[dir='auto']".to_string()),
                next_page: None, // Infinite scroll
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for FacebookAdapter {
    fn name(&self) -> &str { "facebook" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        matches!(condition, Condition::Used | Condition::Marketplace | Condition::Any) 
    }
    fn supports_category(&self, _category: Category) -> bool { true }
    fn requires_login(&self) -> bool { true }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let search_url = format!(
            "{}?query={}",
            join_url(&self.base.site_config.base_url, "search"),
            urlencoding::encode(query)
        );

        browser.goto(&search_url).await?;
        // Facebook requires login, wait for feed to load
        browser.wait_for_selector("[role='feed'], [data-pagelet='MarketplaceFeed']", 20000).await?;
        
        // Scroll to load more results
        for _ in 0..5 {
            browser.evaluate("window.scrollTo(0, document.body.scrollHeight)").await?;
            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
        }

        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();

        let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
        
        deals.retain(|d| {
            if let Some(max_p) = filters.max_price {
                if d.price_eur > max_p { return false; }
            }
            if let Some(min_vram) = filters.min_vram_gb {
                if d.vram_gb.unwrap_or(0) < min_vram { return false; }
            }
            if filters.require_video_output && d.video_outputs.is_empty() {
                let title_lower = d.title.to_lowercase();
                if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                    && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                    return false;
                }
            }
            true
        });

        deals.truncate(max_results);
        Ok(deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector("[data-testid='marketplace-item-description']", 10000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse("[data-testid='marketplace-item-description'], .description").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(loc_elem) = document.select(&Selector::parse("[data-testid='marketplace-item-location'], .location").unwrap()).next() {
            deal.location = Some(loc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, browser: &dyn BrowserSession) -> Result<bool> {
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        if html.contains("checkpoint") || html.contains("login") || html.contains("challenge") {
            return Ok(false); // Need manual login
        }
        Ok(false)
    }
}

/// Alza.sk adapter
pub struct AlzaAdapter {
    base: BaseAdapter,
}

impl AlzaAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: ".browsingitem, .product-item, .item".to_string(),
                title: ".name, h3 a, .title".to_string(),
                price: ".price, .c2, .price-with-vat".to_string(),
                url: "a.name, a.title, a".to_string(),
                image: Some(".image img, img".to_string()),
                condition: None,
                location: None,
                next_page: Some(".pagination a:last-child, a.next".to_string()),
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for AlzaAdapter {
    fn name(&self) -> &str { "alza" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        matches!(condition, Condition::New | Condition::OpenBox | Condition::Any) 
    }
    fn supports_category(&self, category: Category) -> bool { 
        matches!(category, Category::Electronics | Category::Appliances | Category::Any) 
    }
    fn requires_login(&self) -> bool { false }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let mut all_deals = Vec::new();
        let max_pages = self.base.site_config.max_pages.unwrap_or(3);
        
        for page in 1..=max_pages {
            let search_url = format!(
                "{}?exps={}&page={}",
                join_url(&self.base.site_config.base_url, "search.htm"),
                urlencoding::encode(query),
                page
            );

            browser.goto(&search_url).await?;
            browser.wait_for_selector(&self.base.listing_selector_str, 10000).await?;

            let html = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();

            let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
            
            deals.retain(|d| {
                if let Some(max_p) = filters.max_price {
                    if d.price_eur > max_p { return false; }
                }
                if let Some(min_vram) = filters.min_vram_gb {
                    if d.vram_gb.unwrap_or(0) < min_vram { return false; }
                }
                if filters.require_video_output && d.video_outputs.is_empty() {
                    let title_lower = d.title.to_lowercase();
                    if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                        && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                        return false;
                    }
                }
                true
            });

            all_deals.extend(deals);
            
            if all_deals.len() >= max_results { break; }
            
            let selector_str = self.base.next_page_selector_str.as_ref().unwrap();
            let has_next = browser.query_selector(selector_str).await?.is_some();
            if !has_next { break; }
        }

        all_deals.truncate(max_results);
        Ok(all_deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector(".description, .product-description", 5000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse(".description, .product-description, .details").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, _browser: &dyn BrowserSession) -> Result<bool> {
        Ok(false)
    }
}

/// Amazon.de adapter
pub struct AmazonAdapter {
    base: BaseAdapter,
}

impl AmazonAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        let mut config = site_config.clone();
        if config.selectors.is_none() {
            config.selectors = Some(crate::models::SiteSelectors {
                listing_container: "[data-component-type='s-search-result'], .s-result-item".to_string(),
                title: "h2 a span, .a-text-normal".to_string(),
                price: ".a-price-whole, .a-offscreen".to_string(),
                url: "h2 a, .a-link-normal".to_string(),
                image: Some(".s-image, img".to_string()),
                condition: None,
                location: None,
                next_page: Some(".s-pagination-next, a[aria-label='Next']".to_string()),
            });
        }
        Self { base: BaseAdapter::new(config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for AmazonAdapter {
    fn name(&self) -> &str { "amazon" }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        matches!(condition, Condition::New | Condition::Used | Condition::Refurbished | Condition::OpenBox | Condition::Any) 
    }
    fn supports_category(&self, _category: Category) -> bool { true }
    fn requires_login(&self) -> bool { false }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let mut all_deals = Vec::new();
        let max_pages = self.base.site_config.max_pages.unwrap_or(3);
        
        for page in 1..=max_pages {
            let search_url = format!(
                "{}?k={}&page={}",
                join_url(&self.base.site_config.base_url, "s"),
                urlencoding::encode(query),
                page
            );

            browser.goto(&search_url).await?;
            browser.wait_for_selector(&self.base.listing_selector_str, 15000).await?;

            let html = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();

            let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
            
            deals.retain(|d| {
                if let Some(max_p) = filters.max_price {
                    if d.price_eur > max_p { return false; }
                }
                if let Some(min_vram) = filters.min_vram_gb {
                    if d.vram_gb.unwrap_or(0) < min_vram { return false; }
                }
                if filters.require_video_output && d.video_outputs.is_empty() {
                    let title_lower = d.title.to_lowercase();
                    if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                        && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                        return false;
                    }
                }
                true
            });

            all_deals.extend(deals);
            
            if all_deals.len() >= max_results { break; }
            
            let selector_str = self.base.next_page_selector_str.as_ref().unwrap();
            let has_next = browser.query_selector(selector_str).await?.is_some();
            if !has_next { break; }
        }

        all_deals.truncate(max_results);
        Ok(all_deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        browser.wait_for_selector("#productDescription, #feature-bullets", 10000).await?;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse("#productDescription, #feature-bullets, .description").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, browser: &dyn BrowserSession) -> Result<bool> {
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        if html.contains("captcha") || html.contains("robot check") || html.contains("Enter the characters") {
            tokio::time::sleep(tokio::time::Duration::from_secs(10)).await;
            let html2 = browser.evaluate("document.documentElement.outerHTML").await?
                .as_str().unwrap_or("").to_string();
            return Ok(!html2.contains("captcha") && !html2.contains("robot check"));
        }
        Ok(false)
    }
}

/// Generic adapter for sites with standard selectors
pub struct GenericAdapter {
    base: BaseAdapter,
}

impl GenericAdapter {
    pub fn new(site_config: SiteConfig, browser_manager: Arc<BrowserManager>) -> Self {
        Self { base: BaseAdapter::new(site_config, browser_manager) }
    }
}

#[async_trait]
impl MarketplaceAdapter for GenericAdapter {
    fn name(&self) -> &str { &self.base.site_config.adapter_class }
    fn base_url(&self) -> &str { &self.base.site_config.base_url }
    fn supports_condition(&self, condition: Condition) -> bool { 
        self.base.site_config.conditions.contains(&condition) || self.base.site_config.conditions.contains(&Condition::Any)
    }
    fn supports_category(&self, category: Category) -> bool { 
        self.base.site_config.categories.contains(&category) || self.base.site_config.categories.contains(&Category::Any)
    }
    fn requires_login(&self) -> bool { self.base.site_config.requires_login }

    async fn search(
        &self,
        browser: &dyn BrowserSession,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let search_url = if let Some(path) = &self.base.site_config.search_path {
            format!("{}?q={}", join_url(&self.base.site_config.base_url, path), urlencoding::encode(query))
        } else {
            format!("{}?q={}", join_url(&self.base.site_config.base_url, ""), urlencoding::encode(query))
        };

        browser.goto(&search_url).await?;
        browser.wait_for_selector(&self.base.listing_selector_str, 10000).await?;

        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();

        let mut deals = self.base.parse_listings(&html, &self.base.site_config.base_url)?;
        
        deals.retain(|d| {
            if let Some(max_p) = filters.max_price {
                if d.price_eur > max_p { return false; }
            }
            if let Some(min_vram) = filters.min_vram_gb {
                if d.vram_gb.unwrap_or(0) < min_vram { return false; }
            }
            if filters.require_video_output && d.video_outputs.is_empty() {
                let title_lower = d.title.to_lowercase();
                if !title_lower.contains("hdmi") && !title_lower.contains("displayport") 
                    && !title_lower.contains("dvi") && !title_lower.contains("vga") {
                    return false;
                }
            }
            true
        });

        deals.truncate(max_results);
        Ok(deals)
    }

    async fn extract_deal_details(&self, browser: &dyn BrowserSession, deal: &mut Deal) -> Result<()> {
        browser.goto(&deal.url).await?;
        tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
        
        let html = browser.evaluate("document.documentElement.outerHTML").await?
            .as_str().unwrap_or("").to_string();
        
        let document = Html::parse_document(&html);
        
        if let Some(desc_elem) = document.select(&Selector::parse(".description, .details, .content, article").unwrap()).next() {
            deal.description = Some(desc_elem.text().collect::<String>().trim().to_string());
        }

        if let Some(img_sel) = &self.base.image_selector {
            deal.images = document.select(img_sel)
                .filter_map(|img| img.value().attr("src").map(|s| s.to_string()))
                .collect();
        }

        Ok(())
    }

    async fn handle_anti_bot(&self, _browser: &dyn BrowserSession) -> Result<bool> {
        Ok(false)
    }
}
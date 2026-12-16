//! Search coordination and execution

use crate::models::{*, MarketplaceAdapter};
use crate::adapters::AdapterRegistry;
use crate::browser::BrowserManager;
use crate::storage::StorageManager;
use crate::config::AppConfig;
use crate::vision::VisionAnalyzer;
use crate::error::Result;
use std::sync::Arc;
use tokio::sync::Semaphore;
use std::time::Instant;
use chrono::Utc;
use uuid::Uuid;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

pub struct SearchEngine {
    config: AppConfig,
    storage: Arc<StorageManager>,
    browser_manager: Arc<BrowserManager>,
    vision_analyzer: Option<Arc<dyn VisionAnalyzer>>,
}

impl SearchEngine {
    pub fn new(
        config: AppConfig,
        storage: Arc<StorageManager>,
        browser_manager: Arc<BrowserManager>,
        vision_analyzer: Option<Arc<dyn VisionAnalyzer>>,
    ) -> Self {
        Self {
            config,
            storage,
            browser_manager,
            vision_analyzer,
        }
    }

    pub async fn search(&self, request: SearchRequest) -> Result<SearchResponse> {
        let start_time = Instant::now();
        let run_id = format!("search_{}", Uuid::new_v4());

        // Create run record
        self.storage.create_run(&run_id, &request.prompt, 
            &request.filters.condition.map(|c| c.as_str()).unwrap_or("any"),
            &request.filters.category.map(|c| c.as_str()).unwrap_or("any")).await?;

        // Select sites to search
        let sites = self.select_sites(&request).await?;

        // Round 1: the prompt as given.
        let mut all_deals = self.search_sites(&sites, &request).await;

        // Round 2+: if too few alternatives survived, retry with a broader query
        // (capacity/wattage tokens dropped) before giving up.
        let target = self.config.search.winners_count;
        let mut round = 1u32;
        while all_deals.len() < target && round < self.config.search.max_rounds.max(1) {
            round += 1;
            let broader = crate::ai_search::broaden_query(&request.prompt);
            if broader == request.prompt {
                break;
            }
            let mut broader_request = request.clone();
            broader_request.prompt = broader;
            all_deals.extend(self.search_sites(&sites, &broader_request).await);
            all_deals.sort_by(|a, b| a.url.cmp(&b.url));
            all_deals.dedup_by(|a, b| a.url == b.url);
        }

        // Last resort: keep the requested number of alternatives by relaxing the
        // numeric filters a little and marking those deals as near misses.
        if all_deals.len() < target {
            let mut relaxed = request.filters.clone();
            if let Some(p) = relaxed.max_price {
                relaxed.max_price = Some(p * Decimal::from(5) / Decimal::from(4)); // +25%
            }
            if let Some(v) = relaxed.min_vram_gb {
                relaxed.min_vram_gb = Some(v.saturating_sub(2));
            }
            if let Some(t) = relaxed.max_tdp_watts {
                relaxed.max_tdp_watts = Some(t * 3 / 2); // +50%
            }
            let mut relaxed_request = request.clone();
            relaxed_request.filters = relaxed;
            relaxed_request.prompt = crate::ai_search::broaden_query(&request.prompt);

            let known: std::collections::HashSet<String> =
                all_deals.iter().map(|d| d.url.clone()).collect();
            for mut deal in self.search_sites(&sites, &relaxed_request).await {
                if known.contains(&deal.url) {
                    continue;
                }
                deal.metadata.insert("near_miss".to_string(), serde_json::json!(true));
                all_deals.push(deal);
            }
        }

        // Deduplicate by URL
        all_deals.sort_by(|a, b| a.url.cmp(&b.url));
        all_deals.dedup_by(|a, b| a.url == b.url);

        // Apply vision analysis if enabled
        if request.use_vision {
            if let Some(vision) = &self.vision_analyzer {
                all_deals = vision.analyze_deals(all_deals).await?;
            }
        }

        // Rank and filter
        let ranked_deals = self.rank_deals(&request, all_deals).await?;

        // Save deals
        for deal in &ranked_deals {
            self.storage.save_deal(deal, &run_id).await?;
            self.storage.record_price_sighting(deal, &run_id).await?;
        }

        // Generate reports only when the caller wants files on disk
        let (json_path, md_path) = if self.config.output.save_reports {
            let (j, m) = self.generate_reports(&run_id, &request, &ranked_deals).await?;
            (Some(j), Some(m))
        } else {
            (None, None)
        };

        // Complete run
        self.storage.complete_run(&run_id, ranked_deals.len(), ranked_deals.len(), "completed").await?;

        Ok(SearchResponse {
            deals: ranked_deals,
            report_path: md_path,
            json_path,
            sites_searched: sites.iter().map(|s| s.name.clone()).collect(),
            duration_ms: start_time.elapsed().as_millis() as u64,
            timestamp: Utc::now(),
        })
    }

    /// Run every site concurrently and collect the deals that came back.
    async fn search_sites(&self, sites: &[SiteConfig], request: &SearchRequest) -> Vec<Deal> {
        let semaphore = Arc::new(Semaphore::new(self.config.search.concurrency));
        let mut handles = Vec::new();

        for site in sites {
            let semaphore = semaphore.clone();
            let site_config = site.clone();
            let browser_manager = self.browser_manager.clone();
            let query = match self.build_query(request, &site_config).await {
                Ok(q) => q,
                Err(e) => {
                    eprintln!("query build failed for {}: {}", site.name, e);
                    continue;
                }
            };
            let filters = request.filters.clone();
            let max_results = 20;

            let handle = tokio::spawn(async move {
                let _permit = semaphore.acquire().await.unwrap();
                Self::search_site(&site_config, browser_manager, &query, &filters, max_results).await
            });
            handles.push(handle);
        }

        let mut all_deals = Vec::new();
        for handle in handles {
            match handle.await {
                Ok(Ok(deals)) => all_deals.extend(deals),
                Ok(Err(e)) => eprintln!("site search failed: {}", e),
                Err(e) => eprintln!("site task panicked: {}", e),
            }
        }
        all_deals
    }

    async fn select_sites(&self, request: &SearchRequest) -> Result<Vec<SiteConfig>> {
        let mut sites = self.config.get_enabled_sites();

        // Filter by requested sites
        if let Some(requested) = &request.sites {
            sites.retain(|s| requested.contains(&s.name));
        }

        // Filter by condition
        if let Some(condition) = request.filters.condition {
            if condition != Condition::Any {
                sites.retain(|s| s.conditions.contains(&condition) || s.conditions.contains(&Condition::Any));
            }
        }

        // Filter by category
        if let Some(category) = request.filters.category {
            if category != Category::Any {
                sites.retain(|s| s.categories.contains(&category) || s.categories.contains(&Category::Any));
            }
        }

        // Country: same-country and neutral EU sites first; when a concrete
        // market is known, foreign shops (e.g. Amazon DE for a SK search) are
        // dropped entirely. "EU" keeps everything.
        let explicit = request.country.clone()
            .or_else(|| request.filters.country.clone())
            .or_else(|| request.filters.extra.get("country").cloned());
        let preferred = explicit.clone()
            .unwrap_or_else(|| self.config.search.user_country.clone());
        sites.sort_by_key(|s| {
            if s.country == preferred { 0 } else if s.country == "EU" { 1 } else { 2 }
        });
        let concrete = matches!(explicit.as_deref(), Some(c) if c != "EU")
            || explicit.is_none(); // no explicit market: use the user's country
        if concrete && preferred != "EU" && !preferred.is_empty() {
            sites.retain(|s| s.country == preferred || s.country == "EU");
        }

        // Limit number of sites
        if let Some(max_sites) = request.max_sites {
            if max_sites > 0 && max_sites < sites.len() {
                sites.truncate(max_sites);
            }
        } else if self.config.search.max_sites > 0 && self.config.search.max_sites < sites.len() {
            sites.truncate(self.config.search.max_sites);
        }

        Ok(sites.into_iter().cloned().collect())
    }

    async fn build_query(&self, request: &SearchRequest, site: &SiteConfig) -> Result<String> {
        // Start with the user's prompt
        let mut query = request.prompt.clone();

        // Add brand filter
        if let Some(brand) = &request.filters.brand {
            query.push_str(&format!(" {}", brand));
        }

        // Localize query for the site's country/language
        query = self.localize_query(&query, &site.country).await?;

        Ok(query)
    }

    async fn localize_query(&self, query: &str, country: &str) -> Result<String> {
        // Simple localization - in production, use LLM or translation
        match country {
            "SK" | "CZ" => {
                // Add Slovak/Czech terms for GPU
                if query.to_lowercase().contains("gpu") || query.to_lowercase().contains("grafick") {
                    return Ok(query.replace("GPU", "grafická karta").replace("gpu", "grafická karta"));
                }
            }
            "DE" => {
                if query.to_lowercase().contains("gpu") || query.to_lowercase().contains("grafick") {
                    return Ok(query.replace("GPU", "Grafikkarte").replace("gpu", "Grafikkarte"));
                }
            }
            _ => {}
        }
        Ok(query.to_string())
    }

    async fn search_site(
        site_config: &SiteConfig,
        browser_manager: Arc<BrowserManager>,
        query: &str,
        filters: &SearchFilters,
        max_results: usize,
    ) -> Result<Vec<Deal>> {
        let adapter = AdapterRegistry::get_adapter(site_config, browser_manager.clone());
        let session = browser_manager.new_session(&format!("search-{}", site_config.name)).await?;

        // Handle anti-bot
        if adapter.requires_login() {
            // Check if we have a session
            // In production, load cookies/session
        }

        let mut deals = adapter.search(session.as_ref(), query, filters, max_results).await?;

        // Set site info on all deals
        for deal in &mut deals {
            deal.site_name = site_config.name.clone();
            deal.site_url = site_config.base_url.clone();
        }

        // Extract details for top deals (optional)
        // for deal in deals.iter_mut().take(5) {
        //     adapter.extract_deal_details(session.as_ref(), deal).await?;
        // }

        session.close().await?;

        Ok(deals)
    }

    async fn rank_deals(&self, request: &SearchRequest, mut deals: Vec<Deal>) -> Result<Vec<Deal>> {
        // Calculate relevance scores
        for deal in &mut deals {
            let mut score: f32 = 0.0;

            // Price score (lower is better, normalized)
            if let Some(max_price) = request.filters.max_price {
                if max_price > Decimal::ZERO {
                    score += (1.0 - (deal.price_eur / max_price).to_f32().unwrap_or(1.0)) * 0.3;
                }
            }

            // VRAM score
            if let Some(min_vram) = request.filters.min_vram_gb {
                if let Some(vram) = deal.vram_gb {
                    if vram >= min_vram {
                        score += 0.2 * (vram as f32 / min_vram as f32).min(2.0);
                    }
                }
            }

            // Video output score
            if request.filters.require_video_output && !deal.video_outputs.is_empty() {
                score += 0.15;
            }

            // TDP score (closer to target is better)
            if let Some(max_tdp) = request.filters.max_tdp_watts {
                if let Some(tdp) = deal.tdp_watts {
                    if tdp <= max_tdp {
                        score += 0.1 * (1.0 - (tdp as f32 / max_tdp as f32));
                    }
                }
            }

            // Condition preference
            if let Some(pref_condition) = request.filters.condition {
                if deal.condition == pref_condition {
                    score += 0.1;
                }
            }

            // Title relevance (keyword matching)
            let title_lower = deal.title.to_lowercase();

            // Hard exclusions for electronics searches: accessories sold as the
            // product (riser cables, fans, brackets) and broken "for parts" units.
            // Only drop accessories when the query itself is not asking for one.
            if matches!(request.filters.category, Some(crate::models::Category::Electronics)) {
                let query_lower = request.prompt.to_lowercase();
                let accessory = ["riser", "kabel", "cable", "halter", "holder", "držiak", "drziak",
                    "bracket", "adapter", "redukcia", "ventilátor", "ventilator", "fan ", "chladič",
                    "chladic", "cooler", "heatsink", "waterblock", "vodník", "vodni", "backplate",
                    "stojan", "podstavec", "predlžovačka", "predlzovacka"];
                let broken = ["na diely", "nefunkč", "nefunguje", "broken", "defekt", "poškoden",
                    "poskoden", "na díly", "bastel", "parts only"];
                let is_accessory = accessory.iter().any(|w| title_lower.contains(w));
                let query_wants_accessory = accessory.iter().any(|w| query_lower.contains(w));
                let is_broken = broken.iter().any(|w| title_lower.contains(w));
                if (is_accessory && !query_wants_accessory) || is_broken {
                    deal.metadata.insert("filtered_out".to_string(), serde_json::json!(
                        if is_broken { "broken / for parts" } else { "accessory, not the product" }
                    ));
                }
            }

            // Near misses matched only after relaxing the filters
            if deal.metadata.get("near_miss").and_then(|v| v.as_bool()).unwrap_or(false) {
                score -= 0.3;
            }

            // Accessories (fans, coolers, cables...) are not the product itself
            if matches!(request.filters.category, Some(crate::models::Category::Electronics)) {
                let accessory = ["ventilátor", "ventilator", "fan", "chladič", "chladic", "cooler",
                    "heatsink", "kabel", "cable", "bracket", "držiak", "drziak", "holder",
                    "backplate", "waterblock", "vodník", "vodni", "chladiaca", "termal", "thermal", "pasta"];
                if accessory.iter().any(|w| title_lower.contains(w)) {
                    score -= 0.5;
                }
            }
            let prompt_lower = request.prompt.to_lowercase();
            let keywords: Vec<&str> = prompt_lower.split_whitespace().collect();
            for keyword in keywords {
                if keyword.len() > 2 && title_lower.contains(keyword) {
                    score += 0.05;
                }
            }

            // Explanation: why this deal was picked, with pros and cons.
            let mut pros: Vec<String> = Vec::new();
            let mut cons: Vec<String> = Vec::new();

            if let Some(max_price) = request.filters.max_price {
                if deal.price_eur <= max_price {
                    pros.push(format!("Price {} EUR fits the {} EUR budget", deal.price_eur, max_price));
                } else {
                    cons.push(format!("Above budget ({} EUR > {} EUR)", deal.price_eur, max_price));
                }
            }
            if let Some(min_vram) = request.filters.min_vram_gb {
                match deal.vram_gb {
                    Some(v) if v >= min_vram => pros.push(format!("{} GB VRAM meets the {}+ GB requirement", v, min_vram)),
                    Some(v) => cons.push(format!("Only {} GB VRAM (wanted {}+)", v, min_vram)),
                    None => cons.push("VRAM not stated in the listing".to_string()),
                }
            }
            if let Some(max_tdp) = request.filters.max_tdp_watts {
                match deal.tdp_watts {
                    Some(t) if t <= max_tdp => pros.push(format!("{} W TDP within the {} W limit", t, max_tdp)),
                    Some(t) => cons.push(format!("{} W TDP exceeds {} W", t, max_tdp)),
                    None => cons.push("TDP not stated".to_string()),
                }
            }
            if !deal.video_outputs.is_empty() {
                pros.push(format!("Video outputs: {}", deal.video_outputs.join(", ")));
            } else if request.filters.require_video_output {
                cons.push("No video outputs mentioned".to_string());
            }
            if deal.images.is_empty() {
                cons.push("No photos".to_string());
            } else {
                pros.push("Has photos".to_string());
            }
            match &deal.location {
                Some(loc) => pros.push(format!("Location: {}", loc)),
                None => cons.push("No location given".to_string()),
            }
            if deal.condition != crate::models::Condition::Any {
                pros.push(format!("Condition: {}", deal.condition.as_str()));
            }
            if deal.metadata.get("near_miss").and_then(|v| v.as_bool()).unwrap_or(false) {
                cons.push("Outside the strict filters (near miss kept as an alternative)".to_string());
            }

            let why = if pros.is_empty() {
                format!("Matched the query with relevance {:.2}", score.clamp(0.0, 1.0))
            } else {
                format!("Chosen for: {}", pros.iter().take(3).cloned().collect::<Vec<_>>().join("; "))
            };
            deal.metadata.insert("why".to_string(), serde_json::json!(why));
            deal.metadata.insert("pros".to_string(), serde_json::json!(pros));
            deal.metadata.insert("cons".to_string(), serde_json::json!(cons));

            deal.relevance_score = Some(score.clamp(0.0, 1.0));
        }

        // Sort by relevance score descending
        deals.sort_by(|a, b| {
            b.relevance_score.unwrap_or(0.0)
                .partial_cmp(&a.relevance_score.unwrap_or(0.0))
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        // Drop accessory / broken listings flagged above
        deals.retain(|d| !d.metadata.contains_key("filtered_out"));

        // Drop listings that share no keyword with the query (padding winners is worse than fewer)
        let prompt_lower = request.prompt.to_lowercase();
        let keywords: Vec<&str> = prompt_lower.split_whitespace().filter(|k| k.len() > 2).collect();
        // A single keyword is too weak a signal (and synonyms like "GPU" vs
        // "grafická karta" would drop every listing), so only gate on 2+.
        if keywords.len() >= 2 {
            deals.retain(|d| {
                let t = d.title.to_lowercase();
                keywords.iter().any(|k| t.contains(k))
            });
        }

        // Limit to winners count
        let winners = self.config.search.winners_count;
        if deals.len() > winners {
            deals.truncate(winners);
        }

        Ok(deals)
    }

    async fn generate_reports(
        &self,
        run_id: &str,
        request: &SearchRequest,
        deals: &[Deal],
    ) -> Result<(String, String)> {
        let reports_dir = self.config.output.directory.clone();
        std::fs::create_dir_all(&reports_dir)?;

        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let base_name = format!("search_{}_{}", timestamp, run_id);
        let json_path = reports_dir.join(format!("{}.json", base_name));
        let md_path = reports_dir.join(format!("{}.md", base_name));

        // JSON report
        let json_report = serde_json::json!({
            "run_id": run_id,
            "prompt": request.prompt,
            "filters": request.filters,
            "sites_searched": request.sites,
            "timestamp": Utc::now(),
            "deals": deals,
        });
        std::fs::write(&json_path, serde_json::to_string_pretty(&json_report)?)?;

        // Markdown report
        let mut md = String::new();
        md.push_str(&format!("# Search Results: {}\n\n", request.prompt));
        md.push_str(&format!("**Run ID:** {}\n", run_id));
        md.push_str(&format!("**Timestamp:** {}\n", Utc::now().format("%Y-%m-%d %H:%M:%S UTC")));
        md.push_str(&format!("**Deals Found:** {}\n\n", deals.len()));
        
        md.push_str("## Top Deals\n\n");
        md.push_str("| # | Site | Title | Price | Condition | VRAM | TDP | Video |\n");
        md.push_str("|---|------|-------|-------|-----------|------|-----|---------------|\n");
        
        for (i, deal) in deals.iter().enumerate() {
            let vram = deal.vram_gb.map(|v| format!("{} GB", v)).unwrap_or_else(|| "N/A".to_string());
            let tdp = deal.tdp_watts.map(|v| format!("{} W", v)).unwrap_or_else(|| "N/A".to_string());
            let video = if deal.video_outputs.is_empty() { "N/A" } else { &deal.video_outputs.join(", ") };
            
            md.push_str(&format!(
                "| {} | {} | {} | {:.2} € | {} | {} | {} | {} |\n",
                i + 1,
                deal.site_name,
                &deal.title.chars().take(50).collect::<String>(),
                deal.price_eur,
                deal.condition.as_str(),
                vram,
                tdp,
                video
            ));
        }

        md.push_str("\n## All Deals\n\n");
        for (i, deal) in deals.iter().enumerate() {
            md.push_str(&format!("### {}. {}\n", i + 1, deal.title));
            md.push_str(&format!("- **URL:** {}\n", deal.url));
            md.push_str(&format!("- **Site:** {} ({})\n", deal.site_name, deal.site_url));
            md.push_str(&format!("- **Price:** {:.2} {} ({:.2} €)\n", deal.price, deal.currency, deal.price_eur));
            if let Some(ship) = deal.shipping_cost_eur {
                md.push_str(&format!("- **Shipping:** {:.2} €\n", ship));
                md.push_str(&format!("- **Total:** {:.2} €\n", deal.effective_price_eur()));
            }
            md.push_str(&format!("- **Condition:** {}\n", deal.condition.as_str()));
            md.push_str(&format!("- **Category:** {}\n", deal.category.as_str()));
            if let Some(vram) = deal.vram_gb {
                md.push_str(&format!("- **VRAM:** {} GB\n", vram));
            }
            if let Some(tdp) = deal.tdp_watts {
                md.push_str(&format!("- **TDP:** {} W\n", tdp));
            }
            if !deal.video_outputs.is_empty() {
                md.push_str(&format!("- **Video Outputs:** {}\n", deal.video_outputs.join(", ")));
            }
            if let Some(loc) = &deal.location {
                md.push_str(&format!("- **Location:** {}\n", loc));
            }
            if let Some(desc) = &deal.description {
                md.push_str(&format!("- **Description:** {}\n", &desc.chars().take(200).collect::<String>()));
            }
            if let Some(why) = deal.metadata.get("why").and_then(|v| v.as_str()) {
                md.push_str(&format!("- **Why:** {}\n", why));
            }
            if let Some(pros) = deal.metadata.get("pros").and_then(|v| v.as_array()) {
                let items: Vec<&str> = pros.iter().filter_map(|v| v.as_str()).collect();
                if !items.is_empty() {
                    md.push_str(&format!("- **Pros:** {}\n", items.join("; ")));
                }
            }
            if let Some(cons) = deal.metadata.get("cons").and_then(|v| v.as_array()) {
                let items: Vec<&str> = cons.iter().filter_map(|v| v.as_str()).collect();
                if !items.is_empty() {
                    md.push_str(&format!("- **Cons:** {}\n", items.join("; ")));
                }
            }
            md.push_str("\n");
        }

        std::fs::write(&md_path, md)?;

        Ok((
            json_path.to_string_lossy().to_string(),
            md_path.to_string_lossy().to_string(),
        ))
    }
}

/// Search service for CLI and scheduled jobs
pub struct SearchService {
    engine: SearchEngine,
}

impl SearchService {
    pub fn new(
        config: AppConfig,
        storage: Arc<StorageManager>,
        browser_manager: Arc<BrowserManager>,
        vision_analyzer: Option<Arc<dyn VisionAnalyzer>>,
    ) -> Self {
        Self {
            engine: SearchEngine::new(config, storage, browser_manager, vision_analyzer),
        }
    }

    pub async fn run_search(&self, request: SearchRequest) -> Result<SearchResponse> {
        self.engine.search(request).await
    }

    pub async fn run_scheduled_job(&self, job: ScheduledJob) -> Result<SearchResponse> {
        let request = SearchRequest {
            prompt: job.prompt,
            filters: job.filters,
            sites: None,
            max_sites: None,
            country: None,
            use_vision: true,
            vision_model: None,
        };
        self.engine.search(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use crate::browser::BrowserConfig;

    #[tokio::test]
    async fn test_search_engine_creation() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let config = AppConfig::default();
        
        let storage = Arc::new(StorageManager::new(&db_path).await.unwrap());
        let mut browser_manager = BrowserManager::new(BrowserConfig::default());
        browser_manager.initialize().await.unwrap();
        let browser_manager = Arc::new(browser_manager);
        
        let engine = SearchEngine::new(config, storage, browser_manager, None);
        // Engine created successfully
    }
}
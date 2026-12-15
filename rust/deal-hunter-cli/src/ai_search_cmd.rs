//! AI-driven search command for the CLI

use deal_hunter_core::{
    AppConfig, BrowserConfig, BrowserManager, BrowserBackend,
    SearchService, StorageManager, VisionFactory,
    models::*, config::*, error::Result,
    ai_search::{run_ai_search, AiSearchConfig},
};
use std::path::PathBuf;
use std::sync::Arc;

/// Run AI-driven search from natural language prompt
pub async fn cmd_ai_search(
    search_service: Arc<SearchService>,
    storage: Arc<StorageManager>,
    browser_manager: Arc<BrowserManager>,
    vision_analyzer: Option<Arc<dyn deal_hunter_core::vision::VisionAnalyzer>>,
    prompt: String,
    max_price: Option<f64>,
    max_tdp: Option<u32>,
    sites: Option<String>,
    country: Option<String>,
    config_path: Option<PathBuf>,
) -> Result<()> {
    // Load config
    let mut config = if let Some(path) = config_path {
        AppConfig::load_from_file(&path)?
    } else {
        AppConfig::default()
    };
    
    // Apply CLI overrides to config
    if let Some(price) = max_price {
        // The AI will use this as a hint
        config.search.default_filters.insert("max_price_hint".to_string(), price.to_string());
    }
    if let Some(tdp) = max_tdp {
        config.search.default_filters.insert("max_tdp_hint".to_string(), tdp.to_string());
    }
    if let Some(sites_str) = sites.as_ref() {
        let site_list: Vec<String> = sites_str.split(',').map(|s| s.trim().to_string()).collect();
        config.search.default_filters.insert("sites_hint".to_string(), site_list.join(","));
    }
    if let Some(c) = country.as_ref() {
        config.search.user_country = c.clone();
    }
    
    // Initialize browser if not already done
    let mut browser_mgr = BrowserManager::new(BrowserConfig {
        backend: BrowserBackend::Http,
        headless: config.browser.headless,
        slow_mo: config.browser.slow_mo,
        user_data_dir: Some(config.browser.user_data_dir.to_string_lossy().to_string()),
        cdp_endpoint: config.browser.cdp_endpoint.clone(),
        ..Default::default()
    });
    browser_mgr.initialize().await?;
    let browser_mgr = Arc::new(browser_mgr);
    
    // Initialize vision analyzer
    let vision = VisionFactory::create(&config.vision);
    
    // Run AI search
    println!("🤖 AI analyzing prompt: \"{}\"", prompt);
    
    // Extract AI config from prompt
    let ai_config = deal_hunter_core::ai_search::AiConfigExtractor::extract_config(&prompt, None).await?;
    
    println!("🧠 **AI Configuration:**");
    println!("  Category: {}", ai_config.category.as_str());
    println!("  Condition: {}", ai_config.condition.as_str());
    if let Some(price) = &ai_config.price_range {
        if let Some(max) = price.max {
            println!("  Max Price: {} {}", max, price.currency);
        }
    }
    for (name, spec) in &ai_config.specs {
        if let Some(min) = spec.min {
            println!("  {}: ≥ {} {}", spec.description, min, spec.unit);
        }
        if let Some(max) = spec.max {
            println!("  {}: ≤ {} {}", spec.description, max, spec.unit);
        }
    }
    println!("  Sites: {}", ai_config.sites.join(", "));
    println!("  Strategy: {:?}", ai_config.strategy);
    println!("  Confidence: {:.0}%", ai_config.confidence * 100.0);
    println!();
    
    // Apply CLI overrides to AI config
    let mut final_config = ai_config;
    if let Some(price) = max_price {
        final_config.price_range = Some(deal_hunter_core::ai_search::PriceRange {
            min: final_config.price_range.as_ref().and_then(|p| p.min),
            max: Some(price),
            currency: final_config.price_range.as_ref().map(|p| p.currency.clone()).unwrap_or("EUR".to_string()),
        });
    }
    if let Some(tdp) = max_tdp {
        final_config.specs.insert("tdp_watts".to_string(), deal_hunter_core::ai_search::SpecFilter {
            spec_type: deal_hunter_core::ai_search::SpecType::TdpWatts,
            max: Some(tdp as f64),
            min: None,
            unit: "W".to_string(),
            description: "Power consumption (CLI override)".to_string(),
        });
    }
    if let Some(sites_str) = sites.as_ref() {
        final_config.sites = sites_str.split(',').map(|s| s.trim().to_string()).collect();
    }
    if let Some(c) = country.as_ref() {
        final_config.country = Some(c.clone());
    }
    
    // Convert to search filters
    let filters: deal_hunter_core::models::SearchFilters = final_config.into();
    
    // Create search request
    let search_query = deal_hunter_core::ai_search::derive_query(&prompt);
    println!("🔎 Marketplace query: \"{}\"", search_query);
    let request = deal_hunter_core::models::SearchRequest {
        prompt: search_query,
        filters,
        sites: None,
        max_sites: None,
        country: None,
        use_vision: true,
        vision_model: None,
    };
    
    println!("🔍 Searching...");
    
    // Run search
    let response = search_service.run_search(request).await?;
    
    // Display results
    println!("\n📊 **Results:** {} deals found in {}ms", response.deals.len(), response.duration_ms);
    
    if response.deals.is_empty() {
        println!("❌ No deals found matching criteria.");
        println!("📄 Report saved to: {:?}", response.report_path);
    } else {
        for (i, deal) in response.deals.iter().take(15).enumerate() {
            println!("\n{}. **{}**", i + 1, deal.title);
            println!("   💰 {} {} (≈ {:.2} EUR)", deal.price, deal.currency, deal.price_eur);
            println!("   🏪 {} | 📍 {} | 🏷️ {}", deal.site_name, deal.location.as_deref().unwrap_or("N/A"), deal.condition.as_str());
            
            if let Some(vram) = deal.vram_gb {
                println!("   🎮 VRAM: {} GB", vram);
            }
            if let Some(tdp) = deal.tdp_watts {
                println!("   ⚡ TDP: {} W", tdp);
            }
            if !deal.video_outputs.is_empty() {
                println!("   🔌 Outputs: {}", deal.video_outputs.join(", "));
            }
            println!("   🔗 {}", deal.url);
        }
        
        if response.deals.len() > 15 {
            println!("\n... and {} more deals", response.deals.len() - 15);
        }
        
        println!("\n📄 Full report: {:?}", response.report_path);
        println!("💾 JSON data: {:?}", response.json_path);
    }
    
    Ok(())
}
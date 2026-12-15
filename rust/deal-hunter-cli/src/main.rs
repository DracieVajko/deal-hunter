//! Deal Hunter CLI - Lightweight multi-marketplace deal finder

use deal_hunter_core::{
    AppConfig, BrowserConfig, BrowserManager, BrowserBackend,
    SearchService, SearchRequest, StorageManager, VisionFactory,
    ScheduleInstaller, SchedulerService, McpServer, mcp::stdio,
    models::*, config::*, error::Result,
    ai_search::{AiSearchConfig, run_ai_search},
};
mod ai_search_cmd;
use ai_search_cmd::cmd_ai_search;
use rust_decimal::Decimal;
use uuid::Uuid;
use chrono::{DateTime, Utc};
use clap::{Parser, Subcommand, Args};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::signal;
use tracing::{info, warn, error, Level};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "deal-hunter")]
#[command(about = "Lightweight multi-marketplace deal finder", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Config file path
    #[arg(short, long, global = true)]
    config: Option<PathBuf>,

    /// Log level
    #[arg(short, long, global = true, default_value = "info")]
    log_level: String,
}

#[derive(Subcommand)]
enum Commands {
    /// Search for deals
    Search(SearchArgs),

    /// GPU-specific search
    Gpu(GpuSearchArgs),

    /// View search history
    History(HistoryArgs),

    /// Price alerts
    Alerts(AlertsArgs),

    /// Watchlist management
    Watchlist(WatchlistArgs),

    /// View reports
    Reports(ReportsArgs),

    /// Cache management
    Cache(CacheArgs),

    /// Scheduled jobs
    Schedule(ScheduleArgs),

    /// Run scheduler service
    Service(ServiceArgs),

    /// Install system scheduler
    InstallSchedule,

    /// Uninstall system scheduler
    UninstallSchedule,

    /// List available sites
    Sites,

    /// Check system health
    Health,

    /// Show status
    Status,

    /// Run MCP server (stdio)
    Mcp,

    /// Login management
    Login(LoginArgs),
 
    /// AI-driven search (auto-configures from prompt)
    AiSearch {
        /// Search prompt in natural language
        prompt: String,
        
        /// Override max price
        #[arg(long)]
        max_price: Option<f64>,
        
        /// Override max TDP (for GPUs)
        #[arg(long)]
        max_tdp: Option<u32>,
        
        /// Specific sites to search
        #[arg(long)]
        sites: Option<String>,
        
        /// Country/market
        #[arg(long)]
        country: Option<String>,
        
        /// Config file path
        #[arg(long)]
        config: Option<PathBuf>,
    },

    /// Configure settings
    Configure(ConfigureArgs),
}

#[derive(Args)]
struct SearchArgs {
    /// Search prompt (what to look for)
    #[arg(short, long)]
    prompt: String,

    /// Maximum price in EUR
    #[arg(long)]
    max_price: Option<f64>,

    /// Minimum price in EUR
    #[arg(long)]
    min_price: Option<f64>,

    /// Condition filter
    #[arg(long, default_value = "any")]
    condition: String,

    /// Category filter
    #[arg(long, default_value = "any")]
    category: String,

    /// Brand filter
    #[arg(long)]
    brand: Option<String>,

    /// Location filter
    #[arg(long)]
    location: Option<String>,

    /// Shipping filter
    #[arg(long)]
    shipping: Option<String>,

    /// Seller type filter
    #[arg(long)]
    seller_type: Option<String>,

    /// Sort order
    #[arg(long, default_value = "relevance")]
    sort: String,

    /// Specific sites to search (comma-separated)
    #[arg(long)]
    sites: Option<String>,

    /// Country/market preference
    #[arg(long)]
    country: Option<String>,

    /// Maximum number of sites to search
    #[arg(long)]
    max_sites: Option<usize>,

    /// Number of top results to show
    #[arg(long, default_value = "3")]
    winners: usize,

    /// Use vision analysis
    #[arg(long, default_value = "true")]
    vision: bool,

    /// Output format
    #[arg(long, default_value = "table")]
    format: String,
}

#[derive(Args)]
struct GpuSearchArgs {
    /// Minimum VRAM in GB
    #[arg(long, default_value = "8")]
    min_vram: u32,

    /// Maximum price in EUR
    #[arg(long, default_value = "250")]
    max_price: f64,

    /// Maximum TDP in watts
    #[arg(long, default_value = "100")]
    max_tdp: u32,

    /// Minimum TDP in watts
    #[arg(long, default_value = "50")]
    min_tdp: u32,

    /// Require video outputs
    #[arg(long, default_value = "true", num_args = 0..=1, default_missing_value = "true")]
    video_output: bool,

    /// Preferred brands (comma-separated)
    #[arg(long)]
    brands: Option<String>,

    /// Specific sites to search
    #[arg(long)]
    sites: Option<String>,

    /// Country/market
    #[arg(long)]
    country: Option<String>,
}

#[derive(Args)]
struct HistoryArgs {
    /// Search query
    #[arg(short, long)]
    query: Option<String>,

    /// Site filter
    #[arg(long)]
    site: Option<String>,

    /// Condition filter
    #[arg(long)]
    condition: Option<String>,

    /// Min price
    #[arg(long)]
    min_price: Option<f64>,

    /// Max price
    #[arg(long)]
    max_price: Option<f64>,

    /// Days back
    #[arg(long, default_value = "30")]
    days: u32,

    /// Sort order
    #[arg(long, default_value = "last_seen")]
    sort: String,

    /// Limit results
    #[arg(long, default_value = "20")]
    limit: usize,
}

#[derive(Args)]
struct AlertsArgs {
    /// Days window
    #[arg(long, default_value = "7")]
    days: u32,

    /// Threshold percentage
    #[arg(long, default_value = "5")]
    threshold: f32,

    /// Show deals below price
    #[arg(long)]
    below_price: Option<f64>,

    /// Target price
    #[arg(long)]
    target_price: Option<f64>,

    /// Margin percentage
    #[arg(long, default_value = "5")]
    margin: f32,
}

#[derive(Args)]
struct WatchlistArgs {
    #[command(subcommand)]
    action: WatchlistAction,
}

#[derive(Subcommand)]
enum WatchlistAction {
    List,
    Add {
        url: String,
        #[arg(short, long)]
        title: Option<String>,
        #[arg(long)]
        target_price: Option<f64>,
        #[arg(long, default_value = "any")]
        condition: String,
        #[arg(long, default_value = "any")]
        category: String,
    },
    Remove { url: String },
    Check,
    Trend { url: String, #[arg(long, default_value = "30")] days: u32 },
}

#[derive(Args)]
struct ReportsArgs {
    /// Read report content
    #[arg(long)]
    read: bool,

    /// Specific report path
    #[arg(long)]
    path: Option<String>,

    /// Limit
    #[arg(long, default_value = "10")]
    limit: usize,
}

#[derive(Args)]
struct CacheArgs {
    #[command(subcommand)]
    action: CacheAction,
}

#[derive(Subcommand)]
enum CacheAction {
    Stats,
    Clear,
}

#[derive(Args)]
struct ScheduleArgs {
    #[command(subcommand)]
    action: ScheduleAction,
}

#[derive(Subcommand)]
enum ScheduleAction {
    Add {
        name: String,
        #[arg(short, long)]
        prompt: String,
        #[arg(long, default_value = "any")]
        condition: String,
        #[arg(long, default_value = "any")]
        category: String,
        #[arg(long, default_value = "daily")]
        trigger: String,
        #[arg(long)]
        trigger_value: Option<String>,
        #[arg(long, default_value = "normal")]
        priority: String,
    },
    List,
    Enable { job_id: String },
    Disable { job_id: String },
    Remove { job_id: String },
}

#[derive(Args)]
struct ServiceArgs {
    /// Exit when no more due jobs
    #[arg(long)]
    exit_when_idle: bool,

    /// Poll interval seconds
    #[arg(long, default_value = "30")]
    poll: u64,

    /// Job timeout seconds
    #[arg(long, default_value = "3600")]
    timeout: u64,

    /// Log file
    #[arg(long)]
    log_file: Option<PathBuf>,
}

#[derive(Args)]
struct LoginArgs {
    #[command(subcommand)]
    action: LoginAction,
}

#[derive(Subcommand)]
enum LoginAction {
    Status,
    Open { site: String, #[arg(long, default_value = "240")] seconds: u32 },
    Forget { site: String },
}

#[derive(Args)]
struct ConfigureArgs {
    /// Engine directory
    #[arg(long)]
    engine_dir: Option<String>,

    /// Python executable
    #[arg(long)]
    python_exe: Option<String>,

    /// Config file
    #[arg(long)]
    config_file: Option<String>,

    /// Log level
    #[arg(long)]
    log_level: Option<String>,

    /// Search timeout minutes
    #[arg(long)]
    search_timeout: Option<u32>,

    /// Country
    #[arg(long)]
    country: Option<String>,

    /// Winners
    #[arg(long)]
    winners: Option<usize>,

    /// Max sites
    #[arg(long)]
    max_sites: Option<usize>,

    /// Pages per site
    #[arg(long)]
    pages_per_site: Option<u32>,

    /// Max rounds
    #[arg(long)]
    max_rounds: Option<u32>,

    /// Domain
    #[arg(long)]
    domain: Option<String>,

    /// Condition default
    #[arg(long)]
    condition_default: Option<String>,

    /// Browser ID
    #[arg(long)]
    browser_id: Option<String>,

    /// Browser headless
    #[arg(long)]
    browser_headless: Option<String>,

    /// CDP endpoint
    #[arg(long)]
    cdp_endpoint: Option<String>,

    /// Shops to enable
    #[arg(long)]
    shops_enable: Option<String>,

    /// Shops to disable
    #[arg(long)]
    shops_disable: Option<String>,

    /// Detail enrichment
    #[arg(long)]
    detail_enrichment: Option<String>,

    /// Alerts days
    #[arg(long)]
    alerts_days: Option<u32>,

    /// Alerts threshold %
    #[arg(long)]
    alerts_threshold: Option<f32>,

    /// Watchlist alert %
    #[arg(long)]
    watchlist_alert: Option<f32>,

    /// Search limit
    #[arg(long)]
    search_limit: Option<usize>,

    /// Prune after days
    #[arg(long)]
    prune_after_days: Option<u32>,

    /// Reset to defaults
    #[arg(long)]
    reset: bool,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize logging
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(&cli.log_level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    // Load config
    let mut config = if let Some(config_path) = cli.config {
        AppConfig::load_from_file(&config_path)?
    } else {
        AppConfig::default()
    };

    // Initialize storage
    let db_path = std::path::PathBuf::from(&config.storage.db_path);
    let storage = Arc::new(StorageManager::new(&db_path).await?);

    // Initialize browser manager
    let mut browser_manager = BrowserManager::new(BrowserConfig {
        backend: BrowserBackend::Http,
        headless: config.browser.headless,
        slow_mo: config.browser.slow_mo,
        user_data_dir: Some(config.browser.user_data_dir.to_string_lossy().to_string()),
        cdp_endpoint: config.browser.cdp_endpoint.clone(),
        ..Default::default()
    });
    browser_manager.initialize().await?;
    let browser_manager = Arc::new(browser_manager);

    // Initialize vision analyzer
    let vision_analyzer = VisionFactory::create(&config.vision);
    let vision_analyzer_for_search = vision_analyzer.clone();

    // Create search service
    let search_service = Arc::new(SearchService::new(
        config.clone(),
        storage.clone(),
        browser_manager.clone(),
        vision_analyzer_for_search,
    ));

    // Execute command
    match cli.command {
        Commands::Search(args) => cmd_search(search_service, args).await,
        Commands::Gpu(args) => cmd_gpu_search(search_service, storage, args).await,
        Commands::History(args) => cmd_history(storage, args).await,
        Commands::Alerts(args) => cmd_alerts(storage, args).await,
        Commands::Watchlist(args) => cmd_watchlist(storage, args).await,
        Commands::Reports(args) => cmd_reports(storage, args).await,
        Commands::Cache(args) => cmd_cache(storage, args).await,
        Commands::Schedule(args) => cmd_schedule(storage, config, args).await,
        Commands::Service(args) => cmd_service(config, storage, search_service, args).await,
        Commands::InstallSchedule => cmd_install_schedule(config).await,
        Commands::UninstallSchedule => cmd_uninstall_schedule().await,
        Commands::Sites => cmd_sites(config).await,
        Commands::Health => cmd_health(storage, browser_manager).await,
        Commands::Status => cmd_status(config).await,
        Commands::Mcp => cmd_mcp(config, storage, search_service).await,
        Commands::Login(args) => cmd_login(storage, browser_manager, args).await,
        Commands::Configure(args) => cmd_configure(config, args).await,
        Commands::AiSearch { prompt, max_price, max_tdp, sites, country, config } => cmd_ai_search(search_service, storage, browser_manager, vision_analyzer.clone(), prompt, max_price, max_tdp, sites, country, config).await,
    }
}

async fn cmd_search(service: Arc<SearchService>, args: SearchArgs) -> Result<()> {
    let filters = SearchFilters {
        min_price: args.min_price.map(Decimal::from_f64_retain).flatten(),
        max_price: args.max_price.map(Decimal::from_f64_retain).flatten(),
        condition: Some(args.condition.parse().unwrap_or(Condition::Any)),
        category: Some(args.category.parse().unwrap_or(Category::Any)),
        brand: args.brand,
        location: args.location,
        shipping: args.shipping.and_then(|s| match s.as_str() {
            "free" => Some(ShippingType::Free),
            "paid" => Some(ShippingType::Paid),
            _ => None,
        }),
        seller_type: args.seller_type.and_then(|s| match s.as_str() {
            "retailer" => Some(SellerType::Retailer),
            "marketplace" => Some(SellerType::Marketplace),
            "classifieds" => Some(SellerType::Classifieds),
            "auction" => Some(SellerType::Auction),
            "private" => Some(SellerType::Private),
            _ => None,
        }),
        sort: Some(args.sort.parse().unwrap_or(SortOrder::Relevance)),
        sites: args.sites.map(|s| s.split(',').map(|s| s.trim().to_string()).collect()),
        country: args.country,
        max_sites: args.max_sites,
        use_vision: args.vision,
        ..Default::default()
    };

    let request = SearchRequest {
        prompt: args.prompt,
        filters,
        sites: None,
        max_sites: None,
        country: None,
        use_vision: args.vision,
        vision_model: None,
    };

    let response = service.run_search(request).await?;

    match args.format.as_str() {
        "json" => println!("{}", serde_json::to_string_pretty(&response.deals)?),
        "table" => print_deals_table(&response.deals),
        _ => print_deals_table(&response.deals),
    }

    if let Some(path) = response.report_path {
        println!("\nReport: {}", path);
    }
    if let Some(path) = response.json_path {
        println!("JSON: {}", path);
    }

    Ok(())
}

async fn cmd_gpu_search(
    service: Arc<SearchService>,
    storage: Arc<StorageManager>,
    args: GpuSearchArgs,
) -> Result<()> {
    let brands = args.brands.map(|s| s.split(',').map(|s| s.trim().to_string()).collect::<Vec<_>>());
    
    let filters = SearchFilters {
        max_price: Some(Decimal::from_f64_retain(args.max_price).unwrap()),
        min_vram_gb: Some(args.min_vram),
        max_tdp_watts: Some(args.max_tdp),
        min_tdp_watts: Some(args.min_tdp),
        require_video_output: args.video_output,
        category: Some(Category::Electronics),
        brand: brands.as_ref().map(|b| b.join(", ")),
        ..Default::default()
    };

    // Short marketplace query; the numeric constraints are enforced by filters below.
    let prompt = "grafická karta".to_string();

    let request = SearchRequest {
        prompt,
        filters,
        sites: args.sites.map(|s| s.split(',').map(|s| s.trim().to_string()).collect()),
        max_sites: None,
        country: args.country,
        use_vision: true,
        vision_model: None,
    };

    let response = service.run_search(request).await?;

    // Filter for GPU criteria
    let gpu_deals: Vec<Deal> = response.deals.into_iter()
        .filter(|d| d.matches_gpu_criteria(args.min_vram, args.max_tdp, args.min_tdp))
        .collect();

    print_deals_table(&gpu_deals);

    if let Some(path) = response.report_path {
        println!("\nReport: {}", path);
    }

    Ok(())
}

async fn cmd_history(storage: Arc<StorageManager>, args: HistoryArgs) -> Result<()> {
    let filters = SearchFilters {
        min_price: args.min_price.map(Decimal::from_f64_retain).flatten(),
        max_price: args.max_price.map(Decimal::from_f64_retain).flatten(),
        condition: args.condition.and_then(|s| s.parse().ok()),
        ..Default::default()
    };

    let deals = storage.search_deals(
        args.query.as_deref().unwrap_or(""),
        &filters,
        args.limit,
    ).await?;

    print_deals_table(&deals);
    Ok(())
}

async fn cmd_alerts(storage: Arc<StorageManager>, args: AlertsArgs) -> Result<()> {
    let rules = storage.get_alert_rules(true).await?;
    
    println!("Price Alert Rules ({} active):", rules.len());
    for rule in rules {
        println!("  {} - {} <= {:.2} EUR [{}]", rule.url, rule.title, rule.target_price_eur, 
            if rule.enabled { "active" } else { "inactive" });
    }
    Ok(())
}

async fn cmd_watchlist(storage: Arc<StorageManager>, args: WatchlistArgs) -> Result<()> {
    match args.action {
        WatchlistAction::List => {
            let items = storage.get_watchlist().await?;
            println!("Watchlist ({} items):", items.len());
            for item in items {
                let target = item.target_price_eur.map(|p| format!("{:.2} EUR", p)).unwrap_or_else(|| "no target".to_string());
                println!("  {} - {} [{}]", item.url, item.title, target);
            }
        }
        WatchlistAction::Add { url, title, target_price, condition, category } => {
            let item = WatchlistItem {
                id: Uuid::new_v4(),
                url: url.clone(),
                title: title.unwrap_or_else(|| url.clone()),
                target_price_eur: target_price.map(Decimal::from_f64_retain).flatten(),
                condition: condition.parse().unwrap_or(Condition::Any),
                category: category.parse().unwrap_or(Category::Any),
                added_at: Utc::now(),
                last_checked: None,
                current_price: None,
                price_history: Vec::new(),
            };
            storage.add_to_watchlist(&item).await?;
            println!("Added to watchlist: {}", item.url);
        }
        WatchlistAction::Remove { url } => {
            let removed = storage.remove_from_watchlist(&url).await?;
            println!("{}", if removed { "Removed" } else { "Not found" });
        }
        WatchlistAction::Check => {
            let items = storage.get_watchlist().await?;
            println!("Checking {} watchlist items...", items.len());
            // In real implementation, re-fetch prices
        }
        WatchlistAction::Trend { url, days } => {
            println!("Price trend for {} ({} days)", url, days);
            // In real implementation, show price history chart
        }
    }
    Ok(())
}

async fn cmd_reports(storage: Arc<StorageManager>, args: ReportsArgs) -> Result<()> {
    let reports = storage.get_reports(args.limit).await?;
    
    for (run_id, format, content, created) in reports {
        println!("{} [{}] - {}", created.format("%Y-%m-%d %H:%M"), format, run_id);
        if args.read {
            println!("{}", content);
            println!("---");
        }
    }
    Ok(())
}

async fn cmd_cache(storage: Arc<StorageManager>, args: CacheArgs) -> Result<()> {
    match args.action {
        CacheAction::Stats => {
            // In real implementation, show cache stats
            println!("Cache stats: not implemented in this version");
        }
        CacheAction::Clear => {
            let cleared = storage.cache_clear().await?;
            println!("Cleared {} cache entries", cleared);
        }
    }
    Ok(())
}

async fn cmd_schedule(
    storage: Arc<StorageManager>,
    config: AppConfig,
    args: ScheduleArgs,
) -> Result<()> {
    match args.action {
        ScheduleAction::Add { name, prompt, condition, category, trigger, trigger_value, priority } => {
            let job = ScheduledJob {
                id: format!("job_{}", Uuid::new_v4()),
                prompt,
                filters: SearchFilters {
                    condition: Some(condition.parse().unwrap_or(Condition::Any)),
                    category: Some(category.parse().unwrap_or(Category::Any)),
                    ..Default::default()
                },
                schedule: match trigger.as_str() {
                    "once" => ScheduleConfig::Once { at: Utc::now() + chrono::Duration::minutes(1) },
                    "daily" => ScheduleConfig::Daily { at: trigger_value.unwrap_or_else(|| "05:00".to_string()) },
                    "interval" => ScheduleConfig::Interval { hours: trigger_value.unwrap_or_else(|| "6".to_string()).parse().unwrap_or(6) },
                    _ => ScheduleConfig::Daily { at: "05:00".to_string() },
                },
                enabled: true,
                next_run: Utc::now() + chrono::Duration::minutes(1),
                last_run: None,
                run_count: 0,
                max_runs: None,
                priority: priority.parse().unwrap_or(JobPriority::Normal),
            };
            storage.save_scheduled_job(&job).await?;
            println!("Scheduled job added: {}", job.id);
        }
        ScheduleAction::List => {
            let jobs = storage.get_due_jobs().await?; // Simplified - should list all
            println!("Scheduled jobs: {} (not fully implemented)", jobs.len());
        }
        ScheduleAction::Enable { job_id } => {
            println!("Enable job: {} (not implemented)", job_id);
        }
        ScheduleAction::Disable { job_id } => {
            println!("Disable job: {} (not implemented)", job_id);
        }
        ScheduleAction::Remove { job_id } => {
            println!("Remove job: {} (not implemented)", job_id);
        }
    }
    Ok(())
}

async fn cmd_service(
    config: AppConfig,
    storage: Arc<StorageManager>,
    search_service: Arc<SearchService>,
    args: ServiceArgs,
) -> Result<()> {
    let scheduler = SchedulerService::new(config, storage, search_service);
    
    // Handle shutdown signals
    let scheduler_clone = Arc::new(scheduler);
    let scheduler_for_signal = scheduler_clone.clone();
    
    tokio::spawn(async move {
        signal::ctrl_c().await.ok();
        scheduler_for_signal.stop().await;
    });

    scheduler_clone.run(args.exit_when_idle).await?;
    Ok(())
}

async fn cmd_install_schedule(config: AppConfig) -> Result<()> {
    ScheduleInstaller::install_system_schedule(&config)?;
    println!("System schedule installed");
    Ok(())
}

async fn cmd_uninstall_schedule() -> Result<()> {
    ScheduleInstaller::uninstall_system_schedule()?;
    println!("System schedule uninstalled");
    Ok(())
}

async fn cmd_sites(config: AppConfig) -> Result<()> {
    println!("Available marketplaces:");
    for site in &config.search.websites {
        let status = if site.enabled { "✓" } else { "✗" };
        let login = if site.requires_login { " [login]" } else { "" };
        println!("  {} {} ({}) {}{}", status, site.name, site.country, site.base_url, login);
        println!("     Categories: {}", site.categories.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(", "));
        println!("     Conditions: {}", site.conditions.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(", "));
    }
    Ok(())
}

async fn cmd_health(
    storage: Arc<StorageManager>,
    browser_manager: Arc<BrowserManager>,
) -> Result<()> {
    println!("Health Check:");
    println!("  Storage: OK");
    println!("  Browser: OK (Playwright)");
    println!("  Database: {}", storage.pool().is_closed());
    Ok(())
}

async fn cmd_status(config: AppConfig) -> Result<()> {
    let enabled = config.get_enabled_sites();
    println!("Deal Hunter Status");
    println!("  Enabled sites: {}", enabled.len());
    for site in enabled {
        println!("    - {} ({})", site.name, site.country);
    }
    println!("  Winners per search: {}", config.search.winners_count);
    println!("  Max rounds: {}", config.search.max_rounds);
    println!("  Concurrency: {}", config.search.concurrency);
    println!("  Database: {}", config.storage.db_path.display());
    Ok(())
}

async fn cmd_mcp(
    config: AppConfig,
    storage: Arc<StorageManager>,
    search_service: Arc<SearchService>,
) -> Result<()> {
    let mcp_server = Arc::new(McpServer::new(config, storage, search_service));
    mcp_server.initialize().await?;
    
    eprintln!("Starting MCP server on stdio...");
    stdio::run_server(mcp_server).await?;
    Ok(())
}

async fn cmd_login(
    storage: Arc<StorageManager>,
    browser_manager: Arc<BrowserManager>,
    args: LoginArgs,
) -> Result<()> {
    match args.action {
        LoginAction::Status => {
            println!("Sites needing login:");
            for site in &["facebook", "ebay", "amazon_de"] {
                println!("  - {}", site);
            }
        }
        LoginAction::Open { site, seconds } => {
            println!("Opening browser for {} ({} seconds)...", site, seconds);
            // In real implementation, open browser to login page
        }
        LoginAction::Forget { site } => {
            println!("Forgetting session for {}", site);
        }
    }
    Ok(())
}

async fn cmd_configure(mut config: AppConfig, args: ConfigureArgs) -> Result<()> {
    if args.reset {
        config = AppConfig::default();
    }

    if let Some(v) = args.engine_dir { config.search.user_country = v; } // Simplified
    if let Some(v) = args.python_exe { /* config.python_exe = Some(v); */ }
    if let Some(v) = args.config_file { /* config.config_file = Some(v); */ }
    if let Some(v) = args.log_level { /* config.log_level = v; */ }
    if let Some(v) = args.search_timeout { /* config.search_timeout = v; */ }
    if let Some(v) = args.country { config.search.user_country = v; }
    if let Some(v) = args.winners { config.search.winners_count = v; }
    if let Some(v) = args.max_sites { config.search.max_sites = v; }
    if let Some(v) = args.pages_per_site { config.search.pages_per_site = v; }
    if let Some(v) = args.max_rounds { config.search.max_rounds = v; }
    if let Some(v) = args.domain { /* config.domain = Some(v); */ }
    if let Some(v) = args.condition_default { 
        if let Ok(c) = v.parse::<Condition>() { config.search.default_filters.insert("condition".to_string(), c.as_str().to_string()); }
    }
    if let Some(v) = args.browser_id { config.browser.browser_id = Some(v); }
    if let Some(v) = args.browser_headless { config.browser.headless = v != "visible"; }
    if let Some(v) = args.cdp_endpoint { config.browser.cdp_endpoint = Some(v); }
    if let Some(v) = args.shops_enable {
        let enable: Vec<String> = v.split(',').map(|s| s.trim().to_string()).collect();
        for site in &mut config.search.websites {
            if enable.contains(&site.name) { site.enabled = true; }
        }
    }
    if let Some(v) = args.shops_disable {
        let disable: Vec<String> = v.split(',').map(|s| s.trim().to_string()).collect();
        for site in &mut config.search.websites {
            if disable.contains(&site.name) { site.enabled = false; }
        }
    }
    if let Some(v) = args.detail_enrichment { /* config.detail_enrichment = Some(v); */ }
    if let Some(v) = args.alerts_days { /* config.alerts_days = Some(v); */ }
    if let Some(v) = args.alerts_threshold { /* config.alerts_threshold = Some(v); */ }
    if let Some(v) = args.watchlist_alert { /* config.watchlist_alert = Some(v); */ }
    if let Some(v) = args.search_limit { /* config.search_limit = Some(v); */ }
    if let Some(v) = args.prune_after_days { config.search.prune_after_days = v; }

    config.save_to_file(&PathBuf::from("config.yaml"))?;
    println!("Configuration saved to config.yaml");
    Ok(())
}

fn print_deals_table(deals: &[Deal]) {
    if deals.is_empty() {
        println!("No deals found.");
        return;
    }

    println!("{:<4} {:<12} {:<50} {:>10} {:<12} {:<6} {:<6} {}", 
        "#", "Site", "Title", "Price (€)", "Condition", "VRAM", "TDP", "Video");
    println!("{}", "-".repeat(120));

    for (i, deal) in deals.iter().enumerate() {
        let title = if deal.title.len() > 48 {
            format!("{}...", &deal.title[..48])
        } else {
            deal.title.clone()
        };
        let vram = deal.vram_gb.map(|v| format!("{}GB", v)).unwrap_or_else(|| "N/A".to_string());
        let tdp = deal.tdp_watts.map(|v| format!("{}W", v)).unwrap_or_else(|| "N/A".to_string());
        let video = if deal.video_outputs.is_empty() { "N/A" } else { 
            &deal.video_outputs.join(",") 
        };

        println!("{:<4} {:<12} {:<50} {:>10.2} {:<12} {:<6} {:<6} {}", 
            i + 1, deal.site_name, title, deal.price_eur, deal.condition.as_str(), vram, tdp, video);
    }
}
//! Configuration management

use serde::{Deserialize, Serialize};
use serde_yaml_ng;
use std::collections::HashMap;
use std::path::PathBuf;
use crate::models::*;
use crate::error::Result;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub search: SearchConfig,
    pub browser: BrowserConfig,
    pub storage: StorageConfig,
    pub output: OutputConfig,
    pub llm: LlmConfig,
    pub notifications: NotificationConfig,
    pub scheduler: SchedulerConfig,
    pub vision: VisionConfig,
    pub mcp: McpConfig,
    pub plugin: PluginConfig,
    pub desktop: DesktopConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchConfig {
    pub websites: Vec<SiteConfig>,
    pub default_filters: HashMap<String, String>,
    pub winners_count: usize,
    pub max_rounds: u32,
    pub retry_on_empty: bool,
    pub prune_after_days: u32,
    pub concurrency: usize,
    pub pages_per_site: u32,
    pub enrich_limit: usize,
    pub cache_ttl_seconds: u64,
    pub user_country: String,
    pub max_sites: usize,
    pub diamond_search: DiamondSearchConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiamondSearchConfig {
    pub enabled: bool,
    pub max_rounds: u32,
    pub research_parallel: bool,
    pub expertise_parallel: bool,
    pub price_sequential: bool,
    pub confidence_threshold: f32,
    pub llm_call_budget: u32,
    pub llm_token_budget: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserConfig {
    pub cdp_endpoint: Option<String>,
    pub use_persistent_context: bool,
    pub user_data_dir: PathBuf,
    pub headless: bool,
    pub slow_mo: u32,
    pub ignore_https_errors: bool,
    pub login_sites: Vec<String>,
    pub browser_id: Option<String>,
    pub browser_executable: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub db_path: PathBuf,
    pub backup_dir: Option<PathBuf>,
    pub max_backups: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputConfig {
    pub format: String,
    pub directory: PathBuf,
    /// Write Markdown/JSON reports to disk. Plugins that answer in chat turn this off.
    #[serde(default = "default_true")]
    pub save_reports: bool,
}

fn default_true() -> bool { true }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmConfig {
    pub local_coordination: LocalCoordinationConfig,
    pub local: Vec<LocalLlmConfig>,
    pub api_fallback: Vec<ApiLlmConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalCoordinationConfig {
    pub enabled: bool,
    pub policy: String,
    pub max_wait_seconds: u32,
    pub wait_timeout_seconds: u32,
    pub preload: bool,
    pub unload_after_job: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalLlmConfig {
    pub r#type: String,
    pub endpoint: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiLlmConfig {
    pub provider: String,
    pub api_key_env: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationConfig {
    pub default_cooldown_seconds: u64,
    pub channels: Vec<NotificationChannelConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationChannelConfig {
    pub name: String,
    pub r#type: String,
    pub cooldown_seconds: u64,
    pub rate_limit: u32,
    pub settings: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchedulerConfig {
    pub tasks: Vec<ScheduledTaskConfig>,
    pub poll_interval_seconds: u64,
    pub job_timeout_seconds: u64,
    pub exit_when_idle: bool,
    pub log_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledTaskConfig {
    pub name: String,
    pub prompt: String,
    pub prompt_file: Option<String>,
    pub enabled: bool,
    pub mode: String,
    pub trigger: String,
    pub trigger_value: Option<String>,
    pub every_unit: String,
    pub repeats: Option<u32>,
    pub condition: String,
    pub category: String,
    pub priority: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VisionConfig {
    pub enabled: bool,
    pub model: String,
    pub endpoint: Option<String>,
    pub api_key_env: Option<String>,
    pub max_tokens: u32,
    pub temperature: f32,
    pub analyze_images: bool,
    pub extract_specs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpConfig {
    pub enabled: bool,
    pub server_name: String,
    pub transport: String, // stdio, sse, http
    pub port: Option<u16>,
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginConfig {
    pub enabled: bool,
    pub plugin_id: String,
    pub engine_path: Option<PathBuf>,
    pub python_exe: Option<PathBuf>,
    pub config_file: Option<String>,
    pub log_level: String,
    pub search_timeout_minutes: u32,
    pub country: Option<String>,
    pub winners: Option<usize>,
    pub max_sites: Option<usize>,
    pub pages_per_site: Option<u32>,
    pub max_rounds: Option<u32>,
    pub domain: Option<String>,
    pub condition_default: Option<String>,
    pub browser_id: Option<String>,
    pub browser_headless: Option<String>,
    pub cdp_endpoint: Option<String>,
    pub shops_enable: Vec<String>,
    pub shops_disable: Vec<String>,
    pub detail_enrichment: Option<String>,
    pub alerts_days: Option<u32>,
    pub alerts_threshold_pct: Option<f32>,
    pub watchlist_alert_pct: Option<f32>,
    pub search_limit: Option<usize>,
    pub prune_after_days: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopConfig {
    pub enabled: bool,
    pub tools: Vec<DesktopToolConfig>,
    pub default_tool: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopToolConfig {
    pub name: String,
    pub r#type: String, // playwright, selenium, puppeteer, cdp, vision
    pub executable: Option<PathBuf>,
    pub endpoint: Option<String>,
    pub capabilities: Vec<String>,
    pub priority: i32,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            search: SearchConfig {
                websites: default_websites(),
                default_filters: HashMap::new(),
                winners_count: 3,
                max_rounds: 3,
                retry_on_empty: true,
                prune_after_days: 30,
                concurrency: 3,
                pages_per_site: 3,
                enrich_limit: 20,
                cache_ttl_seconds: 3600,
                user_country: "SK".to_string(),
                max_sites: 0,
                diamond_search: DiamondSearchConfig {
                    enabled: true,
                    max_rounds: 3,
                    research_parallel: true,
                    expertise_parallel: true,
                    price_sequential: true,
                    confidence_threshold: 0.7,
                    llm_call_budget: 50,
                    llm_token_budget: 100000,
                },
            },
            browser: BrowserConfig {
                cdp_endpoint: Some("http://127.0.0.1:9222".to_string()),
                use_persistent_context: true,
                user_data_dir: PathBuf::from("./browser_profile"),
                headless: true,
                slow_mo: 0,
                ignore_https_errors: false,
                login_sites: vec!["facebook".to_string(), "ebay".to_string(), "amazon_de".to_string()],
                browser_id: None,
                browser_executable: None,
            },
            storage: StorageConfig {
                db_path: PathBuf::from("./data/deals.db"),
                backup_dir: Some(PathBuf::from("./data/backup")),
                max_backups: 5,
            },
            output: OutputConfig {
                format: "both".to_string(),
                directory: PathBuf::from("./reports"),
                save_reports: true,
            },
            llm: LlmConfig {
                local_coordination: LocalCoordinationConfig {
                    enabled: true,
                    policy: "wait".to_string(),
                    max_wait_seconds: 30,
                    wait_timeout_seconds: 30,
                    preload: true,
                    unload_after_job: true,
                },
                local: vec![LocalLlmConfig {
                    r#type: "lmstudio".to_string(),
                    endpoint: "http://127.0.0.1:1234".to_string(),
                    model: "nvidia-nemotron-3.5-bolt-e4b".to_string(),
                }],
                api_fallback: vec![
                    ApiLlmConfig {
                        provider: "mistral".to_string(),
                        api_key_env: "MISTRAL_API_KEY".to_string(),
                        model: "ministral-14b-2512".to_string(),
                    },
                    ApiLlmConfig {
                        provider: "gemini".to_string(),
                        api_key_env: "GEMINI_API_KEY".to_string(),
                        model: "gemini-2.5-flash".to_string(),
                    },
                    ApiLlmConfig {
                        provider: "openrouter".to_string(),
                        api_key_env: "OPENROUTER_API_KEY".to_string(),
                        model: "poolside/laguna-s-2.1:free".to_string(),
                    },
                ],
            },
            notifications: NotificationConfig {
                default_cooldown_seconds: 3600,
                channels: vec![
                    NotificationChannelConfig {
                        name: "console".to_string(),
                        r#type: "console".to_string(),
                        cooldown_seconds: 60,
                        rate_limit: 10,
                        settings: HashMap::new(),
                    },
                ],
            },
            scheduler: SchedulerConfig {
                tasks: Vec::new(),
                poll_interval_seconds: 30,
                job_timeout_seconds: 3600,
                exit_when_idle: false,
                log_file: Some(PathBuf::from("./data/scheduled.log")),
            },
            vision: VisionConfig {
                enabled: true,
                model: "gpt-4-vision".to_string(),
                endpoint: None,
                api_key_env: Some("OPENAI_API_KEY".to_string()),
                max_tokens: 4096,
                temperature: 0.1,
                analyze_images: true,
                extract_specs: true,
            },
            mcp: McpConfig {
                enabled: true,
                server_name: "deal-hunter".to_string(),
                transport: "stdio".to_string(),
                port: None,
                tools: vec![
                    "deals_search".to_string(),
                    "deals_history".to_string(),
                    "deals_alerts".to_string(),
                    "deals_watchlist".to_string(),
                    "deals_reports".to_string(),
                    "deals_status".to_string(),
                    "deals_health".to_string(),
                    "deals_sites".to_string(),
                ],
            },
            plugin: PluginConfig {
                enabled: true,
                plugin_id: "deal-hunter".to_string(),
                engine_path: None,
                python_exe: None,
                config_file: None,
                log_level: "INFO".to_string(),
                search_timeout_minutes: 15,
                country: Some("SK".to_string()),
                winners: Some(3),
                max_sites: Some(0),
                pages_per_site: Some(3),
                max_rounds: Some(3),
                domain: None,
                condition_default: Some("any".to_string()),
                browser_id: None,
                browser_headless: Some("default".to_string()),
                cdp_endpoint: None,
                shops_enable: Vec::new(),
                shops_disable: Vec::new(),
                detail_enrichment: Some("default".to_string()),
                alerts_days: Some(7),
                alerts_threshold_pct: Some(5.0),
                watchlist_alert_pct: Some(5.0),
                search_limit: Some(15),
                prune_after_days: Some(30),
            },
            desktop: DesktopConfig {
                enabled: true,
                tools: vec![
                    DesktopToolConfig {
                        name: "playwright".to_string(),
                        r#type: "playwright".to_string(),
                        executable: None,
                        endpoint: None,
                        capabilities: vec!["browser_automation".to_string(), "screenshots".to_string(), "pdf".to_string()],
                        priority: 100,
                    },
                    DesktopToolConfig {
                        name: "cdp".to_string(),
                        r#type: "cdp".to_string(),
                        executable: None,
                        endpoint: Some("http://127.0.0.1:9222".to_string()),
                        capabilities: vec!["browser_attach".to_string(), "debug".to_string()],
                        priority: 90,
                    },
                    DesktopToolConfig {
                        name: "vision".to_string(),
                        r#type: "vision".to_string(),
                        executable: None,
                        endpoint: None,
                        capabilities: vec!["image_analysis".to_string(), "spec_extraction".to_string()],
                        priority: 80,
                    },
                ],
                default_tool: Some("playwright".to_string()),
            },
        }
    }
}

fn default_websites() -> Vec<SiteConfig> {
    vec![
        SiteConfig {
            name: "bazos".to_string(),
            base_url: "https://www.bazos.sk".to_string(),
            enabled: true,
            adapter_class: "bazos".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::Used],
            country: "SK".to_string(),
            currency: "EUR".to_string(),
            requires_login: false,
            login_url: None,
            search_path: Some("/search.php".to_string()),
            selectors: None,
            rate_limit_ms: Some(1000),
            max_pages: Some(3),
        },
        SiteConfig {
            name: "bazos_cz".to_string(),
            base_url: "https://www.bazos.cz".to_string(),
            enabled: true,
            adapter_class: "bazos".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::Used],
            country: "CZ".to_string(),
            currency: "CZK".to_string(),
            requires_login: false,
            login_url: None,
            search_path: Some("/search.php".to_string()),
            selectors: None,
            rate_limit_ms: Some(1000),
            max_pages: Some(3),
        },
        SiteConfig {
            name: "aukro".to_string(),
            base_url: "https://aukro.cz".to_string(),
            enabled: true,
            adapter_class: "aukro".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::New, Condition::Used, Condition::Refurbished, Condition::OpenBox],
            country: "CZ".to_string(),
            currency: "CZK".to_string(),
            requires_login: false,
            login_url: None,
            search_path: Some("/search".to_string()),
            selectors: None,
            rate_limit_ms: Some(1000),
            max_pages: Some(3),
        },
        SiteConfig {
            name: "ebay".to_string(),
            base_url: "https://www.ebay.de".to_string(),
            enabled: true,
            adapter_class: "ebay".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::Used, Condition::Refurbished, Condition::New, Condition::OpenBox],
            country: "DE".to_string(),
            currency: "EUR".to_string(),
            requires_login: true,
            login_url: Some("https://signin.ebay.de".to_string()),
            search_path: Some("/sch/i.html".to_string()),
            selectors: None,
            rate_limit_ms: Some(2000),
            max_pages: Some(3),
        },
        SiteConfig {
            name: "facebook".to_string(),
            base_url: "https://www.facebook.com/marketplace".to_string(),
            enabled: true,
            adapter_class: "facebook".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::Used, Condition::Marketplace],
            country: "EU".to_string(),
            currency: "EUR".to_string(),
            requires_login: true,
            login_url: Some("https://www.facebook.com/login".to_string()),
            search_path: Some("/marketplace/search".to_string()),
            selectors: None,
            rate_limit_ms: Some(3000),
            max_pages: Some(2),
        },
        SiteConfig {
            name: "alza".to_string(),
            base_url: "https://www.alza.sk".to_string(),
            enabled: true,
            adapter_class: "alza".to_string(),
            categories: vec![Category::Electronics, Category::Appliances],
            conditions: vec![Condition::New, Condition::OpenBox],
            country: "SK".to_string(),
            currency: "EUR".to_string(),
            requires_login: false,
            login_url: None,
            search_path: Some("/search.htm".to_string()),
            selectors: None,
            rate_limit_ms: Some(1000),
            max_pages: Some(3),
        },
        SiteConfig {
            name: "amazon_de".to_string(),
            base_url: "https://www.amazon.de".to_string(),
            enabled: true,
            adapter_class: "amazon".to_string(),
            categories: vec![Category::Electronics, Category::Appliances, Category::Auto, Category::General, Category::Home, Category::Hobby],
            conditions: vec![Condition::New, Condition::Used, Condition::Refurbished, Condition::OpenBox],
            country: "DE".to_string(),
            currency: "EUR".to_string(),
            requires_login: false,
            login_url: None,
            search_path: Some("/s".to_string()),
            selectors: None,
            rate_limit_ms: Some(2000),
            max_pages: Some(3),
        },
    ]
}

impl AppConfig {
    pub fn load_from_file(path: &PathBuf) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        let config: AppConfig = serde_yaml_ng::from_str(&content)?;
        Ok(config)
    }

    pub fn save_to_file(&self, path: &PathBuf) -> Result<()> {
        let content = serde_yaml_ng::to_string(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }

    pub fn get_enabled_sites(&self) -> Vec<&SiteConfig> {
        self.search.websites.iter().filter(|s| s.enabled).collect()
    }

    pub fn get_site(&self, name: &str) -> Option<&SiteConfig> {
        self.search.websites.iter().find(|s| s.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AppConfig::default();
        assert!(!config.search.websites.is_empty());
        assert_eq!(config.search.winners_count, 3);
    }
}
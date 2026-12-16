//! Error types for Deal Hunter

use thiserror::Error;

#[derive(Error, Debug)]
pub enum DealHunterError {
    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Storage error: {0}")]
    Storage(#[from] sqlx::Error),

    #[error("Network error: {0}")]
    Network(#[from] reqwest::Error),

    #[error("Parsing error: {0}")]
    Parsing(String),

    #[error("Browser error: {0}")]
    Browser(String),

    #[error("Adapter error: {0}")]
    Adapter(String),

    #[error("Search error: {0}")]
    Search(String),

    #[error("Scheduler error: {0}")]
    Scheduler(String),

    #[error("MCP error: {0}")]
    Mcp(String),

    #[error("Plugin error: {0}")]
    Plugin(String),

    #[error("Vision model error: {0}")]
    Vision(String),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("URL parse error: {0}")]
    UrlParse(#[from] url::ParseError),

    #[error("Regex error: {0}")]
    Regex(#[from] regex::Error),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),

    #[error("Base64 decode error: {0}")]
    Base64Decode(#[from] base64::DecodeError),

    #[error("Task join error: {0}")]
    TaskJoin(#[from] tokio::task::JoinError),

    #[error("Migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("Other error: {0}")]
    Other(#[from] anyhow::Error),
}

pub type Result<T> = std::result::Result<T, DealHunterError>;
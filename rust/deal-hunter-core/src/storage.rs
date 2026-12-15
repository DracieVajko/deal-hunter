//! Storage layer for deals, history, watchlist, alerts

use sqlx::{SqlitePool, Row};
use sqlx::sqlite::SqlitePoolOptions;
use chrono::{DateTime, Utc};
use uuid::Uuid;
use rust_decimal::Decimal;
use std::path::PathBuf;
use crate::models::*;
use crate::error::Result;

pub struct StorageManager {
    pool: SqlitePool,
}

impl StorageManager {
    pub async fn new(db_path: &PathBuf) -> Result<Self> {
        // Ensure parent directory exists
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        // sqlx 0.9 no longer creates a missing SQLite file implicitly.
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true);
        let pool = SqlitePoolOptions::new()
            .connect_with(options)
            .await?;
        
        // Run migrations
        sqlx::migrate!("./migrations").run(&pool).await?;

        Ok(Self { pool })
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    // ===== Deals =====

    pub async fn save_deal(&self, deal: &Deal, run_id: &str) -> Result<()> {
        let id = deal.id.to_string();
        let url = deal.url.clone();
        let title = deal.title.clone();
        let description = deal.description.clone();
        let price = deal.price.to_string();
        let currency = deal.currency.clone();
        let price_eur = deal.price_eur.to_string();
        let shipping_cost_eur = deal.shipping_cost_eur.map(|v| v.to_string());
        let shipping_type = deal.shipping_type as i32;
        let condition = deal.condition as i32;
        let category = deal.category as i32;
        let seller_type = deal.seller_type.map(|v| v as i32);
        let location = deal.location.clone();
        let site_name = deal.site_name.clone();
        let site_url = deal.site_url.clone();
        let images = serde_json::to_string(&deal.images)?;
        let metadata = serde_json::to_string(&deal.metadata)?;
        let found_at = deal.found_at;
        let expires_at = deal.expires_at;
        let relevance_score = deal.relevance_score;
        let vram_gb = deal.vram_gb.map(|v| v as i32);
        let tdp_watts = deal.tdp_watts.map(|v| v as i32);
        let video_outputs = serde_json::to_string(&deal.video_outputs)?;
        let run_id = run_id.to_string();

        sqlx::query(
            r#"
            INSERT INTO deals (
                id, url, title, description, price, currency, price_eur,
                shipping_cost_eur, shipping_type, condition, category,
                seller_type, location, site_name, site_url, images,
                metadata, found_at, expires_at, relevance_score,
                vram_gb, tdp_watts, video_outputs, run_id
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            ON CONFLICT(url) DO UPDATE SET
                title = excluded.title,
                description = excluded.description,
                price = excluded.price,
                currency = excluded.currency,
                price_eur = excluded.price_eur,
                shipping_cost_eur = excluded.shipping_cost_eur,
                shipping_type = excluded.shipping_type,
                condition = excluded.condition,
                category = excluded.category,
                seller_type = excluded.seller_type,
                location = excluded.location,
                site_name = excluded.site_name,
                site_url = excluded.site_url,
                images = excluded.images,
                metadata = excluded.metadata,
                found_at = excluded.found_at,
                expires_at = excluded.expires_at,
                relevance_score = excluded.relevance_score,
                vram_gb = excluded.vram_gb,
                tdp_watts = excluded.tdp_watts,
                video_outputs = excluded.video_outputs,
                run_id = excluded.run_id
            "#,
        )
        .bind(id)
        .bind(url)
        .bind(title)
        .bind(description)
        .bind(price)
        .bind(currency)
        .bind(price_eur)
        .bind(shipping_cost_eur)
        .bind(shipping_type)
        .bind(condition)
        .bind(category)
        .bind(seller_type)
        .bind(location)
        .bind(site_name)
        .bind(site_url)
        .bind(images)
        .bind(metadata)
        .bind(found_at)
        .bind(expires_at)
        .bind(relevance_score)
        .bind(vram_gb)
        .bind(tdp_watts)
        .bind(video_outputs)
        .bind(run_id)
        .execute(&self.pool).await?;

        Ok(())
    }

    pub async fn get_deal(&self, id: &DealId) -> Result<Option<Deal>> {
        let row = sqlx::query("SELECT * FROM deals WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool).await?;

        Ok(row.map(|r| row_to_deal(&r)))
    }

    pub async fn get_deal_by_url(&self, url: &str) -> Result<Option<Deal>> {
        let row = sqlx::query("SELECT * FROM deals WHERE url = ?")
            .bind(url)
            .fetch_optional(&self.pool).await?;

        Ok(row.map(|r| row_to_deal(&r)))
    }

    pub async fn list_deals(
        &self,
        filters: &SearchFilters,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<Deal>> {
        let mut query = String::from("SELECT * FROM deals WHERE 1=1");
        let mut params: Vec<String> = Vec::new();

        if let Some(min_price) = &filters.min_price {
            query.push_str(" AND price_eur >= ?");
            params.push(min_price.to_string());
        }
        if let Some(max_price) = &filters.max_price {
            query.push_str(" AND price_eur <= ?");
            params.push(max_price.to_string());
        }
        if let Some(condition) = &filters.condition {
            if *condition != Condition::Any {
                query.push_str(" AND condition = ?");
                params.push((*condition as i32).to_string());
            }
        }
        if let Some(category) = &filters.category {
            if *category != Category::Any {
                query.push_str(" AND category = ?");
                params.push((*category as i32).to_string());
            }
        }
        if let Some(brand) = &filters.brand {
            query.push_str(" AND (title LIKE ? OR description LIKE ?)");
            let pattern = format!("%{}%", brand);
            params.push(pattern.clone());
            params.push(pattern);
        }
        if let Some(location) = &filters.location {
            query.push_str(" AND location LIKE ?");
            params.push(format!("%{}%", location));
        }

        query.push_str(" ORDER BY found_at DESC LIMIT ? OFFSET ?");
        params.push((limit as i64).to_string());
        params.push((offset as i64).to_string());

        let mut q = sqlx::query(sqlx::AssertSqlSafe(query));
        for param in params {
            q = q.bind(param);
        }
        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| row_to_deal(&r)).collect())
    }

    pub async fn search_deals(
        &self,
        query: &str,
        filters: &SearchFilters,
        limit: usize,
    ) -> Result<Vec<Deal>> {
        let mut sql = String::from(
            "SELECT * FROM deals WHERE (title LIKE ? OR description LIKE ?) AND 1=1"
        );
        let search_pattern = format!("%{}%", query);

        if let Some(max_price) = &filters.max_price {
            sql.push_str(" AND price_eur <= ?");
        }
        if let Some(min_vram) = &filters.min_vram_gb {
            sql.push_str(" AND (vram_gb >= ? OR title LIKE ?)");
        }
        if let Some(max_tdp) = &filters.max_tdp_watts {
            sql.push_str(" AND (tdp_watts <= ? OR title LIKE ?)");
        }
        if filters.require_video_output {
            sql.push_str(" AND (video_outputs != '[]' OR title LIKE ?)");
        }

        sql.push_str(" ORDER BY price_eur ASC LIMIT ?");

        let mut q = sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(&search_pattern)
            .bind(&search_pattern);

        if let Some(max_price) = &filters.max_price {
            q = q.bind(max_price.to_string());
        }
        if let Some(min_vram) = &filters.min_vram_gb {
            q = q.bind((*min_vram as i32).to_string());
            q = q.bind(format!("%{}gb%", min_vram));
        }
        if let Some(max_tdp) = &filters.max_tdp_watts {
            q = q.bind((*max_tdp as i32).to_string());
            q = q.bind(format!("%{}w%", max_tdp));
        }
        if filters.require_video_output {
            q = q.bind("%hdmi%");
        }
        q = q.bind((limit as i64).to_string());

        let rows = q.fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| row_to_deal(&r)).collect())
    }

    pub async fn delete_old_deals(&self, days: u32) -> Result<u64> {
        let cutoff = Utc::now() - chrono::Duration::days(days as i64);
        let result = sqlx::query(
            "DELETE FROM deals WHERE found_at < ?"
        )
        .bind(cutoff)
        .execute(&self.pool).await?;
        Ok(result.rows_affected())
    }

    // ===== Runs =====

    pub async fn create_run(
        &self,
        run_id: &str,
        prompt: &str,
        condition: &str,
        category: &str,
    ) -> Result<()> {
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO runs (id, prompt, condition, category, started_at, status) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(run_id)
        .bind(prompt)
        .bind(condition)
        .bind(category)
        .bind(now)
        .bind("running")
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn complete_run(
        &self,
        run_id: &str,
        deal_count: usize,
        new_count: usize,
        status: &str,
    ) -> Result<()> {
        let now = Utc::now();
        let deal_count_i32 = deal_count as i32;
        let new_count_i32 = new_count as i32;
        sqlx::query(
            "UPDATE runs SET completed_at = ?, deal_count = ?, new_count = ?, status = ? WHERE id = ?",
        )
        .bind(now)
        .bind(deal_count_i32)
        .bind(new_count_i32)
        .bind(status)
        .bind(run_id)
        .execute(&self.pool).await?;
        Ok(())
    }

    // ===== Price History =====

    pub async fn record_price_sighting(&self, deal: &Deal, run_id: &str) -> Result<()> {
        let now = Utc::now();
        // Resolve the stored id by URL: an upsert may have kept the original row id.
        let deal_id: String = sqlx::query_scalar("SELECT id FROM deals WHERE url = ?")
            .bind(&deal.url)
            .fetch_optional(&self.pool).await?
            .unwrap_or_else(|| deal.id.to_string());
        let price_eur = deal.price_eur.to_string();
        let currency = deal.currency.clone();
        let source = deal.site_name.clone();
        let run_id = run_id.to_string();

        sqlx::query(
            r#"
            INSERT INTO price_history (deal_id, price_eur, currency, source, run_id, timestamp)
            VALUES (?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(deal_id)
        .bind(price_eur)
        .bind(currency)
        .bind(source)
        .bind(run_id)
        .bind(now)
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_price_history(&self, deal_id: &DealId, days: u32) -> Result<Vec<PricePoint>> {
        let cutoff = Utc::now() - chrono::Duration::days(days as i64);
        let deal_id_str = deal_id.to_string();
        let rows = sqlx::query(
            "SELECT price_eur, currency, source, timestamp FROM price_history WHERE deal_id = ? AND timestamp > ? ORDER BY timestamp",
        )
        .bind(deal_id_str)
        .bind(cutoff)
        .fetch_all(&self.pool).await?;

        Ok(rows.into_iter().map(|r| PricePoint {
            price_eur: Decimal::from_str_exact(&r.get::<String, _>("price_eur")).unwrap_or_default(),
            timestamp: DateTime::<Utc>::from_naive_utc_and_offset(r.get("timestamp"), Utc),
            source: r.get("source"),
        }).collect())
    }

    // ===== Watchlist =====

    pub async fn add_to_watchlist(&self, item: &WatchlistItem) -> Result<()> {
        let id = item.id.to_string();
        let url = item.url.clone();
        let title = item.title.clone();
        let target_price_eur = item.target_price_eur.map(|v| v.to_string());
        let condition = item.condition as i32;
        let category = item.category as i32;
        let added_at = item.added_at;
        let last_checked = item.last_checked;
        let current_price = item.current_price.map(|v| v.to_string());
        let price_history = serde_json::to_string(&item.price_history)?;

        sqlx::query(
            r#"
            INSERT INTO watchlist (id, url, title, target_price_eur, condition, category, added_at, last_checked, current_price, price_history)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(id)
        .bind(url)
        .bind(title)
        .bind(target_price_eur)
        .bind(condition)
        .bind(category)
        .bind(added_at)
        .bind(last_checked)
        .bind(current_price)
        .bind(price_history)
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_watchlist(&self) -> Result<Vec<WatchlistItem>> {
        let rows = sqlx::query("SELECT * FROM watchlist").fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| row_to_watchlist_item(&r)).collect())
    }

    pub async fn remove_from_watchlist(&self, url: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM watchlist WHERE url = ?").bind(url).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_watchlist_price(&self, url: &str, price: Decimal, price_history: &[PricePoint]) -> Result<()> {
        let now = Utc::now();
        let price_str = price.to_string();
        let price_history_str = serde_json::to_string(price_history)?;
        sqlx::query(
            "UPDATE watchlist SET current_price = ?, last_checked = ?, price_history = ? WHERE url = ?",
        )
        .bind(price_str)
        .bind(now)
        .bind(price_history_str)
        .bind(url)
        .execute(&self.pool).await?;
        Ok(())
    }

    // ===== Alert Rules =====

    pub async fn save_alert_rule(&self, rule: &AlertRule) -> Result<()> {
        let id = rule.id.to_string();
        let url = rule.url.clone();
        let title = rule.title.clone();
        let target_price_eur = rule.target_price_eur.to_string();
        let condition = rule.condition as i32;
        let channels = serde_json::to_string(&rule.channels)?;
        let cooldown_minutes = rule.cooldown_minutes as i32;
        let enabled = rule.enabled;
        let created_at = rule.created_at;
        let last_triggered = rule.last_triggered;

        sqlx::query(
            r#"
            INSERT OR REPLACE INTO alert_rules (id, url, title, target_price_eur, condition, channels, cooldown_minutes, enabled, created_at, last_triggered)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(id)
        .bind(url)
        .bind(title)
        .bind(target_price_eur)
        .bind(condition)
        .bind(channels)
        .bind(cooldown_minutes)
        .bind(enabled)
        .bind(created_at)
        .bind(last_triggered)
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_alert_rules(&self, active_only: bool) -> Result<Vec<AlertRule>> {
        let query = if active_only {
            "SELECT * FROM alert_rules WHERE enabled = 1"
        } else {
            "SELECT * FROM alert_rules"
        };
        let rows = sqlx::query(query).fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| row_to_alert_rule(&r)).collect())
    }

    pub async fn remove_alert_rule(&self, url: &str) -> Result<bool> {
        let result = sqlx::query("DELETE FROM alert_rules WHERE url = ?").bind(url).execute(&self.pool).await?;
        Ok(result.rows_affected() > 0)
    }

    pub async fn update_alert_rule_triggered(&self, rule_id: &Uuid) -> Result<()> {
        let now = Utc::now();
        let rule_id_str = rule_id.to_string();
        sqlx::query(
            "UPDATE alert_rules SET last_triggered = ? WHERE id = ?",
        )
        .bind(now)
        .bind(rule_id_str)
        .execute(&self.pool).await?;
        Ok(())
    }

    // ===== Scheduled Jobs =====

    pub async fn save_scheduled_job(&self, job: &ScheduledJob) -> Result<()> {
        let id = job.id.clone();
        let prompt = job.prompt.clone();
        let filters = serde_json::to_string(&job.filters)?;
        let schedule = serde_json::to_string(&job.schedule)?;
        let enabled = job.enabled;
        let next_run = job.next_run;
        let last_run = job.last_run;
        let run_count = job.run_count as i32;
        let max_runs = job.max_runs.map(|v| v as i32);
        let priority = job.priority as i32;

        sqlx::query(
            r#"
            INSERT OR REPLACE INTO scheduled_jobs (id, prompt, filters, schedule, enabled, next_run, last_run, run_count, max_runs, priority)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(id)
        .bind(prompt)
        .bind(filters)
        .bind(schedule)
        .bind(enabled)
        .bind(next_run)
        .bind(last_run)
        .bind(run_count)
        .bind(max_runs)
        .bind(priority)
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_due_jobs(&self) -> Result<Vec<ScheduledJob>> {
        let now = Utc::now();
        let rows = sqlx::query("SELECT * FROM scheduled_jobs WHERE enabled = 1 AND next_run <= ?")
            .bind(now)
            .fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| row_to_scheduled_job(&r)).collect())
    }

    pub async fn update_job_next_run(&self, job_id: &str, next_run: DateTime<Utc>, run_count: u32) -> Result<()> {
        let now = Utc::now();
        let run_count_i32 = run_count as i32;
        sqlx::query(
            "UPDATE scheduled_jobs SET next_run = ?, last_run = ?, run_count = ? WHERE id = ?",
        )
        .bind(next_run)
        .bind(now)
        .bind(run_count_i32)
        .bind(job_id)
        .execute(&self.pool).await?;
        Ok(())
    }

    // ===== Reports =====

    pub async fn save_report(&self, run_id: &str, format: &str, content: &str) -> Result<()> {
        let now = Utc::now();
        sqlx::query(
            "INSERT INTO reports (run_id, format, content, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(run_id)
        .bind(format)
        .bind(content)
        .bind(now)
        .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn get_reports(&self, limit: usize) -> Result<Vec<(String, String, String, DateTime<Utc>)>> {
        let limit_i32 = limit as i32;
        let rows = sqlx::query(
            "SELECT run_id, format, content, created_at FROM reports ORDER BY created_at DESC LIMIT ?"
        )
        .bind(limit_i32)
        .fetch_all(&self.pool).await?;
        Ok(rows.into_iter().map(|r| (r.get("run_id"), r.get("format"), r.get("content"), DateTime::<Utc>::from_naive_utc_and_offset(r.get("created_at"), Utc))).collect())
    }

    // ===== Cache =====

    pub async fn cache_get(&self, key: &str) -> Result<Option<String>> {
        let now = Utc::now();
        let row = sqlx::query("SELECT value FROM cache WHERE key = ? AND expires_at > ?")
            .bind(key)
            .bind(now)
            .fetch_optional(&self.pool).await?;
        Ok(row.map(|r| r.get("value")))
    }

    pub async fn cache_set(&self, key: &str, value: &str, ttl_seconds: u64) -> Result<()> {
        let expires_at = Utc::now() + chrono::Duration::seconds(ttl_seconds as i64);
        sqlx::query("INSERT OR REPLACE INTO cache (key, value, expires_at) VALUES (?, ?, ?)")
            .bind(key)
            .bind(value)
            .bind(expires_at)
            .execute(&self.pool).await?;
        Ok(())
    }

    pub async fn cache_clear(&self) -> Result<u64> {
        let now = Utc::now();
        let result = sqlx::query("DELETE FROM cache WHERE expires_at <= ?")
            .bind(now)
            .execute(&self.pool).await?;
        Ok(result.rows_affected())
    }

    pub async fn backup_database(&self, backup_dir: &PathBuf) -> Result<PathBuf> {
        std::fs::create_dir_all(backup_dir)?;
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let backup_path = backup_dir.join(format!("deals_{}.db", timestamp));
        
        // Use SQLite backup API - just copy the file for now
        let db_filename = self.pool.connect_options().get_filename().to_path_buf();
        let db_filename = if db_filename.as_os_str().is_empty() {
            PathBuf::from("data/deals.db")
        } else {
            db_filename
        };
        std::fs::copy(db_filename, &backup_path)?;
        
        Ok(backup_path)
    }
}

// Helper functions to convert rows to models
fn row_to_deal(row: &sqlx::sqlite::SqliteRow) -> Deal {
    Deal {
        id: Uuid::parse_str(row.get("id")).unwrap_or_default(),
        url: row.get("url"),
        title: row.get("title"),
        description: row.get("description"),
        price: Decimal::from_str_exact(&row.get::<String, _>("price")).unwrap_or_default(),
        currency: row.get("currency"),
        price_eur: Decimal::from_str_exact(&row.get::<String, _>("price_eur")).unwrap_or_default(),
        shipping_cost_eur: row.get::<Option<String>, _>("shipping_cost_eur")
            .and_then(|s| Decimal::from_str_exact(&s).ok()),
        shipping_type: match row.get::<i32, _>("shipping_type") {
            0 => ShippingType::Free,
            1 => ShippingType::Paid,
            _ => ShippingType::Unknown,
        },
        condition: match row.get::<i32, _>("condition") {
            0 => Condition::New,
            1 => Condition::Used,
            2 => Condition::Refurbished,
            3 => Condition::OpenBox,
            4 => Condition::Marketplace,
            _ => Condition::Any,
        },
        category: match row.get::<i32, _>("category") {
            0 => Category::Electronics,
            1 => Category::Appliances,
            2 => Category::Auto,
            3 => Category::Home,
            4 => Category::Hobby,
            5 => Category::General,
            _ => Category::Any,
        },
        seller_type: row.get::<Option<i32>, _>("seller_type").map(|v| match v {
            0 => SellerType::Retailer,
            1 => SellerType::Marketplace,
            2 => SellerType::Classifieds,
            3 => SellerType::Auction,
            4 => SellerType::Private,
            _ => SellerType::Private,
        }),
        location: row.get("location"),
        site_name: row.get("site_name"),
        site_url: row.get("site_url"),
        images: serde_json::from_str(&row.get::<String, _>("images")).unwrap_or_default(),
        metadata: serde_json::from_str(&row.get::<String, _>("metadata")).unwrap_or_default(),
        found_at: row.get("found_at"),
        expires_at: row.get("expires_at"),
        relevance_score: row.get("relevance_score"),
        vram_gb: row.get::<Option<i32>, _>("vram_gb").map(|v| v as u32),
        tdp_watts: row.get::<Option<i32>, _>("tdp_watts").map(|v| v as u32),
        video_outputs: serde_json::from_str(&row.get::<String, _>("video_outputs")).unwrap_or_default(),
    }
}

fn row_to_watchlist_item(row: &sqlx::sqlite::SqliteRow) -> WatchlistItem {
    WatchlistItem {
        id: Uuid::parse_str(row.get("id")).unwrap_or_default(),
        url: row.get("url"),
        title: row.get("title"),
        target_price_eur: row.get::<Option<String>, _>("target_price_eur")
            .and_then(|s| Decimal::from_str_exact(&s).ok()),
        condition: match row.get::<i32, _>("condition") {
            0 => Condition::New,
            1 => Condition::Used,
            2 => Condition::Refurbished,
            3 => Condition::OpenBox,
            4 => Condition::Marketplace,
            _ => Condition::Any,
        },
        category: match row.get::<i32, _>("category") {
            0 => Category::Electronics,
            1 => Category::Appliances,
            2 => Category::Auto,
            3 => Category::Home,
            4 => Category::Hobby,
            5 => Category::General,
            _ => Category::Any,
        },
        added_at: row.get("added_at"),
        last_checked: row.get("last_checked"),
        current_price: row.get::<Option<String>, _>("current_price")
            .and_then(|s| Decimal::from_str_exact(&s).ok()),
        price_history: serde_json::from_str(&row.get::<String, _>("price_history")).unwrap_or_default(),
    }
}

fn row_to_alert_rule(row: &sqlx::sqlite::SqliteRow) -> AlertRule {
    AlertRule {
        id: Uuid::parse_str(row.get("id")).unwrap_or_default(),
        url: row.get("url"),
        title: row.get("title"),
        target_price_eur: Decimal::from_str_exact(&row.get::<String, _>("target_price_eur")).unwrap_or_default(),
        condition: match row.get::<i32, _>("condition") {
            0 => Condition::New,
            1 => Condition::Used,
            2 => Condition::Refurbished,
            3 => Condition::OpenBox,
            4 => Condition::Marketplace,
            _ => Condition::Any,
        },
        channels: serde_json::from_str(&row.get::<String, _>("channels")).unwrap_or_default(),
        cooldown_minutes: row.get::<i32, _>("cooldown_minutes") as u32,
        enabled: row.get("enabled"),
        created_at: row.get("created_at"),
        last_triggered: row.get("last_triggered"),
    }
}

fn row_to_scheduled_job(row: &sqlx::sqlite::SqliteRow) -> ScheduledJob {
    ScheduledJob {
        id: row.get("id"),
        prompt: row.get("prompt"),
        filters: serde_json::from_str(&row.get::<String, _>("filters")).unwrap_or_default(),
        schedule: serde_json::from_str(&row.get::<String, _>("schedule")).unwrap_or_default(),
        enabled: row.get("enabled"),
        next_run: row.get("next_run"),
        last_run: row.get("last_run"),
        run_count: row.get::<i32, _>("run_count") as u32,
        max_runs: row.get::<Option<i32>, _>("max_runs").map(|v| v as u32),
        priority: match row.get::<i32, _>("priority") {
            0 => JobPriority::Normal,
            1 => JobPriority::High,
            2 => JobPriority::Critical,
            _ => JobPriority::Normal,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn test_storage_creation() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");
        let storage = StorageManager::new(&db_path).await.unwrap();
        
        let deal = Deal::new(
            "https://example.com/1".to_string(),
            "Test GPU".to_string(),
            150.0,
            "EUR".to_string(),
            "test".to_string(),
        );
        
        storage.save_deal(&deal, "run_1").await.unwrap();
        let retrieved = storage.get_deal(&deal.id).await.unwrap();
        assert!(retrieved.is_some());
        assert_eq!(retrieved.unwrap().title, "Test GPU");
    }
}
-- Initial schema for Deal Hunter

CREATE TABLE IF NOT EXISTS deals (
    id TEXT PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    description TEXT,
    price TEXT NOT NULL,
    currency TEXT NOT NULL,
    price_eur TEXT NOT NULL,
    shipping_cost_eur TEXT,
    shipping_type INTEGER NOT NULL DEFAULT 2,
    condition INTEGER NOT NULL DEFAULT 5,
    category INTEGER NOT NULL DEFAULT 6,
    seller_type INTEGER,
    location TEXT,
    site_name TEXT NOT NULL,
    site_url TEXT,
    images TEXT NOT NULL DEFAULT '[]',
    metadata TEXT NOT NULL DEFAULT '{}',
    found_at DATETIME NOT NULL,
    expires_at DATETIME,
    relevance_score REAL,
    vram_gb INTEGER,
    tdp_watts INTEGER,
    video_outputs TEXT NOT NULL DEFAULT '[]',
    run_id TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_deals_site_name ON deals(site_name);
CREATE INDEX IF NOT EXISTS idx_deals_found_at ON deals(found_at);
CREATE INDEX IF NOT EXISTS idx_deals_price_eur ON deals(price_eur);
CREATE INDEX IF NOT EXISTS idx_deals_condition ON deals(condition);
CREATE INDEX IF NOT EXISTS idx_deals_category ON deals(category);
CREATE INDEX IF NOT EXISTS idx_deals_vram_gb ON deals(vram_gb);
CREATE INDEX IF NOT EXISTS idx_deals_tdp_watts ON deals(tdp_watts);
CREATE INDEX IF NOT EXISTS idx_deals_run_id ON deals(run_id);

CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY,
    prompt TEXT NOT NULL,
    condition TEXT NOT NULL,
    category TEXT NOT NULL,
    started_at DATETIME NOT NULL,
    completed_at DATETIME,
    deal_count INTEGER NOT NULL DEFAULT 0,
    new_count INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'running'
);

CREATE INDEX IF NOT EXISTS idx_runs_started_at ON runs(started_at);

CREATE TABLE IF NOT EXISTS price_history (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    deal_id TEXT NOT NULL,
    price_eur TEXT NOT NULL,
    currency TEXT NOT NULL,
    source TEXT NOT NULL,
    run_id TEXT NOT NULL,
    timestamp DATETIME NOT NULL,
    FOREIGN KEY (deal_id) REFERENCES deals(id)
);

CREATE INDEX IF NOT EXISTS idx_price_history_deal_id ON price_history(deal_id);
CREATE INDEX IF NOT EXISTS idx_price_history_timestamp ON price_history(timestamp);

CREATE TABLE IF NOT EXISTS watchlist (
    id TEXT PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    target_price_eur TEXT,
    condition INTEGER NOT NULL DEFAULT 5,
    category INTEGER NOT NULL DEFAULT 6,
    added_at DATETIME NOT NULL,
    last_checked DATETIME,
    current_price TEXT,
    price_history TEXT NOT NULL DEFAULT '[]'
);

CREATE INDEX IF NOT EXISTS idx_watchlist_url ON watchlist(url);

CREATE TABLE IF NOT EXISTS alert_rules (
    id TEXT PRIMARY KEY,
    url TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    target_price_eur TEXT NOT NULL,
    condition INTEGER NOT NULL DEFAULT 5,
    channels TEXT NOT NULL DEFAULT '[]',
    cooldown_minutes INTEGER NOT NULL DEFAULT 60,
    enabled BOOLEAN NOT NULL DEFAULT 1,
    created_at DATETIME NOT NULL,
    last_triggered DATETIME
);

CREATE INDEX IF NOT EXISTS idx_alert_rules_url ON alert_rules(url);

CREATE TABLE IF NOT EXISTS scheduled_jobs (
    id TEXT PRIMARY KEY,
    prompt TEXT NOT NULL,
    filters TEXT NOT NULL DEFAULT '{}',
    schedule TEXT NOT NULL,
    enabled BOOLEAN NOT NULL DEFAULT 1,
    next_run DATETIME NOT NULL,
    last_run DATETIME,
    run_count INTEGER NOT NULL DEFAULT 0,
    max_runs INTEGER,
    priority INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_scheduled_jobs_next_run ON scheduled_jobs(next_run);
CREATE INDEX IF NOT EXISTS idx_scheduled_jobs_enabled ON scheduled_jobs(enabled);

CREATE TABLE IF NOT EXISTS reports (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id TEXT NOT NULL,
    format TEXT NOT NULL,
    content TEXT NOT NULL,
    created_at DATETIME NOT NULL,
    FOREIGN KEY (run_id) REFERENCES runs(id)
);

CREATE INDEX IF NOT EXISTS idx_reports_run_id ON reports(run_id);
CREATE INDEX IF NOT EXISTS idx_reports_created_at ON reports(created_at);

CREATE TABLE IF NOT EXISTS cache (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    expires_at DATETIME NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_cache_expires_at ON cache(expires_at);
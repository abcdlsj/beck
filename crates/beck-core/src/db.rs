use crate::blobs::{BlobStore, INLINE_TEXT_THRESHOLD_BYTES};
use crate::color::parse_color;
use crate::hlc::{HlcClock, HlcTimestamp, current_unix_ms};
use anyhow::{Context, Result};
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClipboardKind {
    Text,
    Image,
    Url,
    Files,
    Color,
}

impl ClipboardKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Image => "image",
            Self::Url => "url",
            Self::Files => "files",
            Self::Color => "color",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s {
            "image" => Self::Image,
            "url" => Self::Url,
            "files" => Self::Files,
            "color" => Self::Color,
            _ => Self::Text,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardEntry {
    pub id: String,
    pub kind: ClipboardKind,
    pub text_preview: String,
    pub inline_content: Option<String>,
    pub blob_hash: Option<String>,
    pub content_hash: String,
    pub byte_size: usize,
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    pub color_hex: Option<String>,
    pub source_bundle_id: Option<String>,
    pub source_app_name: Option<String>,
    pub pinned: bool,
    pub created_ms: u64,
    pub updated_ms: u64,
    pub hlc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrecencyRecord {
    pub item_id: String,
    pub count: u32,
    pub last_used_ms: u64,
    pub hlc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryAffinityRecord {
    pub query: String,
    pub item_id: String,
    pub count: u32,
    pub last_used_ms: u64,
    pub hlc: String,
}

/// Privacy-safe structured telemetry event stored strictly locally in `state.db` for annual Wrapped summaries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageEventInput {
    pub event_type: String,
    pub category: String,
    pub item_id: Option<String>,
    pub item_title: Option<String>,
    pub matched_alias: Option<String>,
    pub query_len: usize,
    pub frontmost_app: Option<String>,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedStat {
    pub id: String,
    pub title: String,
    pub category: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryStat {
    pub category: String,
    pub count: u64,
    pub percentage: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MonthStat {
    pub month: u32,
    pub wakes: u64,
    pub actions: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DayStat {
    pub date: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageStatsReport {
    pub year: Option<i32>,
    pub available_years: Vec<i32>,
    pub total_wakes: u64,
    pub total_actions: u64,
    pub active_days: u64,
    pub current_streak_days: u64,
    pub longest_streak_days: u64,
    pub peak_hour: u32,
    pub busiest_weekday: u32,
    pub hourly_distribution: Vec<u64>,
    pub weekday_distribution: Vec<u64>,
    pub monthly_activity: Vec<MonthStat>,
    pub daily_heatmap: Vec<DayStat>,
    pub category_breakdown: Vec<CategoryStat>,
    pub top_apps: Vec<RankedStat>,
    pub top_items: Vec<RankedStat>,
    pub top_aliases: Vec<RankedStat>,
    pub estimated_time_saved_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOp {
    pub hlc: String,
    pub op_type: String,
    pub entity_id: String,
    pub payload_json: String,
}

/// SQLite WAL + FTS5 hot state store producing HLC sync oplog records for every write.
pub struct StateDb {
    conn: Mutex<Connection>,
    clock: Arc<HlcClock>,
    blobs: BlobStore,
}

impl StateDb {
    pub fn open(db_path: &Path, blobs: BlobStore, node_id: impl Into<String>) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("failed to open sqlite db {}", db_path.display()))?;
        conn.execute_batch(
            r#"
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;
            PRAGMA foreign_keys = ON;
            PRAGMA busy_timeout = 3000;

            CREATE TABLE IF NOT EXISTS frecency (
                item_id TEXT PRIMARY KEY,
                count INTEGER NOT NULL,
                last_used_ms INTEGER NOT NULL,
                hlc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS query_affinity (
                query TEXT NOT NULL,
                item_id TEXT NOT NULL,
                count INTEGER NOT NULL,
                last_used_ms INTEGER NOT NULL,
                hlc TEXT NOT NULL,
                PRIMARY KEY (query, item_id)
            );

            CREATE TABLE IF NOT EXISTS usage_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                ts_ms INTEGER NOT NULL,
                local_date TEXT NOT NULL,
                year INTEGER NOT NULL,
                month INTEGER NOT NULL,
                weekday INTEGER NOT NULL,
                hour INTEGER NOT NULL,
                event_type TEXT NOT NULL,
                category TEXT NOT NULL,
                item_id TEXT,
                item_title TEXT,
                matched_alias TEXT,
                query_len INTEGER NOT NULL DEFAULT 0,
                frontmost_app TEXT,
                elapsed_ms INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_usage_year_type
                ON usage_events(year, event_type);
            CREATE INDEX IF NOT EXISTS idx_usage_date
                ON usage_events(local_date);
            CREATE INDEX IF NOT EXISTS idx_usage_item
                ON usage_events(year, category, item_id);

            CREATE TABLE IF NOT EXISTS pinned_aliases (
                alias TEXT PRIMARY KEY,
                item_id TEXT NOT NULL,
                updated_hlc TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS clipboard_items (
                id TEXT PRIMARY KEY,
                kind TEXT NOT NULL,
                text_preview TEXT NOT NULL,
                inline_content TEXT,
                blob_hash TEXT,
                content_hash TEXT NOT NULL UNIQUE,
                byte_size INTEGER NOT NULL,
                image_width INTEGER,
                image_height INTEGER,
                color_hex TEXT,
                source_bundle_id TEXT,
                source_app_name TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL,
                deleted INTEGER NOT NULL DEFAULT 0,
                hlc TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_clipboard_updated
                ON clipboard_items(deleted, pinned DESC, updated_ms DESC);

            CREATE VIRTUAL TABLE IF NOT EXISTS clipboard_fts USING fts5(
                id UNINDEXED,
                text_preview,
                source_app_name,
                tokenize = 'unicode61'
            );

            CREATE TABLE IF NOT EXISTS sync_oplog (
                hlc TEXT PRIMARY KEY,
                op_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                synced INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_sync_oplog_unsynced
                ON sync_oplog(synced, hlc);

            CREATE TABLE IF NOT EXISTS sync_meta (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;

        Ok(Self {
            conn: Mutex::new(conn),
            clock: Arc::new(HlcClock::new(node_id)),
            blobs,
        })
    }

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    pub fn clock(&self) -> &Arc<HlcClock> {
        &self.clock
    }

    pub fn record_usage(&self, item_id: &str) -> Result<FrecencyRecord> {
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        let count: u32 = conn
            .query_row(
                "SELECT count FROM frecency WHERE item_id = ?1",
                params![item_id],
                |r| r.get::<_, u32>(0),
            )
            .optional()?
            .unwrap_or(0u32)
            .saturating_add(1);

        conn.execute(
            "INSERT INTO frecency(item_id, count, last_used_ms, hlc)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(item_id) DO UPDATE SET
               count = excluded.count,
               last_used_ms = excluded.last_used_ms,
               hlc = excluded.hlc",
            params![item_id, count, now_ms as i64, &hlc],
        )?;

        let rec = FrecencyRecord {
            item_id: item_id.to_string(),
            count,
            last_used_ms: now_ms,
            hlc: hlc.clone(),
        };
        insert_oplog(&conn, &hlc, "frecency_upsert", item_id, &rec)?;
        Ok(rec)
    }

    pub fn load_all_frecency(&self) -> Result<HashMap<String, FrecencyRecord>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT item_id, count, last_used_ms, hlc FROM frecency")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok(FrecencyRecord {
                item_id: r.get(0)?,
                count: r.get(1)?,
                last_used_ms: r.get::<_, i64>(2)? as u64,
                hlc: r.get(3)?,
            })
        })?;
        for row in rows {
            let rec = row?;
            map.insert(rec.item_id.clone(), rec);
        }
        Ok(map)
    }

    pub fn record_query_affinity(
        &self,
        raw_query: &str,
        item_id: &str,
    ) -> Result<Option<QueryAffinityRecord>> {
        let query = raw_query.trim().to_lowercase();
        if query.is_empty() || query.len() > 64 {
            return Ok(None);
        }
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        let count: u32 = conn
            .query_row(
                "SELECT count FROM query_affinity WHERE query = ?1 AND item_id = ?2",
                params![&query, item_id],
                |r| r.get::<_, u32>(0),
            )
            .optional()?
            .unwrap_or(0u32)
            .saturating_add(1);

        conn.execute(
            "INSERT INTO query_affinity(query, item_id, count, last_used_ms, hlc)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(query, item_id) DO UPDATE SET
               count = excluded.count,
               last_used_ms = excluded.last_used_ms,
               hlc = excluded.hlc",
            params![&query, item_id, count, now_ms as i64, &hlc],
        )?;

        let rec = QueryAffinityRecord {
            query: query.clone(),
            item_id: item_id.to_string(),
            count,
            last_used_ms: now_ms,
            hlc: hlc.clone(),
        };
        insert_oplog(
            &conn,
            &hlc,
            "query_affinity_upsert",
            &format!("{query}:{item_id}"),
            &rec,
        )?;
        Ok(Some(rec))
    }

    pub fn load_all_query_affinity(&self) -> Result<HashMap<(String, String), QueryAffinityRecord>> {
        let conn = self.conn.lock();
        let mut stmt =
            conn.prepare("SELECT query, item_id, count, last_used_ms, hlc FROM query_affinity")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| {
            Ok(QueryAffinityRecord {
                query: r.get(0)?,
                item_id: r.get(1)?,
                count: r.get(2)?,
                last_used_ms: r.get::<_, i64>(3)? as u64,
                hlc: r.get(4)?,
            })
        })?;
        for row in rows {
            let rec = row?;
            map.insert((rec.query.clone(), rec.item_id.clone()), rec);
        }
        Ok(map)
    }

    /// Records a privacy-safe local telemetry event for annual Wrapped reports & streak tracking.
    pub fn record_usage_event(&self, ev: UsageEventInput) -> Result<()> {
        use chrono::{Datelike, Local, Timelike};
        let now = Local::now();
        let ts_ms = now.timestamp_millis().max(0);
        let local_date = now.format("%Y-%m-%d").to_string();
        let year = now.year();
        let month = now.month() as i64;
        let weekday = now.weekday().num_days_from_monday() as i64;
        let hour = now.hour() as i64;

        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO usage_events(
                ts_ms, local_date, year, month, weekday, hour,
                event_type, category, item_id, item_title, matched_alias,
                query_len, frontmost_app, elapsed_ms
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
            params![
                ts_ms,
                local_date,
                year,
                month,
                weekday,
                hour,
                ev.event_type,
                ev.category,
                ev.item_id,
                ev.item_title,
                ev.matched_alias,
                ev.query_len as i64,
                ev.frontmost_app,
                ev.elapsed_ms as i64,
            ],
        )?;
        Ok(())
    }

    /// Aggregates full multi-dimensional usage statistics for a given year (or all-time if `None`).
    pub fn get_usage_stats(&self, year: Option<i32>) -> Result<UsageStatsReport> {
        use chrono::{Datelike, Local, NaiveDate};
        let conn = self.conn.lock();

        let mut available_years = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT year FROM usage_events ORDER BY year DESC",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, i32>(0))?;
            for r in rows {
                available_years.push(r?);
            }
        }
        let current_year = Local::now().year();
        if !available_years.contains(&current_year) {
            available_years.insert(0, current_year);
        }

        let year_filter = year.unwrap_or(0);
        let all_years = year.is_none();

        let total_wakes: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type = 'wake'",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let total_actions: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type != 'wake'",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        // Daily activity heatmap & streak calculation
        let mut daily_heatmap = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT local_date, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                 GROUP BY local_date
                 ORDER BY local_date ASC",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok(DayStat {
                    date: r.get(0)?,
                    count: r.get::<_, i64>(1)? as u64,
                })
            })?;
            for r in rows {
                daily_heatmap.push(r?);
            }
        }
        let active_days = daily_heatmap.len() as u64;

        let mut longest_streak = 0u64;
        let mut run_streak = 0u64;
        let mut prev_date: Option<NaiveDate> = None;
        for d in &daily_heatmap {
            if let Ok(parsed) = NaiveDate::parse_from_str(&d.date, "%Y-%m-%d") {
                if let Some(prev) = prev_date
                    && parsed.signed_duration_since(prev).num_days() == 1
                {
                    run_streak += 1;
                } else {
                    run_streak = 1;
                }
                longest_streak = longest_streak.max(run_streak);
                prev_date = Some(parsed);
            }
        }
        let today = Local::now().date_naive();
        let current_streak_days = match prev_date {
            Some(last) if today.signed_duration_since(last).num_days() <= 1 => run_streak,
            _ => 0,
        };

        // 24-hour distribution
        let mut hourly_distribution = vec![0u64; 24];
        {
            let mut stmt = conn.prepare(
                "SELECT hour, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                 GROUP BY hour",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (h, c) = row?;
                if (0..24).contains(&h) {
                    hourly_distribution[h as usize] = c as u64;
                }
            }
        }
        let peak_hour = hourly_distribution
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| *c)
            .map(|(h, _)| h as u32)
            .unwrap_or(10);

        // 7-day weekday distribution (0=Mon..6=Sun)
        let mut weekday_distribution = vec![0u64; 7];
        {
            let mut stmt = conn.prepare(
                "SELECT weekday, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                 GROUP BY weekday",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in rows {
                let (w, c) = row?;
                if (0..7).contains(&w) {
                    weekday_distribution[w as usize] = c as u64;
                }
            }
        }
        let busiest_weekday = weekday_distribution
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| *c)
            .map(|(w, _)| w as u32)
            .unwrap_or(0);

        // 12-month breakdown
        let mut monthly_activity: Vec<MonthStat> = (1..=12)
            .map(|m| MonthStat {
                month: m,
                wakes: 0,
                actions: 0,
            })
            .collect();
        {
            let mut stmt = conn.prepare(
                "SELECT month,
                        SUM(CASE WHEN event_type = 'wake' THEN 1 ELSE 0 END),
                        SUM(CASE WHEN event_type != 'wake' THEN 1 ELSE 0 END)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                 GROUP BY month",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)? as u64,
                    r.get::<_, i64>(2)? as u64,
                ))
            })?;
            for row in rows {
                let (m, w, a) = row?;
                if (1..=12).contains(&m) {
                    monthly_activity[(m - 1) as usize].wakes = w;
                    monthly_activity[(m - 1) as usize].actions = a;
                }
            }
        }

        // Category breakdown (excluding bare wakes)
        let mut category_breakdown = Vec::new();
        let mut estimated_time_saved_secs = 0u64;
        {
            let mut stmt = conn.prepare(
                "SELECT category, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'wake'
                 GROUP BY category
                 ORDER BY COUNT(*) DESC",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64))
            })?;
            for row in rows {
                let (cat, cnt) = row?;
                let secs_per_use = match cat.as_str() {
                    "app" => 4,
                    "clipboard" => 8,
                    "snippet" => 12,
                    "window" => 5,
                    "calc" => 10,
                    "port" => 15,
                    "prompt" => 25,
                    "script" => 15,
                    "quicklink" => 6,
                    _ => 3,
                };
                estimated_time_saved_secs += cnt * secs_per_use;
                let pct = if total_actions > 0 {
                    (cnt as f64 / total_actions as f64) * 100.0
                } else {
                    0.0
                };
                category_breakdown.push(CategoryStat {
                    category: cat,
                    count: cnt,
                    percentage: (pct * 10.0).round() / 10.0,
                });
            }
        }

        // Top Apps
        let mut top_apps = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(item_id, ''), COALESCE(MAX(item_title), item_id, 'App'), COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND category = 'app' AND item_id IS NOT NULL
                 GROUP BY item_id
                 ORDER BY COUNT(*) DESC
                 LIMIT 15",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok(RankedStat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: "app".into(),
                    count: r.get::<_, i64>(2)? as u64,
                })
            })?;
            for r in rows {
                top_apps.push(r?);
            }
        }

        // Top Items across all categories
        let mut top_items = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(item_id, ''), COALESCE(MAX(item_title), item_id, ''), MAX(category), COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'wake' AND item_id IS NOT NULL
                 GROUP BY item_id
                 ORDER BY COUNT(*) DESC
                 LIMIT 15",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok(RankedStat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: r.get(2)?,
                    count: r.get::<_, i64>(3)? as u64,
                })
            })?;
            for r in rows {
                top_items.push(r?);
            }
        }

        // Top Aliases & Silent Snippet Keywords
        let mut top_aliases = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT matched_alias, COALESCE(MAX(item_title), matched_alias), MAX(category), COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND matched_alias IS NOT NULL AND matched_alias != ''
                 GROUP BY matched_alias
                 ORDER BY COUNT(*) DESC
                 LIMIT 10",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok(RankedStat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: r.get(2)?,
                    count: r.get::<_, i64>(3)? as u64,
                })
            })?;
            for r in rows {
                top_aliases.push(r?);
            }
        }

        Ok(UsageStatsReport {
            year,
            available_years,
            total_wakes,
            total_actions,
            active_days,
            current_streak_days,
            longest_streak_days: longest_streak,
            peak_hour,
            busiest_weekday,
            hourly_distribution,
            weekday_distribution,
            monthly_activity,
            daily_heatmap,
            category_breakdown,
            top_apps,
            top_items,
            top_aliases,
            estimated_time_saved_secs,
        })
    }

    pub fn export_usage_stats_json(
        &self,
        year: Option<i32>,
        out_path: &Path,
    ) -> Result<UsageStatsReport> {
        let report = self.get_usage_stats(year)?;
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&report)?;
        std::fs::write(out_path, json)?;
        Ok(report)
    }

    pub fn set_pinned_alias(&self, alias: &str, item_id: &str) -> Result<()> {
        let alias = alias.trim().to_lowercase();
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO pinned_aliases(alias, item_id, updated_hlc)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(alias) DO UPDATE SET item_id = excluded.item_id, updated_hlc = excluded.updated_hlc",
            params![&alias, item_id, &hlc],
        )?;
        insert_oplog(
            &conn,
            &hlc,
            "alias_set",
            &alias,
            &serde_json::json!({ "alias": alias, "item_id": item_id }),
        )?;
        Ok(())
    }

    pub fn remove_pinned_alias(&self, alias: &str) -> Result<()> {
        let alias = alias.trim().to_lowercase();
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        conn.execute("DELETE FROM pinned_aliases WHERE alias = ?1", params![&alias])?;
        insert_oplog(
            &conn,
            &hlc,
            "alias_remove",
            &alias,
            &serde_json::json!({ "alias": alias }),
        )?;
        Ok(())
    }

    pub fn load_pinned_aliases(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT alias, item_id FROM pinned_aliases")?;
        let mut map = HashMap::new();
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    /// Inserts or deduplicates a clipboard text/url/files/color item.
    pub fn record_clipboard_text(
        &self,
        text: &str,
        explicit_kind: Option<ClipboardKind>,
        source_bundle_id: Option<&str>,
        source_app_name: Option<&str>,
    ) -> Result<ClipboardEntry> {
        let bytes = text.as_bytes();
        let content_hash = BlobStore::hash_bytes(bytes);
        let color = parse_color(text.trim());
        let kind = explicit_kind.unwrap_or_else(|| {
            if color.is_some() {
                ClipboardKind::Color
            } else if text.trim().starts_with("http://") || text.trim().starts_with("https://") {
                ClipboardKind::Url
            } else {
                ClipboardKind::Text
            }
        });
        let color_hex = color.map(|c| c.hex);

        let (inline_content, blob_hash) = if bytes.len() > INLINE_TEXT_THRESHOLD_BYTES {
            let h = self.blobs.put_bytes(bytes)?;
            (None, Some(h))
        } else {
            (Some(text.to_string()), None)
        };

        let preview: String = text
            .chars()
            .take(240)
            .collect::<String>()
            .replace('\n', " ")
            .trim()
            .to_string();

        self.upsert_clipboard_inner(
            kind,
            preview,
            inline_content,
            blob_hash,
            content_hash,
            bytes.len(),
            None,
            None,
            color_hex,
            source_bundle_id,
            source_app_name,
        )
    }

    /// Inserts or deduplicates an image clipboard item, storing bytes in BLAKE3 `blobs/`.
    pub fn record_clipboard_image(
        &self,
        png_bytes: &[u8],
        width: u32,
        height: u32,
        source_bundle_id: Option<&str>,
        source_app_name: Option<&str>,
    ) -> Result<ClipboardEntry> {
        let blob_hash = self.blobs.put_bytes(png_bytes)?;
        let preview = format!("Image {}×{} ({})", width, height, format_bytes(png_bytes.len()));
        self.upsert_clipboard_inner(
            ClipboardKind::Image,
            preview,
            None,
            Some(blob_hash.clone()),
            blob_hash,
            png_bytes.len(),
            Some(width),
            Some(height),
            None,
            source_bundle_id,
            source_app_name,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_clipboard_inner(
        &self,
        kind: ClipboardKind,
        text_preview: String,
        inline_content: Option<String>,
        blob_hash: Option<String>,
        content_hash: String,
        byte_size: usize,
        image_width: Option<u32>,
        image_height: Option<u32>,
        color_hex: Option<String>,
        source_bundle_id: Option<&str>,
        source_app_name: Option<&str>,
    ) -> Result<ClipboardEntry> {
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();

        // Deduplicate by content_hash: bump updated_ms and un-delete if previously removed.
        let existing: Option<(String, bool, u64)> = conn
            .query_row(
                "SELECT id, pinned, created_ms FROM clipboard_items WHERE content_hash = ?1",
                params![&content_hash],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0, r.get::<_, i64>(2)? as u64)),
            )
            .optional()?;

        let (id, pinned, created_ms) = if let Some((eid, epin, ecreated)) = existing {
            conn.execute(
                "UPDATE clipboard_items
                 SET updated_ms = ?1, deleted = 0, hlc = ?2,
                     source_bundle_id = COALESCE(?3, source_bundle_id),
                     source_app_name = COALESCE(?4, source_app_name)
                 WHERE id = ?5",
                params![now_ms as i64, &hlc, source_bundle_id, source_app_name, &eid],
            )?;
            (eid, epin, ecreated)
        } else {
            let new_id = uuid::Uuid::now_v7().to_string();
            conn.execute(
                "INSERT INTO clipboard_items(
                    id, kind, text_preview, inline_content, blob_hash, content_hash,
                    byte_size, image_width, image_height, color_hex,
                    source_bundle_id, source_app_name, pinned, created_ms, updated_ms, deleted, hlc
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, 0, ?13, ?13, 0, ?14)",
                params![
                    &new_id,
                    kind.as_str(),
                    &text_preview,
                    &inline_content,
                    &blob_hash,
                    &content_hash,
                    byte_size as i64,
                    image_width.map(|v| v as i64),
                    image_height.map(|v| v as i64),
                    &color_hex,
                    source_bundle_id,
                    source_app_name,
                    now_ms as i64,
                    &hlc,
                ],
            )?;
            conn.execute(
                "INSERT INTO clipboard_fts(id, text_preview, source_app_name) VALUES (?1, ?2, ?3)",
                params![&new_id, &text_preview, source_app_name.unwrap_or("")],
            )?;
            (new_id, false, now_ms)
        };

        let entry = ClipboardEntry {
            id: id.clone(),
            kind,
            text_preview,
            inline_content,
            blob_hash,
            content_hash,
            byte_size,
            image_width,
            image_height,
            color_hex,
            source_bundle_id: source_bundle_id.map(str::to_string),
            source_app_name: source_app_name.map(str::to_string),
            pinned,
            created_ms,
            updated_ms: now_ms,
            hlc: hlc.clone(),
        };

        insert_oplog(&conn, &hlc, "clipboard_upsert", &id, &entry)?;
        Ok(entry)
    }

    pub fn list_clipboard(&self, query: &str, limit: usize) -> Result<Vec<ClipboardEntry>> {
        let conn = self.conn.lock();
        let q = query.trim();
        let mut out = Vec::new();
        if q.is_empty() {
            let mut stmt = conn.prepare(
                "SELECT id, kind, text_preview, inline_content, blob_hash, content_hash,
                        byte_size, image_width, image_height, color_hex,
                        source_bundle_id, source_app_name, pinned, created_ms, updated_ms, hlc
                 FROM clipboard_items
                 WHERE deleted = 0
                 ORDER BY pinned DESC, updated_ms DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![limit as i64], row_to_clipboard)?;
            for r in rows {
                out.push(r?);
            }
        } else {
            // Try FTS5 prefix match first, fallback to LIKE for CJK/symbols
            let escaped = q.replace('"', "");
            let fts_query = format!("\"{escaped}\"*");
            let mut stmt = conn.prepare(
                "SELECT c.id, c.kind, c.text_preview, c.inline_content, c.blob_hash, c.content_hash,
                        c.byte_size, c.image_width, c.image_height, c.color_hex,
                        c.source_bundle_id, c.source_app_name, c.pinned, c.created_ms, c.updated_ms, c.hlc
                 FROM clipboard_items c
                 JOIN clipboard_fts f ON f.id = c.id
                 WHERE c.deleted = 0 AND clipboard_fts MATCH ?1
                 ORDER BY c.pinned DESC, c.updated_ms DESC
                 LIMIT ?2",
            )?;
            if let Ok(rows) = stmt.query_map(params![&fts_query, limit as i64], row_to_clipboard) {
                for r in rows.flatten() {
                    out.push(r);
                }
            }
            if out.is_empty() {
                let like = format!("%{q}%");
                let mut stmt = conn.prepare(
                    "SELECT id, kind, text_preview, inline_content, blob_hash, content_hash,
                            byte_size, image_width, image_height, color_hex,
                            source_bundle_id, source_app_name, pinned, created_ms, updated_ms, hlc
                     FROM clipboard_items
                     WHERE deleted = 0 AND (text_preview LIKE ?1 OR source_app_name LIKE ?1)
                     ORDER BY pinned DESC, updated_ms DESC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![&like, limit as i64], row_to_clipboard)?;
                for r in rows {
                    out.push(r?);
                }
            }
        }
        Ok(out)
    }

    pub fn get_clipboard_item(&self, id: &str) -> Result<Option<ClipboardEntry>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT id, kind, text_preview, inline_content, blob_hash, content_hash,
                    byte_size, image_width, image_height, color_hex,
                    source_bundle_id, source_app_name, pinned, created_ms, updated_ms, hlc
             FROM clipboard_items WHERE id = ?1 AND deleted = 0",
            params![id],
            row_to_clipboard,
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn load_clipboard_full_text(&self, entry: &ClipboardEntry) -> Result<String> {
        if let Some(ref inline) = entry.inline_content {
            return Ok(inline.clone());
        }
        if let Some(ref hash) = entry.blob_hash
            && entry.kind != ClipboardKind::Image
        {
            let bytes = self.blobs.get_bytes(hash)?;
            return Ok(String::from_utf8_lossy(&bytes).to_string());
        }
        Ok(entry.text_preview.clone())
    }

    pub fn toggle_clipboard_pin(&self, id: &str) -> Result<bool> {
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        let pinned: i64 = conn
            .query_row(
                "SELECT pinned FROM clipboard_items WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or(0);
        let next = if pinned == 0 { 1 } else { 0 };
        conn.execute(
            "UPDATE clipboard_items SET pinned = ?1, hlc = ?2 WHERE id = ?3",
            params![next, &hlc, id],
        )?;
        insert_oplog(
            &conn,
            &hlc,
            "clipboard_pin",
            id,
            &serde_json::json!({ "id": id, "pinned": next != 0 }),
        )?;
        Ok(next != 0)
    }

    pub fn delete_clipboard_item(&self, id: &str) -> Result<()> {
        let hlc = self.clock.tick().encode();
        let conn = self.conn.lock();
        conn.execute(
            "UPDATE clipboard_items SET deleted = 1, hlc = ?1 WHERE id = ?2",
            params![&hlc, id],
        )?;
        conn.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![id])?;
        insert_oplog(
            &conn,
            &hlc,
            "clipboard_delete",
            id,
            &serde_json::json!({ "id": id }),
        )?;
        Ok(())
    }

    /// Expires unpinned clipboard items older than `retention_days` (default 30 days per Section 4.1).
    pub fn prune_expired_clipboard(&self, retention_days: u32, max_items: usize) -> Result<usize> {
        let cutoff_ms =
            current_unix_ms().saturating_sub(retention_days as u64 * 24 * 60 * 60 * 1000);
        let conn = self.conn.lock();
        let expired = conn.execute(
            "UPDATE clipboard_items SET deleted = 1 WHERE pinned = 0 AND deleted = 0 AND updated_ms < ?1",
            params![cutoff_ms as i64],
        )?;
        let overflow = conn.execute(
            "UPDATE clipboard_items SET deleted = 1
             WHERE id IN (
                SELECT id FROM clipboard_items
                WHERE pinned = 0 AND deleted = 0
                ORDER BY updated_ms DESC
                LIMIT -1 OFFSET ?1
             )",
            params![max_items as i64],
        )?;
        if expired + overflow > 0 {
            conn.execute(
                "DELETE FROM clipboard_fts WHERE id NOT IN (SELECT id FROM clipboard_items WHERE deleted = 0)",
                [],
            )?;
        }
        Ok(expired + overflow)
    }

    pub fn pending_sync_ops(&self, limit: usize) -> Result<Vec<SyncOp>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare(
            "SELECT hlc, op_type, entity_id, payload_json
             FROM sync_oplog WHERE synced = 0 ORDER BY hlc ASC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(SyncOp {
                hlc: r.get(0)?,
                op_type: r.get(1)?,
                entity_id: r.get(2)?,
                payload_json: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn mark_ops_synced(&self, hlcs: &[String]) -> Result<()> {
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        for hlc in hlcs {
            tx.execute(
                "UPDATE sync_oplog SET synced = 1 WHERE hlc = ?1",
                params![hlc],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Applies remote HLC ops using deterministic Last-Write-Wins without locking.
    pub fn apply_remote_ops(&self, ops: &[SyncOp]) -> Result<usize> {
        let mut applied = 0usize;
        let conn = self.conn.lock();
        for op in ops {
            if let Ok(remote_ts) = HlcTimestamp::parse(&op.hlc) {
                self.clock.receive(&remote_ts);
            }
            let already_exists: bool = conn
                .query_row(
                    "SELECT 1 FROM sync_oplog WHERE hlc = ?1",
                    params![&op.hlc],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if already_exists {
                continue;
            }

            match op.op_type.as_str() {
                "frecency_upsert" => {
                    if let Ok(rec) = serde_json::from_str::<FrecencyRecord>(&op.payload_json) {
                        conn.execute(
                            "INSERT INTO frecency(item_id, count, last_used_ms, hlc)
                             VALUES (?1, ?2, ?3, ?4)
                             ON CONFLICT(item_id) DO UPDATE SET
                               count = MAX(frecency.count, excluded.count),
                               last_used_ms = MAX(frecency.last_used_ms, excluded.last_used_ms),
                               hlc = CASE WHEN excluded.hlc > frecency.hlc THEN excluded.hlc ELSE frecency.hlc END",
                            params![&rec.item_id, rec.count, rec.last_used_ms as i64, &op.hlc],
                        )?;
                    }
                }
                "query_affinity_upsert" => {
                    if let Ok(rec) = serde_json::from_str::<QueryAffinityRecord>(&op.payload_json) {
                        conn.execute(
                            "INSERT INTO query_affinity(query, item_id, count, last_used_ms, hlc)
                             VALUES (?1, ?2, ?3, ?4, ?5)
                             ON CONFLICT(query, item_id) DO UPDATE SET
                               count = MAX(query_affinity.count, excluded.count),
                               last_used_ms = MAX(query_affinity.last_used_ms, excluded.last_used_ms),
                               hlc = CASE WHEN excluded.hlc > query_affinity.hlc THEN excluded.hlc ELSE query_affinity.hlc END",
                            params![&rec.query, &rec.item_id, rec.count, rec.last_used_ms as i64, &op.hlc],
                        )?;
                    }
                }
                "alias_set" => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                        && let (Some(alias), Some(item_id)) =
                            (v.get("alias").and_then(|s| s.as_str()), v.get("item_id").and_then(|s| s.as_str()))
                    {
                        conn.execute(
                            "INSERT INTO pinned_aliases(alias, item_id, updated_hlc)
                             VALUES (?1, ?2, ?3)
                             ON CONFLICT(alias) DO UPDATE SET
                               item_id = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN excluded.item_id ELSE pinned_aliases.item_id END,
                               updated_hlc = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN excluded.updated_hlc ELSE pinned_aliases.updated_hlc END",
                            params![alias, item_id, &op.hlc],
                        )?;
                    }
                }
                "alias_remove" => {
                    conn.execute(
                        "DELETE FROM pinned_aliases WHERE alias = ?1 AND updated_hlc < ?2",
                        params![&op.entity_id, &op.hlc],
                    )?;
                }
                "clipboard_upsert" => {
                    if let Ok(entry) = serde_json::from_str::<ClipboardEntry>(&op.payload_json) {
                        conn.execute(
                            "INSERT INTO clipboard_items(
                                id, kind, text_preview, inline_content, blob_hash, content_hash,
                                byte_size, image_width, image_height, color_hex,
                                source_bundle_id, source_app_name, pinned, created_ms, updated_ms, deleted, hlc
                            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0, ?16)
                            ON CONFLICT(content_hash) DO UPDATE SET
                                updated_ms = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.updated_ms ELSE clipboard_items.updated_ms END,
                                pinned = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.pinned ELSE clipboard_items.pinned END,
                                hlc = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.hlc ELSE clipboard_items.hlc END",
                            params![
                                &entry.id,
                                entry.kind.as_str(),
                                &entry.text_preview,
                                &entry.inline_content,
                                &entry.blob_hash,
                                &entry.content_hash,
                                entry.byte_size as i64,
                                entry.image_width.map(|v| v as i64),
                                entry.image_height.map(|v| v as i64),
                                &entry.color_hex,
                                &entry.source_bundle_id,
                                &entry.source_app_name,
                                if entry.pinned { 1 } else { 0 },
                                entry.created_ms as i64,
                                entry.updated_ms as i64,
                                &op.hlc,
                            ],
                        )?;
                        let _ = conn.execute(
                            "INSERT OR IGNORE INTO clipboard_fts(id, text_preview, source_app_name) VALUES (?1, ?2, ?3)",
                            params![&entry.id, &entry.text_preview, entry.source_app_name.as_deref().unwrap_or("")],
                        );
                    }
                }
                "clipboard_pin" => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                        && let Some(pinned) = v.get("pinned").and_then(|b| b.as_bool())
                    {
                        conn.execute(
                            "UPDATE clipboard_items SET pinned = ?1, hlc = ?2 WHERE id = ?3 AND hlc < ?2",
                            params![if pinned { 1 } else { 0 }, &op.hlc, &op.entity_id],
                        )?;
                    }
                }
                "clipboard_delete" => {
                    conn.execute(
                        "UPDATE clipboard_items SET deleted = 1, hlc = ?1 WHERE id = ?2 AND hlc < ?1",
                        params![&op.hlc, &op.entity_id],
                    )?;
                    conn.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![&op.entity_id])?;
                }
                _ => {}
            }

            conn.execute(
                "INSERT OR IGNORE INTO sync_oplog(hlc, op_type, entity_id, payload_json, synced)
                 VALUES (?1, ?2, ?3, ?4, 1)",
                params![&op.hlc, &op.op_type, &op.entity_id, &op.payload_json],
            )?;
            applied += 1;
        }
        Ok(applied)
    }

    pub fn export_snapshot_ops(&self) -> Result<Vec<SyncOp>> {
        let mut ops = Vec::new();
        for rec in self.load_all_frecency()?.into_values() {
            ops.push(SyncOp {
                hlc: rec.hlc.clone(),
                op_type: "frecency_upsert".into(),
                entity_id: rec.item_id.clone(),
                payload_json: serde_json::to_string(&rec)?,
            });
        }
        for (alias, item_id) in self.load_pinned_aliases()? {
            ops.push(SyncOp {
                hlc: self.clock.tick().encode(),
                op_type: "alias_set".into(),
                entity_id: alias.clone(),
                payload_json: serde_json::json!({ "alias": alias, "item_id": item_id }).to_string(),
            });
        }
        for entry in self.list_clipboard("", 2000)? {
            ops.push(SyncOp {
                hlc: entry.hlc.clone(),
                op_type: "clipboard_upsert".into(),
                entity_id: entry.id.clone(),
                payload_json: serde_json::to_string(&entry)?,
            });
        }
        Ok(ops)
    }

    pub fn get_sync_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock();
        conn.query_row(
            "SELECT value FROM sync_meta WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn set_sync_meta(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO sync_meta(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

fn insert_oplog<T: Serialize>(
    conn: &Connection,
    hlc: &str,
    op_type: &str,
    entity_id: &str,
    payload: &T,
) -> Result<()> {
    let payload_json = serde_json::to_string(payload)?;
    conn.execute(
        "INSERT OR REPLACE INTO sync_oplog(hlc, op_type, entity_id, payload_json, synced)
         VALUES (?1, ?2, ?3, ?4, 0)",
        params![hlc, op_type, entity_id, payload_json],
    )?;
    Ok(())
}

fn row_to_clipboard(r: &rusqlite::Row<'_>) -> rusqlite::Result<ClipboardEntry> {
    Ok(ClipboardEntry {
        id: r.get(0)?,
        kind: ClipboardKind::from_str(&r.get::<_, String>(1)?),
        text_preview: r.get(2)?,
        inline_content: r.get(3)?,
        blob_hash: r.get(4)?,
        content_hash: r.get(5)?,
        byte_size: r.get::<_, i64>(6)? as usize,
        image_width: r.get::<_, Option<i64>>(7)?.map(|v| v as u32),
        image_height: r.get::<_, Option<i64>>(8)?.map(|v| v as u32),
        color_hex: r.get(9)?,
        source_bundle_id: r.get(10)?,
        source_app_name: r.get(11)?,
        pinned: r.get::<_, i64>(12)? != 0,
        created_ms: r.get::<_, i64>(13)? as u64,
        updated_ms: r.get::<_, i64>(14)? as u64,
        hlc: r.get(15)?,
    })
}

pub fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_db_clipboard_spills_large_text_and_emits_hlc_oplog() {
        let base = std::env::temp_dir().join(format!("beck-db-test-{}", uuid::Uuid::new_v4()));
        let blobs = BlobStore::new(base.join("blobs")).unwrap();
        let db = StateDb::open(&base.join("state.db"), blobs, "node-1").unwrap();

        let small = db
            .record_clipboard_text("#FF6B6B", None, Some("com.apple.Terminal"), Some("Terminal"))
            .unwrap();
        assert_eq!(small.kind, ClipboardKind::Color);
        assert_eq!(small.color_hex.as_deref(), Some("#FF6B6B"));
        assert!(small.blob_hash.is_none());

        let huge = "a".repeat(8192);
        let large = db.record_clipboard_text(&huge, None, None, None).unwrap();
        assert!(large.inline_content.is_none());
        assert!(large.blob_hash.is_some());
        assert_eq!(db.load_clipboard_full_text(&large).unwrap(), huge);

        let ops = db.pending_sync_ops(50).unwrap();
        assert_eq!(ops.len(), 2);

        // Apply to a second replica
        let base2 = std::env::temp_dir().join(format!("beck-db-test2-{}", uuid::Uuid::new_v4()));
        let blobs2 = BlobStore::new(base2.join("blobs")).unwrap();
        let db2 = StateDb::open(&base2.join("state.db"), blobs2, "node-2").unwrap();
        let applied = db2.apply_remote_ops(&ops).unwrap();
        assert_eq!(applied, 2);
        assert_eq!(db2.list_clipboard("", 10).unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(base);
        let _ = std::fs::remove_dir_all(base2);
    }

    #[test]
    fn usage_analytics_and_query_affinity_aggregate_for_wrapped() {
        let base = std::env::temp_dir().join(format!("beck-stats-test-{}", uuid::Uuid::new_v4()));
        let blobs = BlobStore::new(base.join("blobs")).unwrap();
        let db = StateDb::open(&base.join("state.db"), blobs, "node-stats").unwrap();

        db.record_usage_event(UsageEventInput {
            event_type: "wake".into(),
            category: "launcher".into(),
            item_id: None,
            item_title: None,
            matched_alias: None,
            query_len: 0,
            frontmost_app: Some("Terminal".into()),
            elapsed_ms: 0,
        })
        .unwrap();
        for _ in 0..3 {
            db.record_usage_event(UsageEventInput {
                event_type: "launch_app".into(),
                category: "app".into(),
                item_id: Some("app:com.apple.Safari".into()),
                item_title: Some("Safari".into()),
                matched_alias: Some("sf".into()),
                query_len: 2,
                frontmost_app: Some("Terminal".into()),
                elapsed_ms: 0,
            })
            .unwrap();
            db.record_query_affinity("sf", "app:com.apple.Safari")
                .unwrap();
        }

        let report = db.get_usage_stats(None).unwrap();
        assert_eq!(report.total_wakes, 1);
        assert_eq!(report.total_actions, 3);
        assert_eq!(report.active_days, 1);
        assert_eq!(report.top_apps[0].title, "Safari");
        assert_eq!(report.top_apps[0].count, 3);
        assert_eq!(report.top_aliases[0].id, "sf");
        assert!(report.estimated_time_saved_secs >= 12);

        let affinities = db.load_all_query_affinity().unwrap();
        assert_eq!(
            affinities
                .get(&("sf".into(), "app:com.apple.Safari".into()))
                .unwrap()
                .count,
            3
        );
        let _ = std::fs::remove_dir_all(base);
    }
}

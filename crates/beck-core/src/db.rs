use crate::blobs::{BlobStore, INLINE_TEXT_THRESHOLD_BYTES};
use crate::color::parse_color;
use crate::hlc::{HlcClock, HlcTimestamp, current_unix_ms};
use anyhow::{Context, Result};
use base64::Engine as _;
use parking_lot::Mutex;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path};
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_data_uri: Option<String>,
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
    #[serde(default)]
    pub first_used_date: Option<String>,
    #[serde(default)]
    pub days_since_install: u64,
    pub total_wakes: u64,
    pub total_actions: u64,
    #[serde(default)]
    pub apps_launched: u64,
    #[serde(default)]
    pub commands_run: u64,
    #[serde(default)]
    pub unique_apps_used: u64,
    #[serde(default)]
    pub aliases_count: u64,
    pub active_days: u64,
    pub current_streak_days: u64,
    pub longest_streak_days: u64,
    pub peak_hour: u32,
    pub busiest_weekday: u32,
    #[serde(default)]
    pub busiest_month: u32,
    #[serde(default)]
    pub actions_per_day: f64,
    pub hourly_distribution: Vec<u64>,
    pub weekday_distribution: Vec<u64>,
    pub monthly_activity: Vec<MonthStat>,
    pub daily_heatmap: Vec<DayStat>,
    pub category_breakdown: Vec<CategoryStat>,
    pub top_apps: Vec<RankedStat>,
    pub top_items: Vec<RankedStat>,
    pub top_aliases: Vec<RankedStat>,
    #[serde(default)]
    pub top_wake_sources: Vec<RankedStat>,
    #[serde(default)]
    pub top_shortcuts: Vec<RankedStat>,
    #[serde(default)]
    pub avg_query_len: f64,
    #[serde(default)]
    pub instant_action_pct: f64,
    #[serde(default)]
    pub late_night_events: u64,
    #[serde(default)]
    pub peak_day_date: Option<String>,
    #[serde(default)]
    pub peak_day_count: u64,
    #[serde(default)]
    pub clipboard_actions: u64,
    #[serde(default)]
    pub processes_killed: u64,
    #[serde(default)]
    pub apps_uninstalled: u64,
    pub estimated_time_saved_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncOp {
    pub hlc: String,
    pub op_type: String,
    pub entity_id: String,
    pub payload_json: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ApplyRemoteResult {
    pub applied: usize,
    pub touched_search: bool,
    pub touched_clipboard: bool,
    pub touched_config: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HistoryMaintenanceReport {
    pub expired_clipboard: usize,
    pub purged_tombstones: usize,
    pub pruned_blobs: usize,
    pub pruned_oplog: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ConfigFileOpPayload {
    rel_path: String,
    content_b64: String,
    content_hash: String,
    #[serde(default)]
    executable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FrecencyOpPayload {
    item_id: String,
    count: u32,
    last_used_ms: u64,
    hlc: String,
    #[serde(default)]
    delta: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct QueryAffinityOpPayload {
    query: String,
    item_id: String,
    count: u32,
    last_used_ms: u64,
    hlc: String,
    #[serde(default)]
    delta: u32,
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
                updated_hlc TEXT NOT NULL,
                deleted INTEGER NOT NULL DEFAULT 0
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

            CREATE TABLE IF NOT EXISTS sync_uploaded_blobs (
                hash TEXT PRIMARY KEY,
                uploaded_ms INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS synced_config_files (
                rel_path TEXT PRIMARY KEY,
                content_hash TEXT NOT NULL,
                executable INTEGER NOT NULL DEFAULT 0,
                deleted INTEGER NOT NULL DEFAULT 0,
                hlc TEXT NOT NULL
            );
            "#,
        )?;

        // Idempotent schema migration for pre-v0.3 databases missing `pinned_aliases.deleted`
        let has_alias_deleted: bool = {
            let mut stmt = conn.prepare("PRAGMA table_info(pinned_aliases)")?;
            let cols = stmt.query_map([], |r| r.get::<_, String>(1))?;
            cols.flatten().any(|c| c == "deleted")
        };
        if !has_alias_deleted {
            conn.execute(
                "ALTER TABLE pinned_aliases ADD COLUMN deleted INTEGER NOT NULL DEFAULT 0",
                [],
            )?;
        }

        // Resolve or generate a persistent unique device_id so two Macs with the same username never collide
        let hint = node_id.into();
        let persisted_device_id: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_meta WHERE key = 'device_id'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        let device_id = if !hint.trim().is_empty() {
            let clean = hint.trim().to_string();
            if persisted_device_id.is_none() {
                conn.execute(
                    "INSERT INTO sync_meta(key, value) VALUES ('device_id', ?1)
                     ON CONFLICT(key) DO NOTHING",
                    params![&clean],
                )?;
            }
            clean
        } else if let Some(existing) = persisted_device_id.filter(|s| !s.trim().is_empty()) {
            existing
        } else {
            let raw_uuid = uuid::Uuid::new_v4().simple().to_string();
            let generated = format!("dev-{}", &raw_uuid[..12]);
            conn.execute(
                "INSERT INTO sync_meta(key, value) VALUES ('device_id', ?1)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![&generated],
            )?;
            generated
        };

        let clock = Arc::new(HlcClock::new(device_id));
        if let Ok(Some(max_hlc)) = conn.query_row::<Option<String>, _, _>(
            "SELECT MAX(hlc) FROM sync_oplog",
            [],
            |r| r.get(0),
        ) {
            clock.seed_from_encoded(&max_hlc);
        }

        let db = Self {
            conn: Mutex::new(conn),
            clock,
            blobs,
        };
        let _ = db.deduplicate_clipboard_history();
        Ok(db)
    }

    pub fn device_id(&self) -> &str {
        self.clock.node_id()
    }

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    pub fn clock(&self) -> &Arc<HlcClock> {
        &self.clock
    }

    /// Flushes WAL frames into the main database file before clean shutdown or auto-update swap.
    pub fn checkpoint_wal(&self) -> Result<()> {
        let conn = self.conn.lock();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")?;
        Ok(())
    }

    pub fn record_usage(&self, item_id: &str) -> Result<FrecencyRecord> {
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let count: u32 = tx
            .query_row(
                "SELECT count FROM frecency WHERE item_id = ?1",
                params![item_id],
                |r| r.get::<_, u32>(0),
            )
            .optional()?
            .unwrap_or(0u32)
            .saturating_add(1);

        tx.execute(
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
        let payload = FrecencyOpPayload {
            item_id: rec.item_id.clone(),
            count: rec.count,
            last_used_ms: rec.last_used_ms,
            hlc: rec.hlc.clone(),
            delta: 1,
        };
        insert_oplog(&tx, &hlc, "frecency_upsert", item_id, &payload)?;
        tx.commit()?;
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
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let count: u32 = tx
            .query_row(
                "SELECT count FROM query_affinity WHERE query = ?1 AND item_id = ?2",
                params![&query, item_id],
                |r| r.get::<_, u32>(0),
            )
            .optional()?
            .unwrap_or(0u32)
            .saturating_add(1);

        tx.execute(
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
        let payload = QueryAffinityOpPayload {
            query: rec.query.clone(),
            item_id: rec.item_id.clone(),
            count: rec.count,
            last_used_ms: rec.last_used_ms,
            hlc: rec.hlc.clone(),
            delta: 1,
        };
        insert_oplog(
            &tx,
            &hlc,
            "query_affinity_upsert",
            &format!("{query}:{item_id}"),
            &payload,
        )?;
        tx.commit()?;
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

        let first_used_date: Option<String> = conn
            .query_row("SELECT MIN(local_date) FROM usage_events", [], |r| {
                r.get::<_, Option<String>>(0)
            })
            .unwrap_or(None);

        let total_wakes: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type = 'wake'",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let total_actions: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type NOT IN ('wake', 'shortcut')",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let apps_launched: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type = 'launch_app'",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let commands_run: u64 = conn.query_row(
            "SELECT COUNT(*) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type NOT IN ('wake', 'launch_app', 'shortcut')",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let unique_apps_used: u64 = conn.query_row(
            "SELECT COUNT(DISTINCT item_id) FROM usage_events
             WHERE (?1 = 1 OR year = ?2) AND event_type = 'launch_app' AND item_id IS NOT NULL",
            params![all_years as i32, year_filter],
            |r| r.get::<_, i64>(0),
        )? as u64;

        let aliases_count: u64 = conn.query_row(
            "SELECT COUNT(*) FROM pinned_aliases WHERE deleted = 0",
            [],
            |r| r.get::<_, i64>(0),
        )? as u64;

        // Daily activity heatmap & streak calculation
        let mut daily_heatmap = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT local_date, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'shortcut'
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
        let days_since_install = first_used_date
            .as_deref()
            .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
            .map(|first| (today.signed_duration_since(first).num_days().max(0) + 1) as u64)
            .unwrap_or(0);
        let actions_per_day = if active_days > 0 {
            ((total_actions as f64 / active_days as f64) * 10.0).round() / 10.0
        } else {
            0.0
        };
        let current_streak_days = match prev_date {
            Some(last) if today.signed_duration_since(last).num_days() <= 1 => run_streak,
            _ => 0,
        };

        // 24-hour distribution
        let mut hourly_distribution = vec![0u64; 24];
        {
            let mut stmt = conn.prepare(
                "SELECT hour, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'shortcut'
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
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'shortcut'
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
                        SUM(CASE WHEN event_type NOT IN ('wake', 'shortcut') THEN 1 ELSE 0 END)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type != 'shortcut'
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

        let busiest_month = monthly_activity
            .iter()
            .max_by_key(|m| (m.wakes + m.actions, m.actions))
            .filter(|m| m.wakes + m.actions > 0)
            .map(|m| m.month)
            .unwrap_or_else(|| Local::now().month());

        // Category breakdown (excluding bare wakes)
        let mut category_breakdown = Vec::new();
        let mut estimated_time_saved_secs = 0u64;
        {
            let mut stmt = conn.prepare(
                "SELECT category, COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type NOT IN ('wake', 'shortcut')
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

        // Top Apps (strictly app launches, excluding uninstalls)
        let mut top_apps = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(item_id, ''), COALESCE(MAX(item_title), item_id, 'App'), COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type = 'launch_app' AND item_id IS NOT NULL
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
                    icon_path: None,
                    icon_data_uri: None,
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
                 WHERE (?1 = 1 OR year = ?2) AND event_type NOT IN ('wake', 'shortcut') AND item_id IS NOT NULL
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
                    icon_path: None,
                    icon_data_uri: None,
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
                    icon_path: None,
                    icon_data_uri: None,
                })
            })?;
            for r in rows {
                top_aliases.push(r?);
            }
        }

        // Top Wake Sources (frontmost app when Beck was summoned)
        let mut top_wake_sources = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT frontmost_app, COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                   AND event_type = 'wake'
                   AND frontmost_app IS NOT NULL
                   AND frontmost_app != ''
                   AND frontmost_app != 'Beck'
                 GROUP BY frontmost_app
                 ORDER BY COUNT(*) DESC
                 LIMIT 6",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                let name: String = r.get(0)?;
                Ok(RankedStat {
                    id: name.clone(),
                    title: name,
                    category: "wake_source".into(),
                    count: r.get::<_, i64>(1)? as u64,
                    icon_path: None,
                    icon_data_uri: None,
                })
            })?;
            for r in rows {
                top_wake_sources.push(r?);
            }
        }

        // Top Recorded Shortcuts (granular shortcut events; caller also injects primary wake hotkey)
        let mut top_shortcuts = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT COALESCE(item_id, ''), COALESCE(MAX(item_title), item_id, ''), COUNT(*)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                   AND event_type = 'shortcut'
                   AND item_id IS NOT NULL
                   AND item_id != ''
                 GROUP BY item_id
                 ORDER BY COUNT(*) DESC
                 LIMIT 8",
            )?;
            let rows = stmt.query_map(params![all_years as i32, year_filter], |r| {
                Ok(RankedStat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    category: "shortcut".into(),
                    count: r.get::<_, i64>(2)? as u64,
                    icon_path: None,
                    icon_data_uri: None,
                })
            })?;
            for r in rows {
                top_shortcuts.push(r?);
            }
        }

        // Average keystrokes per action & zero-query instant hit ratio
        let (avg_query_len, zero_query_count): (f64, u64) = conn
            .query_row(
                "SELECT COALESCE(AVG(query_len), 0.0),
                        COALESCE(SUM(CASE WHEN query_len = 0 THEN 1 ELSE 0 END), 0)
                 FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type NOT IN ('wake', 'shortcut')",
                params![all_years as i32, year_filter],
                |r| Ok((r.get::<_, f64>(0)?, r.get::<_, i64>(1)? as u64)),
            )
            .unwrap_or((0.0, 0));
        let avg_query_len = (avg_query_len * 10.0).round() / 10.0;
        let instant_action_pct = if total_actions > 0 {
            ((zero_query_count as f64 / total_actions as f64) * 100.0).round()
        } else {
            0.0
        };

        // Late-night events (22:00 - 04:59)
        let late_night_events: u64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2)
                   AND event_type != 'shortcut'
                   AND (hour >= 22 OR hour < 5)",
                params![all_years as i32, year_filter],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0) as u64;

        // Busiest single day
        let (peak_day_date, peak_day_count) = daily_heatmap
            .iter()
            .max_by_key(|d| d.count)
            .map(|d| (Some(d.date.clone()), d.count))
            .unwrap_or((None, 0));

        // Geek toolkit highlights
        let clipboard_actions: u64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND category = 'clipboard'",
                params![all_years as i32, year_filter],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0) as u64;
        let processes_killed: u64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type = 'process_kill'",
                params![all_years as i32, year_filter],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0) as u64;
        let apps_uninstalled: u64 = conn
            .query_row(
                "SELECT COUNT(*) FROM usage_events
                 WHERE (?1 = 1 OR year = ?2) AND event_type = 'uninstall_app'",
                params![all_years as i32, year_filter],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0) as u64;

        Ok(UsageStatsReport {
            year,
            available_years,
            first_used_date,
            days_since_install,
            total_wakes,
            total_actions,
            apps_launched,
            commands_run,
            unique_apps_used,
            aliases_count,
            active_days,
            current_streak_days,
            longest_streak_days: longest_streak,
            peak_hour,
            busiest_weekday,
            busiest_month,
            actions_per_day,
            hourly_distribution,
            weekday_distribution,
            monthly_activity,
            daily_heatmap,
            category_breakdown,
            top_apps,
            top_items,
            top_aliases,
            top_wake_sources,
            top_shortcuts,
            avg_query_len,
            instant_action_pct,
            late_night_events,
            peak_day_date,
            peak_day_count,
            clipboard_actions,
            processes_killed,
            apps_uninstalled,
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
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO pinned_aliases(alias, item_id, updated_hlc, deleted)
             VALUES (?1, ?2, ?3, 0)
             ON CONFLICT(alias) DO UPDATE SET
               item_id = excluded.item_id,
               updated_hlc = excluded.updated_hlc,
               deleted = 0",
            params![&alias, item_id, &hlc],
        )?;
        insert_oplog(
            &tx,
            &hlc,
            "alias_set",
            &alias,
            &serde_json::json!({ "alias": alias, "item_id": item_id }),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn remove_pinned_alias(&self, alias: &str) -> Result<()> {
        let alias = alias.trim().to_lowercase();
        let hlc = self.clock.tick().encode();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO pinned_aliases(alias, item_id, updated_hlc, deleted)
             VALUES (?1, '', ?2, 1)
             ON CONFLICT(alias) DO UPDATE SET
               updated_hlc = excluded.updated_hlc,
               deleted = 1",
            params![&alias, &hlc],
        )?;
        insert_oplog(
            &tx,
            &hlc,
            "alias_remove",
            &alias,
            &serde_json::json!({ "alias": alias }),
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn load_pinned_aliases(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn.lock();
        let mut stmt = conn.prepare("SELECT alias, item_id FROM pinned_aliases WHERE deleted = 0")?;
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
        let normalized = normalize_text_for_hash(text);
        let content_hash = BlobStore::hash_bytes(normalized.as_bytes());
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
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        // Deduplicate by content_hash: bump updated_ms and un-delete if previously removed.
        let existing: Option<(String, bool, u64)> = tx
            .query_row(
                "SELECT id, pinned, created_ms FROM clipboard_items WHERE content_hash = ?1",
                params![&content_hash],
                |r| Ok((r.get(0)?, r.get::<_, i64>(1)? != 0, r.get::<_, i64>(2)? as u64)),
            )
            .optional()?;

        let (id, pinned, created_ms) = if let Some((eid, epin, ecreated)) = existing {
            tx.execute(
                "UPDATE clipboard_items
                 SET text_preview = ?1,
                     inline_content = ?2,
                     blob_hash = ?3,
                     byte_size = ?4,
                     updated_ms = ?5,
                     deleted = 0,
                     hlc = ?6,
                     source_bundle_id = COALESCE(?7, source_bundle_id),
                     source_app_name = COALESCE(?8, source_app_name)
                 WHERE id = ?9",
                params![
                    &text_preview,
                    &inline_content,
                    &blob_hash,
                    byte_size as i64,
                    now_ms as i64,
                    &hlc,
                    source_bundle_id,
                    source_app_name,
                    &eid
                ],
            )?;
            // Refresh FTS cleanly in case this item was previously deleted
            tx.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![&eid])?;
            tx.execute(
                "INSERT INTO clipboard_fts(id, text_preview, source_app_name) VALUES (?1, ?2, ?3)",
                params![&eid, &text_preview, source_app_name.unwrap_or("")],
            )?;
            (eid, epin, ecreated)
        } else {
            let new_id = uuid::Uuid::now_v7().to_string();
            tx.execute(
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
            tx.execute(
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
            content_hash: content_hash.clone(),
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

        insert_oplog(&tx, &hlc, "clipboard_upsert", &content_hash, &entry)?;
        tx.commit()?;
        Ok(entry)
    }

    pub fn list_clipboard(&self, query: &str, limit: usize) -> Result<Vec<ClipboardEntry>> {
        self.list_clipboard_filtered(query, None, limit)
    }

    /// Lists live clipboard items with optional kind/pinned filter and multi-token search
    /// across preview, full inline content, source app name, and kind.
    pub fn list_clipboard_filtered(
        &self,
        query: &str,
        kind_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ClipboardEntry>> {
        let conn = self.conn.lock();
        let mut sql = String::from(
            "SELECT id, kind, text_preview, inline_content, blob_hash, content_hash,
                    byte_size, image_width, image_height, color_hex,
                    source_bundle_id, source_app_name, pinned, created_ms, updated_ms, hlc
             FROM clipboard_items
             WHERE deleted = 0",
        );
        let mut bind_values: Vec<rusqlite::types::Value> = Vec::new();

        match kind_filter.map(str::trim).unwrap_or("") {
            "" | "all" => {}
            "pinned" => sql.push_str(" AND pinned = 1"),
            "text" | "image" | "url" | "files" | "color" => {
                sql.push_str(" AND kind = ?");
                bind_values.push(rusqlite::types::Value::Text(
                    kind_filter.unwrap().trim().to_string(),
                ));
            }
            _ => {}
        }

        // Split whitespace tokens and match each literally via INSTR(LOWER(...), ?)
        // so CJK, punctuation, '_', '%', URLs, and full inline_content all match accurately.
        for tok in query.split_whitespace().take(8) {
            let needle = tok.to_lowercase();
            sql.push_str(
                " AND (instr(lower(text_preview), ?) > 0
                    OR instr(lower(COALESCE(inline_content, '')), ?) > 0
                    OR instr(lower(COALESCE(source_app_name, '')), ?) > 0
                    OR instr(lower(kind), ?) > 0)",
            );
            for _ in 0..4 {
                bind_values.push(rusqlite::types::Value::Text(needle.clone()));
            }
        }

        sql.push_str(" ORDER BY pinned DESC, updated_ms DESC LIMIT ?");
        bind_values.push(rusqlite::types::Value::Integer(limit as i64));

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(bind_values), row_to_clipboard)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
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

    /// Bumps an existing clipboard entry to the top of history without duplicating or
    /// overwriting its original source app metadata (used when copying from history).
    pub fn touch_clipboard_item(&self, id: &str) -> Result<bool> {
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let existing: Option<ClipboardEntry> = tx
            .query_row(
                "SELECT id, kind, text_preview, inline_content, blob_hash, content_hash,
                        byte_size, image_width, image_height, color_hex,
                        source_bundle_id, source_app_name, pinned, created_ms, updated_ms, hlc
                 FROM clipboard_items WHERE id = ?1 AND deleted = 0",
                params![id],
                row_to_clipboard,
            )
            .optional()?;
        let Some(mut entry) = existing else {
            return Ok(false);
        };
        tx.execute(
            "UPDATE clipboard_items SET updated_ms = ?1, hlc = ?2 WHERE id = ?3",
            params![now_ms as i64, &hlc, id],
        )?;
        entry.updated_ms = now_ms;
        entry.hlc = hlc.clone();
        insert_oplog(&tx, &hlc, "clipboard_upsert", &entry.content_hash, &entry)?;
        tx.commit()?;
        Ok(true)
    }

    /// Idempotent deduplication pass across live clipboard entries (merges rows whose
    /// normalized text or image hash match, keeping the pinned / most recent entry).
    pub fn deduplicate_clipboard_history(&self) -> Result<usize> {
        let entries = self.list_clipboard("", 10_000)?;
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut duplicates: Vec<(String, String)> = Vec::new();
        let mut rehash: Vec<(String, String)> = Vec::new();

        for entry in &entries {
            let canonical_hash = if entry.kind == ClipboardKind::Image {
                entry
                    .blob_hash
                    .clone()
                    .unwrap_or_else(|| entry.content_hash.clone())
            } else {
                let full_text = self
                    .load_clipboard_full_text(entry)
                    .unwrap_or_else(|_| entry.text_preview.clone());
                let normalized = normalize_text_for_hash(&full_text);
                BlobStore::hash_bytes(normalized.as_bytes())
            };

            if !seen.insert(canonical_hash.clone()) {
                duplicates.push((entry.id.clone(), entry.content_hash.clone()));
            } else if entry.kind != ClipboardKind::Image && entry.content_hash != canonical_hash {
                rehash.push((entry.id.clone(), canonical_hash));
            }
        }

        if duplicates.is_empty() && rehash.is_empty() {
            return Ok(0);
        }

        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        for (dup_id, dup_hash) in &duplicates {
            let hlc = self.clock.tick().encode();
            tx.execute(
                "UPDATE clipboard_items SET deleted = 1, hlc = ?1 WHERE id = ?2",
                params![&hlc, dup_id],
            )?;
            tx.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![dup_id])?;
            insert_oplog(
                &tx,
                &hlc,
                "clipboard_delete",
                dup_hash,
                &serde_json::json!({ "id": dup_id, "content_hash": dup_hash }),
            )?;
        }

        for (win_id, new_hash) in &rehash {
            tx.execute(
                "DELETE FROM clipboard_items WHERE content_hash = ?1 AND deleted = 1 AND id != ?2",
                params![new_hash, win_id],
            )?;
            let conflict: bool = tx
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM clipboard_items WHERE content_hash = ?1 AND id != ?2)",
                    params![new_hash, win_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(1)
                != 0;
            if !conflict {
                let hlc = self.clock.tick().encode();
                tx.execute(
                    "UPDATE clipboard_items SET content_hash = ?1, hlc = ?2 WHERE id = ?3",
                    params![new_hash, &hlc, win_id],
                )?;
            }
        }

        tx.commit()?;
        Ok(duplicates.len())
    }

    pub fn toggle_clipboard_pin(&self, id: &str) -> Result<bool> {
        let hlc = self.clock.tick().encode();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let row: Option<(i64, String)> = tx
            .query_row(
                "SELECT pinned, content_hash FROM clipboard_items WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((pinned, content_hash)) = row else {
            return Ok(false);
        };
        let next = if pinned == 0 { 1 } else { 0 };
        tx.execute(
            "UPDATE clipboard_items SET pinned = ?1, hlc = ?2 WHERE id = ?3",
            params![next, &hlc, id],
        )?;
        insert_oplog(
            &tx,
            &hlc,
            "clipboard_pin",
            &content_hash,
            &serde_json::json!({ "id": id, "content_hash": content_hash, "pinned": next != 0 }),
        )?;
        tx.commit()?;
        Ok(next != 0)
    }

    pub fn delete_clipboard_item(&self, id: &str) -> Result<()> {
        let now_ms = current_unix_ms();
        let hlc = self.clock.tick().encode();
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        let content_hash: Option<String> = tx
            .query_row(
                "SELECT content_hash FROM clipboard_items WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(content_hash) = content_hash else {
            return Ok(());
        };
        tx.execute(
            "UPDATE clipboard_items SET deleted = 1, updated_ms = ?1, hlc = ?2 WHERE id = ?3",
            params![now_ms as i64, &hlc, id],
        )?;
        tx.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![id])?;
        insert_oplog(
            &tx,
            &hlc,
            "clipboard_delete",
            &content_hash,
            &serde_json::json!({ "id": id, "content_hash": content_hash }),
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Soft-deletes all unpinned live clipboard entries, writes sync tombstones,
    /// and immediately reclaims orphaned local blobs.
    pub fn clear_unpinned_clipboard(&self) -> Result<usize> {
        let now_ms = current_unix_ms();
        let targets: Vec<(String, String)> = {
            let conn = self.conn.lock();
            let mut stmt = conn.prepare(
                "SELECT id, content_hash FROM clipboard_items WHERE pinned = 0 AND deleted = 0",
            )?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            rows.flatten().collect()
        };
        if targets.is_empty() {
            return Ok(0);
        }
        {
            let mut conn = self.conn.lock();
            let tx = conn.transaction()?;
            for (id, content_hash) in &targets {
                let hlc = self.clock.tick().encode();
                tx.execute(
                    "UPDATE clipboard_items SET deleted = 1, updated_ms = ?1, hlc = ?2 WHERE id = ?3",
                    params![now_ms as i64, &hlc, id],
                )?;
                tx.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![id])?;
                insert_oplog(
                    &tx,
                    &hlc,
                    "clipboard_delete",
                    content_hash,
                    &serde_json::json!({ "id": id, "content_hash": content_hash }),
                )?;
            }
            tx.commit()?;
        }
        let _ = self.prune_orphaned_local_blobs();
        Ok(targets.len())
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

    /// Physically deletes old soft-deleted clipboard tombstones once they age past the sync window.
    pub fn purge_old_clipboard_tombstones(&self, tombstone_retention_days: u32) -> Result<usize> {
        let cutoff_ms = current_unix_ms()
            .saturating_sub(tombstone_retention_days.max(1) as u64 * 24 * 60 * 60 * 1000);
        let conn = self.conn.lock();
        let purged = conn.execute(
            "DELETE FROM clipboard_items WHERE deleted = 1 AND updated_ms < ?1",
            params![cutoff_ms as i64],
        )?;
        Ok(purged)
    }

    /// Bounds local `sync_oplog` growth when remote S3 sync is disabled.
    pub fn prune_inactive_oplog(&self, retention_days: u32, max_rows: usize) -> Result<usize> {
        let cutoff_ms =
            current_unix_ms().saturating_sub(retention_days.max(1) as u64 * 24 * 60 * 60 * 1000);
        let cutoff_prefix = format!("{cutoff_ms:016x}-");
        let conn = self.conn.lock();
        let aged = conn.execute(
            "DELETE FROM sync_oplog WHERE hlc < ?1",
            params![&cutoff_prefix],
        )?;
        let capped = conn.execute(
            "DELETE FROM sync_oplog
             WHERE hlc IN (
                SELECT hlc FROM sync_oplog
                ORDER BY hlc DESC
                LIMIT -1 OFFSET ?1
             )",
            params![max_rows as i64],
        )?;
        Ok(aged + capped)
    }

    /// Runs full local history rotation and storage maintenance:
    /// expires unpinned clipboard items, purges aged tombstones, removes orphaned blobs,
    /// bounds `sync_oplog`, and passively checkpoints SQLite WAL.
    pub fn run_history_maintenance(
        &self,
        retention_days: u32,
        max_items: usize,
        sync_enabled: bool,
        oplog_retention_days: u32,
    ) -> Result<HistoryMaintenanceReport> {
        let expired_clipboard = self.prune_expired_clipboard(retention_days, max_items)?;
        let tombstone_days = if sync_enabled {
            oplog_retention_days.max(30)
        } else {
            7
        };
        let purged_tombstones = self.purge_old_clipboard_tombstones(tombstone_days)?;
        let pruned_blobs = self.prune_orphaned_local_blobs()?;
        let pruned_oplog = if sync_enabled {
            self.prune_synced_oplog(oplog_retention_days.max(30))?
        } else {
            self.prune_inactive_oplog(oplog_retention_days.max(7), 2000)?
        };
        if expired_clipboard + purged_tombstones + pruned_blobs + pruned_oplog > 0 {
            let conn = self.conn.lock();
            let _ = conn.execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(PASSIVE);");
        }
        Ok(HistoryMaintenanceReport {
            expired_clipboard,
            purged_tombstones,
            pruned_blobs,
            pruned_oplog,
        })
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

    pub fn pending_sync_ops_count(&self) -> Result<usize> {
        let conn = self.conn.lock();
        let cnt: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sync_oplog WHERE synced = 0",
            [],
            |r| r.get(0),
        )?;
        Ok(cnt.max(0) as usize)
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

    pub fn is_blob_uploaded(&self, hash: &str) -> Result<bool> {
        let conn = self.conn.lock();
        let found: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM sync_uploaded_blobs WHERE hash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    pub fn mark_blob_uploaded(&self, hash: &str) -> Result<()> {
        let now_ms = current_unix_ms() as i64;
        let conn = self.conn.lock();
        conn.execute(
            "INSERT INTO sync_uploaded_blobs(hash, uploaded_ms) VALUES (?1, ?2)
             ON CONFLICT(hash) DO UPDATE SET uploaded_ms = excluded.uploaded_ms",
            params![hash, now_ms],
        )?;
        Ok(())
    }

    /// Deletes already-synced oplog entries older than `retention_days` so `state.db` stays compact.
    pub fn prune_synced_oplog(&self, retention_days: u32) -> Result<usize> {
        let cutoff_ms =
            current_unix_ms().saturating_sub(retention_days.max(1) as u64 * 24 * 60 * 60 * 1000);
        let cutoff_prefix = format!("{cutoff_ms:016x}-");
        let conn = self.conn.lock();
        let deleted = conn.execute(
            "DELETE FROM sync_oplog WHERE synced = 1 AND hlc < ?1",
            params![&cutoff_prefix],
        )?;
        Ok(deleted)
    }

    /// Removes local files in `blobs/` no longer referenced by any live clipboard item.
    pub fn prune_orphaned_local_blobs(&self) -> Result<usize> {
        let live_hashes: std::collections::HashSet<String> = {
            let conn = self.conn.lock();
            let mut stmt = conn.prepare(
                "SELECT DISTINCT blob_hash FROM clipboard_items
                 WHERE deleted = 0 AND blob_hash IS NOT NULL",
            )?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.flatten().collect()
        };
        let mut removed = 0usize;
        for hash in self.blobs.list_hashes()? {
            if !live_hashes.contains(&hash) {
                let _ = self.blobs.delete(&hash);
                let conn = self.conn.lock();
                let _ = conn.execute("DELETE FROM sync_uploaded_blobs WHERE hash = ?1", params![&hash]);
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Scans `~/.config/beck/` (`config.toml`, `snippets/`, `prompts/`, `scripts/`, excluding
    /// `local.toml` and `.git`) and emits encrypted HLC oplog entries for created, modified, or
    /// deleted files when running in unified S3/R2 all-in-one sync mode.
    pub fn scan_local_config_files(&self, config_dir: &Path) -> Result<usize> {
        let on_disk = collect_syncable_config_files(config_dir)?;
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;

        let mut tracked: HashMap<String, (String, bool, bool)> = HashMap::new();
        {
            let mut stmt = tx.prepare(
                "SELECT rel_path, content_hash, executable, deleted FROM synced_config_files",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                    r.get::<_, i64>(3)? != 0,
                ))
            })?;
            for row in rows {
                let (path, hash, exec, del) = row?;
                tracked.insert(path, (hash, exec, del));
            }
        }

        let mut emitted = 0usize;
        let mut seen = HashSet::new();

        for (rel_path, (bytes, executable)) in on_disk {
            seen.insert(rel_path.clone());
            let hash = BlobStore::hash_bytes(&bytes);
            let unchanged = matches!(
                tracked.get(&rel_path),
                Some((prev_hash, prev_exec, false)) if prev_hash == &hash && *prev_exec == executable
            );
            if unchanged {
                continue;
            }
            let hlc = self.clock.tick().encode();
            tx.execute(
                "INSERT INTO synced_config_files(rel_path, content_hash, executable, deleted, hlc)
                 VALUES (?1, ?2, ?3, 0, ?4)
                 ON CONFLICT(rel_path) DO UPDATE SET
                   content_hash = excluded.content_hash,
                   executable = excluded.executable,
                   deleted = 0,
                   hlc = excluded.hlc",
                params![&rel_path, &hash, if executable { 1 } else { 0 }, &hlc],
            )?;
            let payload = ConfigFileOpPayload {
                rel_path: rel_path.clone(),
                content_b64: base64::engine::general_purpose::STANDARD.encode(&bytes),
                content_hash: hash,
                executable,
            };
            insert_oplog(&tx, &hlc, "config_file_upsert", &rel_path, &payload)?;
            emitted += 1;
        }

        for (rel_path, (_hash, _exec, was_deleted)) in tracked {
            if !was_deleted && !seen.contains(&rel_path) {
                let hlc = self.clock.tick().encode();
                tx.execute(
                    "UPDATE synced_config_files SET deleted = 1, hlc = ?1 WHERE rel_path = ?2",
                    params![&hlc, &rel_path],
                )?;
                insert_oplog(
                    &tx,
                    &hlc,
                    "config_file_delete",
                    &rel_path,
                    &serde_json::json!({ "rel_path": rel_path }),
                )?;
                emitted += 1;
            }
        }

        tx.commit()?;
        Ok(emitted)
    }

    /// Applies remote HLC ops atomically using deterministic LWW + additive delta counters.
    pub fn apply_remote_ops(&self, ops: &[SyncOp]) -> Result<ApplyRemoteResult> {
        self.apply_remote_ops_with_config_dir(ops, None)
    }

    /// Applies remote HLC ops and, when `config_dir` is provided, reconciles synced config files
    /// (`config.toml`, `snippets/`, `prompts/`, `scripts/`) directly onto disk atomically.
    pub fn apply_remote_ops_with_config_dir(
        &self,
        ops: &[SyncOp],
        config_dir: Option<&Path>,
    ) -> Result<ApplyRemoteResult> {
        let mut result = ApplyRemoteResult::default();
        if ops.is_empty() {
            return Ok(result);
        }
        let mut conn = self.conn.lock();
        let tx = conn.transaction()?;
        for op in ops {
            if let Ok(remote_ts) = HlcTimestamp::parse(&op.hlc) {
                self.clock.receive(&remote_ts);
            }
            let already_exists: bool = tx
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
                    if let Ok(rec) = serde_json::from_str::<FrecencyOpPayload>(&op.payload_json) {
                        if rec.delta > 0 {
                            tx.execute(
                                "INSERT INTO frecency(item_id, count, last_used_ms, hlc)
                                 VALUES (?1, ?2, ?3, ?4)
                                 ON CONFLICT(item_id) DO UPDATE SET
                                   count = frecency.count + ?5,
                                   last_used_ms = MAX(frecency.last_used_ms, excluded.last_used_ms),
                                   hlc = CASE WHEN excluded.hlc > frecency.hlc THEN excluded.hlc ELSE frecency.hlc END",
                                params![&rec.item_id, rec.count.max(rec.delta), rec.last_used_ms as i64, &op.hlc, rec.delta],
                            )?;
                        } else {
                            tx.execute(
                                "INSERT INTO frecency(item_id, count, last_used_ms, hlc)
                                 VALUES (?1, ?2, ?3, ?4)
                                 ON CONFLICT(item_id) DO UPDATE SET
                                   count = MAX(frecency.count, excluded.count),
                                   last_used_ms = MAX(frecency.last_used_ms, excluded.last_used_ms),
                                   hlc = CASE WHEN excluded.hlc > frecency.hlc THEN excluded.hlc ELSE frecency.hlc END",
                                params![&rec.item_id, rec.count, rec.last_used_ms as i64, &op.hlc],
                            )?;
                        }
                        result.touched_search = true;
                    }
                }
                "query_affinity_upsert" => {
                    if let Ok(rec) = serde_json::from_str::<QueryAffinityOpPayload>(&op.payload_json) {
                        if rec.delta > 0 {
                            tx.execute(
                                "INSERT INTO query_affinity(query, item_id, count, last_used_ms, hlc)
                                 VALUES (?1, ?2, ?3, ?4, ?5)
                                 ON CONFLICT(query, item_id) DO UPDATE SET
                                   count = query_affinity.count + ?6,
                                   last_used_ms = MAX(query_affinity.last_used_ms, excluded.last_used_ms),
                                   hlc = CASE WHEN excluded.hlc > query_affinity.hlc THEN excluded.hlc ELSE query_affinity.hlc END",
                                params![&rec.query, &rec.item_id, rec.count.max(rec.delta), rec.last_used_ms as i64, &op.hlc, rec.delta],
                            )?;
                        } else {
                            tx.execute(
                                "INSERT INTO query_affinity(query, item_id, count, last_used_ms, hlc)
                                 VALUES (?1, ?2, ?3, ?4, ?5)
                                 ON CONFLICT(query, item_id) DO UPDATE SET
                                   count = MAX(query_affinity.count, excluded.count),
                                   last_used_ms = MAX(query_affinity.last_used_ms, excluded.last_used_ms),
                                   hlc = CASE WHEN excluded.hlc > query_affinity.hlc THEN excluded.hlc ELSE query_affinity.hlc END",
                                params![&rec.query, &rec.item_id, rec.count, rec.last_used_ms as i64, &op.hlc],
                            )?;
                        }
                        result.touched_search = true;
                    }
                }
                "alias_set" => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                        && let (Some(alias), Some(item_id)) = (
                            v.get("alias").and_then(|s| s.as_str()),
                            v.get("item_id").and_then(|s| s.as_str()),
                        )
                    {
                        tx.execute(
                            "INSERT INTO pinned_aliases(alias, item_id, updated_hlc, deleted)
                             VALUES (?1, ?2, ?3, 0)
                             ON CONFLICT(alias) DO UPDATE SET
                               item_id = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN excluded.item_id ELSE pinned_aliases.item_id END,
                               deleted = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN 0 ELSE pinned_aliases.deleted END,
                               updated_hlc = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN excluded.updated_hlc ELSE pinned_aliases.updated_hlc END",
                            params![alias, item_id, &op.hlc],
                        )?;
                        result.touched_search = true;
                    }
                }
                "alias_remove" => {
                    tx.execute(
                        "INSERT INTO pinned_aliases(alias, item_id, updated_hlc, deleted)
                         VALUES (?1, '', ?2, 1)
                         ON CONFLICT(alias) DO UPDATE SET
                           deleted = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN 1 ELSE pinned_aliases.deleted END,
                           updated_hlc = CASE WHEN excluded.updated_hlc > pinned_aliases.updated_hlc THEN excluded.updated_hlc ELSE pinned_aliases.updated_hlc END",
                        params![&op.entity_id, &op.hlc],
                    )?;
                    result.touched_search = true;
                }
                "clipboard_upsert" => {
                    if let Ok(entry) = serde_json::from_str::<ClipboardEntry>(&op.payload_json) {
                        tx.execute(
                            "INSERT INTO clipboard_items(
                                id, kind, text_preview, inline_content, blob_hash, content_hash,
                                byte_size, image_width, image_height, color_hex,
                                source_bundle_id, source_app_name, pinned, created_ms, updated_ms, deleted, hlc
                            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, 0, ?16)
                            ON CONFLICT(content_hash) DO UPDATE SET
                                text_preview = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.text_preview ELSE clipboard_items.text_preview END,
                                inline_content = CASE WHEN excluded.hlc > clipboard_items.hlc THEN COALESCE(excluded.inline_content, clipboard_items.inline_content) ELSE clipboard_items.inline_content END,
                                blob_hash = CASE WHEN excluded.hlc > clipboard_items.hlc THEN COALESCE(excluded.blob_hash, clipboard_items.blob_hash) ELSE clipboard_items.blob_hash END,
                                source_bundle_id = CASE WHEN excluded.hlc > clipboard_items.hlc THEN COALESCE(excluded.source_bundle_id, clipboard_items.source_bundle_id) ELSE clipboard_items.source_bundle_id END,
                                source_app_name = CASE WHEN excluded.hlc > clipboard_items.hlc THEN COALESCE(excluded.source_app_name, clipboard_items.source_app_name) ELSE clipboard_items.source_app_name END,
                                updated_ms = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.updated_ms ELSE clipboard_items.updated_ms END,
                                pinned = CASE WHEN excluded.hlc > clipboard_items.hlc THEN excluded.pinned ELSE clipboard_items.pinned END,
                                deleted = CASE WHEN excluded.hlc > clipboard_items.hlc THEN 0 ELSE clipboard_items.deleted END,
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
                        // Sync FTS5 cleanly using the winning row's actual id & state (never duplicates)
                        if let Ok(Some((actual_id, is_deleted, preview, src))) = tx
                            .query_row(
                                "SELECT id, deleted, text_preview, COALESCE(source_app_name, '')
                                 FROM clipboard_items WHERE content_hash = ?1",
                                params![&entry.content_hash],
                                |r| {
                                    Ok((
                                        r.get::<_, String>(0)?,
                                        r.get::<_, i64>(1)? != 0,
                                        r.get::<_, String>(2)?,
                                        r.get::<_, String>(3)?,
                                    ))
                                },
                            )
                            .optional()
                        {
                            let _ = tx.execute("DELETE FROM clipboard_fts WHERE id = ?1", params![&actual_id]);
                            if !is_deleted {
                                let _ = tx.execute(
                                    "INSERT INTO clipboard_fts(id, text_preview, source_app_name) VALUES (?1, ?2, ?3)",
                                    params![&actual_id, &preview, &src],
                                );
                            }
                        }
                        result.touched_clipboard = true;
                    }
                }
                "clipboard_pin" => {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                        && let Some(pinned) = v.get("pinned").and_then(|b| b.as_bool())
                    {
                        let content_hash = v
                            .get("content_hash")
                            .and_then(|s| s.as_str())
                            .unwrap_or(&op.entity_id);
                        let item_id = v.get("id").and_then(|s| s.as_str()).unwrap_or(&op.entity_id);
                        let changed = tx.execute(
                            "UPDATE clipboard_items SET pinned = ?1, hlc = ?2
                             WHERE (content_hash = ?3 OR id = ?4) AND hlc < ?2",
                            params![if pinned { 1 } else { 0 }, &op.hlc, content_hash, item_id],
                        )?;
                        if changed > 0 {
                            result.touched_clipboard = true;
                        }
                    }
                }
                "clipboard_delete" => {
                    let v = serde_json::from_str::<serde_json::Value>(&op.payload_json).ok();
                    let content_hash = v
                        .as_ref()
                        .and_then(|val| val.get("content_hash").and_then(|s| s.as_str()))
                        .unwrap_or(&op.entity_id);
                    let item_id = v
                        .as_ref()
                        .and_then(|val| val.get("id").and_then(|s| s.as_str()))
                        .unwrap_or(&op.entity_id);
                    let changed = tx.execute(
                        "UPDATE clipboard_items SET deleted = 1, hlc = ?1
                         WHERE (content_hash = ?2 OR id = ?3) AND hlc < ?1",
                        params![&op.hlc, content_hash, item_id],
                    )?;
                    if changed > 0 {
                        let _ = tx.execute(
                            "DELETE FROM clipboard_fts
                             WHERE id IN (
                                SELECT id FROM clipboard_items
                                WHERE (content_hash = ?1 OR id = ?2) AND deleted = 1
                             )",
                            params![content_hash, item_id],
                        );
                        result.touched_clipboard = true;
                    }
                }
                "config_file_upsert" => {
                    if let Ok(cf) = serde_json::from_str::<ConfigFileOpPayload>(&op.payload_json)
                        && is_safe_syncable_rel_path(&cf.rel_path)
                    {
                        let prev_hlc: Option<String> = tx
                            .query_row(
                                "SELECT hlc FROM synced_config_files WHERE rel_path = ?1",
                                params![&cf.rel_path],
                                |r| r.get(0),
                            )
                            .optional()?;
                        let wins = prev_hlc
                            .as_deref()
                            .map(|h| op.hlc.as_str() > h)
                            .unwrap_or(true);
                        if wins
                            && let Ok(bytes) =
                                base64::engine::general_purpose::STANDARD.decode(&cf.content_b64)
                        {
                            tx.execute(
                                "INSERT INTO synced_config_files(rel_path, content_hash, executable, deleted, hlc)
                                 VALUES (?1, ?2, ?3, 0, ?4)
                                 ON CONFLICT(rel_path) DO UPDATE SET
                                   content_hash = excluded.content_hash,
                                   executable = excluded.executable,
                                   deleted = 0,
                                   hlc = excluded.hlc",
                                params![
                                    &cf.rel_path,
                                    &cf.content_hash,
                                    if cf.executable { 1 } else { 0 },
                                    &op.hlc
                                ],
                            )?;
                            if let Some(dir) = config_dir {
                                write_config_file_atomic(dir, &cf.rel_path, &bytes, cf.executable)?;
                            }
                            result.touched_config = true;
                        }
                    }
                }
                "config_file_delete" => {
                    let rel_path = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                        .ok()
                        .and_then(|v| {
                            v.get("rel_path")
                                .and_then(|s| s.as_str())
                                .map(str::to_string)
                        })
                        .unwrap_or_else(|| op.entity_id.clone());
                    if is_safe_syncable_rel_path(&rel_path) {
                        let prev_hlc: Option<String> = tx
                            .query_row(
                                "SELECT hlc FROM synced_config_files WHERE rel_path = ?1",
                                params![&rel_path],
                                |r| r.get(0),
                            )
                            .optional()?;
                        let wins = prev_hlc
                            .as_deref()
                            .map(|h| op.hlc.as_str() > h)
                            .unwrap_or(true);
                        if wins {
                            tx.execute(
                                "INSERT INTO synced_config_files(rel_path, content_hash, executable, deleted, hlc)
                                 VALUES (?1, '', 0, 1, ?2)
                                 ON CONFLICT(rel_path) DO UPDATE SET
                                   deleted = 1,
                                   hlc = excluded.hlc",
                                params![&rel_path, &op.hlc],
                            )?;
                            if let Some(dir) = config_dir {
                                let target = dir.join(&rel_path);
                                if target.exists() {
                                    let _ = std::fs::remove_file(target);
                                }
                            }
                            result.touched_config = true;
                        }
                    }
                }
                _ => {}
            }

            tx.execute(
                "INSERT OR IGNORE INTO sync_oplog(hlc, op_type, entity_id, payload_json, synced)
                 VALUES (?1, ?2, ?3, ?4, 1)",
                params![&op.hlc, &op.op_type, &op.entity_id, &op.payload_json],
            )?;
            result.applied += 1;
        }
        tx.commit()?;
        Ok(result)
    }

    /// Exports a full compacted state snapshot preserving real HLCs, `query_affinity`, and tombstones.
    pub fn export_snapshot_ops(&self) -> Result<Vec<SyncOp>> {
        self.export_snapshot_ops_with_config_dir(None)
    }

    pub fn export_snapshot_ops_with_config_dir(
        &self,
        config_dir: Option<&Path>,
    ) -> Result<Vec<SyncOp>> {
        let mut ops = Vec::new();
        for rec in self.load_all_frecency()?.into_values() {
            let payload = FrecencyOpPayload {
                item_id: rec.item_id.clone(),
                count: rec.count,
                last_used_ms: rec.last_used_ms,
                hlc: rec.hlc.clone(),
                delta: 0,
            };
            ops.push(SyncOp {
                hlc: rec.hlc,
                op_type: "frecency_upsert".into(),
                entity_id: rec.item_id,
                payload_json: serde_json::to_string(&payload)?,
            });
        }
        for rec in self.load_all_query_affinity()?.into_values() {
            let entity_id = format!("{}:{}", rec.query, rec.item_id);
            let payload = QueryAffinityOpPayload {
                query: rec.query,
                item_id: rec.item_id,
                count: rec.count,
                last_used_ms: rec.last_used_ms,
                hlc: rec.hlc.clone(),
                delta: 0,
            };
            ops.push(SyncOp {
                hlc: rec.hlc,
                op_type: "query_affinity_upsert".into(),
                entity_id,
                payload_json: serde_json::to_string(&payload)?,
            });
        }
        // Preserve real `updated_hlc` and deleted tombstones for pinned aliases
        {
            let conn = self.conn.lock();
            let mut stmt =
                conn.prepare("SELECT alias, item_id, updated_hlc, deleted FROM pinned_aliases")?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)? != 0,
                ))
            })?;
            for row in rows {
                let (alias, item_id, updated_hlc, deleted) = row?;
                if deleted {
                    ops.push(SyncOp {
                        hlc: updated_hlc,
                        op_type: "alias_remove".into(),
                        entity_id: alias.clone(),
                        payload_json: serde_json::json!({ "alias": alias }).to_string(),
                    });
                } else {
                    ops.push(SyncOp {
                        hlc: updated_hlc,
                        op_type: "alias_set".into(),
                        entity_id: alias.clone(),
                        payload_json: serde_json::json!({ "alias": alias, "item_id": item_id })
                            .to_string(),
                    });
                }
            }
        }
        // Export live clipboard entries
        for entry in self.list_clipboard("", 2000)? {
            ops.push(SyncOp {
                hlc: entry.hlc.clone(),
                op_type: "clipboard_upsert".into(),
                entity_id: entry.content_hash.clone(),
                payload_json: serde_json::to_string(&entry)?,
            });
        }
        // Export recent clipboard delete tombstones (last 30 days) so deletions survive compaction
        {
            let cutoff_ms = current_unix_ms().saturating_sub(30 * 24 * 60 * 60 * 1000) as i64;
            let conn = self.conn.lock();
            let mut stmt = conn.prepare(
                "SELECT id, content_hash, hlc FROM clipboard_items
                 WHERE deleted = 1 AND updated_ms >= ?1 LIMIT 2000",
            )?;
            let rows = stmt.query_map(params![cutoff_ms], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?;
            for row in rows {
                let (id, content_hash, hlc) = row?;
                ops.push(SyncOp {
                    hlc,
                    op_type: "clipboard_delete".into(),
                    entity_id: content_hash.clone(),
                    payload_json: serde_json::json!({ "id": id, "content_hash": content_hash })
                        .to_string(),
                });
            }
        }
        // Export synced config files & tombstones when running in all-in-one S3 mode
        if let Some(dir) = config_dir {
            let conn = self.conn.lock();
            let mut stmt = conn.prepare(
                "SELECT rel_path, content_hash, executable, deleted, hlc FROM synced_config_files",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)? != 0,
                    r.get::<_, i64>(3)? != 0,
                    r.get::<_, String>(4)?,
                ))
            })?;
            for row in rows {
                let (rel_path, content_hash, executable, deleted, hlc) = row?;
                if !is_safe_syncable_rel_path(&rel_path) {
                    continue;
                }
                if deleted {
                    ops.push(SyncOp {
                        hlc,
                        op_type: "config_file_delete".into(),
                        entity_id: rel_path.clone(),
                        payload_json: serde_json::json!({ "rel_path": rel_path }).to_string(),
                    });
                } else if let Ok(bytes) = std::fs::read(dir.join(&rel_path)) {
                    let payload = ConfigFileOpPayload {
                        rel_path: rel_path.clone(),
                        content_b64: base64::engine::general_purpose::STANDARD.encode(&bytes),
                        content_hash,
                        executable,
                    };
                    ops.push(SyncOp {
                        hlc,
                        op_type: "config_file_upsert".into(),
                        entity_id: rel_path,
                        payload_json: serde_json::to_string(&payload)?,
                    });
                }
            }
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

    pub fn is_onboarding_completed(&self) -> bool {
        self.get_sync_meta("onboarding_completed")
            .ok()
            .flatten()
            .as_deref()
            == Some("1")
    }

    pub fn mark_onboarding_completed(&self) -> Result<()> {
        self.set_sync_meta("onboarding_completed", "1")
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

const MAX_SYNC_CONFIG_FILE_BYTES: usize = 1024 * 1024;

/// Strictly validates relative paths allowed in all-in-one S3 config sync (prevents traversal & skips local.toml).
fn is_safe_syncable_rel_path(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') {
        return false;
    }
    let p = Path::new(rel);
    if p.is_absolute() {
        return false;
    }
    let mut comps = Vec::new();
    for c in p.components() {
        match c {
            Component::Normal(os) => {
                let s = os.to_string_lossy();
                if s == ".git" || s == ".DS_Store" || s.ends_with(".tmp") {
                    return false;
                }
                comps.push(s.to_string());
            }
            _ => return false,
        }
    }
    if comps.is_empty() {
        return false;
    }
    if comps.len() == 1 {
        return comps[0] == "config.toml";
    }
    matches!(comps[0].as_str(), "snippets" | "prompts" | "scripts")
}

fn collect_syncable_config_files(config_dir: &Path) -> Result<HashMap<String, (Vec<u8>, bool)>> {
    let mut out = HashMap::new();
    let cfg_file = config_dir.join("config.toml");
    if cfg_file.is_file()
        && let Ok(bytes) = std::fs::read(&cfg_file)
        && bytes.len() <= MAX_SYNC_CONFIG_FILE_BYTES
    {
        out.insert("config.toml".to_string(), (bytes, false));
    }
    for sub in ["snippets", "prompts", "scripts"] {
        let dir = config_dir.join(sub);
        if dir.is_dir() {
            walk_syncable_subdir(config_dir, &dir, &mut out)?;
        }
    }
    Ok(out)
}

fn walk_syncable_subdir(
    root: &Path,
    dir: &Path,
    out: &mut HashMap<String, (Vec<u8>, bool)>,
) -> Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            walk_syncable_subdir(root, &path, out)?;
        } else if meta.is_file() {
            if meta.len() as usize > MAX_SYNC_CONFIG_FILE_BYTES {
                continue;
            }
            let Ok(rel) = path.strip_prefix(root) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if !is_safe_syncable_rel_path(&rel_str) {
                continue;
            }
            if let Ok(bytes) = std::fs::read(&path) {
                #[cfg(unix)]
                let executable = {
                    use std::os::unix::fs::PermissionsExt;
                    (meta.permissions().mode() & 0o111) != 0
                };
                #[cfg(not(unix))]
                let executable = false;
                out.insert(rel_str, (bytes, executable));
            }
        }
    }
    Ok(())
}

fn write_config_file_atomic(
    config_dir: &Path,
    rel_path: &str,
    bytes: &[u8],
    executable: bool,
) -> Result<()> {
    let target = config_dir.join(rel_path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("sync.tmp");
    std::fs::write(&tmp, bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = if executable { 0o755 } else { 0o644 };
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode));
    }
    #[cfg(not(unix))]
    let _ = executable;
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

fn normalize_text_for_hash(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_string()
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
        assert_eq!(applied.applied, 2);
        assert!(applied.touched_clipboard);
        assert_eq!(db2.list_clipboard("", 10).unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(base);
        let _ = std::fs::remove_dir_all(base2);
    }

    #[test]
    fn cross_device_clipboard_dedup_pin_delete_fts_and_snapshot_converge() {
        let b1 = std::env::temp_dir().join(format!("beck-sync-db1-{}", uuid::Uuid::new_v4()));
        let b2 = std::env::temp_dir().join(format!("beck-sync-db2-{}", uuid::Uuid::new_v4()));
        let b3 = std::env::temp_dir().join(format!("beck-sync-db3-{}", uuid::Uuid::new_v4()));

        let db1 = StateDb::open(&b1.join("state.db"), BlobStore::new(b1.join("blobs")).unwrap(), "").unwrap();
        let db2 = StateDb::open(&b2.join("state.db"), BlobStore::new(b2.join("blobs")).unwrap(), "").unwrap();
        // Persistent device IDs must be unique across devices even with empty hint
        assert_ne!(db1.device_id(), db2.device_id());

        // Both devices independently copy the exact same text -> different local UUIDs, same content_hash
        let c1 = db1.record_clipboard_text("shared-secret-token", None, None, Some("Notes")).unwrap();
        let c2 = db2.record_clipboard_text("shared-secret-token", None, None, Some("Notes")).unwrap();
        assert_ne!(c1.id, c2.id);
        assert_eq!(c1.content_hash, c2.content_hash);

        // Device 1 pins it strictly later, then syncs to Device 2 -> Device 2 must see pinned=true despite different UUID!
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(db1.toggle_clipboard_pin(&c1.id).unwrap());
        let ops1 = db1.pending_sync_ops(50).unwrap();
        let res = db2.apply_remote_ops(&ops1).unwrap();
        assert!(res.touched_clipboard);
        let list2 = db2.list_clipboard("shared-secret", 10).unwrap();
        assert_eq!(list2.len(), 1); // FTS must not duplicate rows
        assert!(list2[0].pinned);

        // Stale delete (older HLC) must NOT remove FTS entry of live item
        let stale_del = SyncOp {
            hlc: "0000000000000001-0000-stale".into(),
            op_type: "clipboard_delete".into(),
            entity_id: c1.content_hash.clone(),
            payload_json: serde_json::json!({ "id": c1.id, "content_hash": c1.content_hash }).to_string(),
        };
        db2.apply_remote_ops(&[stale_del]).unwrap();
        assert_eq!(db2.list_clipboard("shared-secret", 10).unwrap().len(), 1);

        // Multi-device frecency & query_affinity accumulate counts rather than taking MAX
        db1.record_usage("app:Safari").unwrap();
        db1.record_usage("app:Safari").unwrap();
        db2.record_usage("app:Safari").unwrap();
        db1.record_query_affinity("sf", "app:Safari").unwrap();
        db2.record_query_affinity("sf", "app:Safari").unwrap();
        db1.set_pinned_alias("s", "app:Safari").unwrap();
        db1.remove_pinned_alias("s").unwrap();

        let more_ops1 = db1.pending_sync_ops(50).unwrap();
        db2.apply_remote_ops(&more_ops1).unwrap();
        assert_eq!(db2.load_all_frecency().unwrap().get("app:Safari").unwrap().count, 3);
        assert_eq!(
            db2.load_all_query_affinity()
                .unwrap()
                .get(&("sf".into(), "app:Safari".into()))
                .unwrap()
                .count,
            2
        );
        assert!(!db2.load_pinned_aliases().unwrap().contains_key("s"));

        // Snapshot export must include query_affinity + alias tombstones + real HLCs
        let snap = db2.export_snapshot_ops().unwrap();
        let db3 = StateDb::open(&b3.join("state.db"), BlobStore::new(b3.join("blobs")).unwrap(), "").unwrap();
        db3.apply_remote_ops(&snap).unwrap();
        assert_eq!(db3.load_all_frecency().unwrap().get("app:Safari").unwrap().count, 3);
        assert_eq!(
            db3.load_all_query_affinity()
                .unwrap()
                .get(&("sf".into(), "app:Safari".into()))
                .unwrap()
                .count,
            2
        );
        assert!(!db3.load_pinned_aliases().unwrap().contains_key("s"));
        assert_eq!(db3.list_clipboard("shared-secret", 10).unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(b1);
        let _ = std::fs::remove_dir_all(b2);
        let _ = std::fs::remove_dir_all(b3);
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

    #[test]
    fn clipboard_deduplicates_whitespace_and_touch_preserves_source() {
        let base = std::env::temp_dir().join(format!("beck-dedup-test-{}", uuid::Uuid::new_v4()));
        let blobs = BlobStore::new(base.join("blobs")).unwrap();
        let db = StateDb::open(&base.join("state.db"), blobs, "node-dedup").unwrap();

        let first = db
            .record_clipboard_text("hello world\r\n", None, Some("com.apple.Terminal"), Some("Terminal"))
            .unwrap();
        let second = db
            .record_clipboard_text("  hello world  ", None, Some("com.apple.Safari"), Some("Safari"))
            .unwrap();
        assert_eq!(first.id, second.id);
        assert_eq!(db.list_clipboard("", 10).unwrap().len(), 1);

        std::thread::sleep(std::time::Duration::from_millis(5));
        let other = db
            .record_clipboard_text("second entry", None, Some("com.apple.Notes"), Some("Notes"))
            .unwrap();
        assert_eq!(db.list_clipboard("", 10).unwrap().len(), 2);
        assert_eq!(db.list_clipboard("", 10).unwrap()[0].id, other.id);

        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(db.touch_clipboard_item(&first.id).unwrap());
        let list = db.list_clipboard("", 10).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, first.id);
        assert_eq!(list[0].source_app_name.as_deref(), Some("Safari"));

        // Simulate legacy DB with non-normalized duplicate rows and verify startup dedup merges them
        {
            let conn = db.conn.lock();
            conn.execute(
                "INSERT INTO clipboard_items(
                    id, kind, text_preview, inline_content, blob_hash, content_hash,
                    byte_size, source_app_name, pinned, created_ms, updated_ms, deleted, hlc
                ) VALUES ('legacy-dup', 'text', 'second entry', 'second entry\n', NULL, 'legacy-raw-hash',
                          13, 'Notes', 0, 1000, 1000, 0, '0000000000001-0000-old')",
                [],
            )
            .unwrap();
        }
        assert_eq!(db.list_clipboard("", 10).unwrap().len(), 3);
        let removed = db.deduplicate_clipboard_history().unwrap();
        assert_eq!(removed, 1);
        assert_eq!(db.list_clipboard("", 10).unwrap().len(), 2);

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn clipboard_filtered_search_matches_full_inline_multitoken_and_kind() {
        let base = std::env::temp_dir().join(format!("beck-filter-test-{}", uuid::Uuid::new_v4()));
        let blobs = BlobStore::new(base.join("blobs")).unwrap();
        let db = StateDb::open(&base.join("state.db"), blobs, "node-filter").unwrap();

        let long_prefix = "x".repeat(300);
        let body_match = format!("{long_prefix} secret_token_100%");
        let text_item = db
            .record_clipboard_text(&body_match, None, Some("com.apple.Terminal"), Some("Terminal"))
            .unwrap();
        let url_item = db
            .record_clipboard_text(
                "https://github.com/abcdlsj/beck",
                None,
                Some("com.google.Chrome"),
                Some("Chrome"),
            )
            .unwrap();
        let color_item = db
            .record_clipboard_text("#FA4A52", None, Some("com.figma.Desktop"), Some("Figma"))
            .unwrap();
        db.toggle_clipboard_pin(&color_item.id).unwrap();

        // Full inline_content past 240-char preview + literal '_' and '%' matching + multi-token with app name
        let hits = db
            .list_clipboard_filtered("terminal secret_token_100%", None, 20)
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, text_item.id);

        // Kind filters
        let urls = db.list_clipboard_filtered("", Some("url"), 20).unwrap();
        assert_eq!(urls.len(), 1);
        assert_eq!(urls[0].id, url_item.id);

        let pinned = db.list_clipboard_filtered("", Some("pinned"), 20).unwrap();
        assert_eq!(pinned.len(), 1);
        assert_eq!(pinned[0].id, color_item.id);

        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn history_maintenance_rotates_items_tombstones_blobs_and_oplog() {
        let base = std::env::temp_dir().join(format!("beck-maint-test-{}", uuid::Uuid::new_v4()));
        let blobs = BlobStore::new(base.join("blobs")).unwrap();
        let db = StateDb::open(&base.join("state.db"), blobs, "node-maint").unwrap();

        // Pinned old item must survive retention + max_items
        let pinned_img = db
            .record_clipboard_image(b"pinned-png-bytes", 10, 10, None, Some("Preview"))
            .unwrap();
        db.toggle_clipboard_pin(&pinned_img.id).unwrap();

        // Unpinned old item with blob (> 4 KiB)
        let old_big = "A".repeat(5000);
        let expired_item = db
            .record_clipboard_text(&old_big, None, None, Some("Notes"))
            .unwrap();
        let expired_blob = expired_item.blob_hash.clone().unwrap();
        assert!(db.blobs().exists(&expired_blob));

        // Fresh unpinned items to test max_items overflow
        let keep_one = db
            .record_clipboard_text("fresh one", None, None, Some("Notes"))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let keep_two = db
            .record_clipboard_text("fresh two", None, None, Some("Notes"))
            .unwrap();

        // Backdate pinned + expired_item by 45 days and backdate an old sync_oplog entry
        let old_ms = current_unix_ms().saturating_sub(45 * 24 * 60 * 60 * 1000) as i64;
        {
            let conn = db.conn.lock();
            conn.execute(
                "UPDATE clipboard_items SET updated_ms = ?1 WHERE id IN (?2, ?3)",
                params![old_ms, &pinned_img.id, &expired_item.id],
            )
            .unwrap();
            let old_hlc = format!("{:016x}-0000-node-maint", old_ms as u64);
            conn.execute(
                "INSERT INTO sync_oplog(hlc, op_type, entity_id, payload_json, synced)
                 VALUES (?1, 'clipboard_upsert', 'old', '{}', 0)",
                params![&old_hlc],
            )
            .unwrap();
        }

        // Run maintenance with sync_enabled = false, retention = 30d, max_items = 1
        let rep = db.run_history_maintenance(30, 1, false, 14).unwrap();
        assert_eq!(rep.expired_clipboard, 2); // expired_item (by age) + keep_one (by max_items=1)
        assert_eq!(rep.purged_tombstones, 1); // expired_item physically purged (>7d old)
        assert_eq!(rep.pruned_blobs, 1); // expired_blob deleted even without S3 sync
        assert!(rep.pruned_oplog >= 1); // old unsynced oplog pruned when sync is off

        assert!(!db.blobs().exists(&expired_blob));
        assert!(db.blobs().exists(pinned_img.blob_hash.as_deref().unwrap()));

        let remaining = db.list_clipboard("", 20).unwrap();
        assert_eq!(remaining.len(), 2); // pinned_img + keep_two
        assert_eq!(remaining[0].id, pinned_img.id);
        assert_eq!(remaining[1].id, keep_two.id);
        assert!(db.get_clipboard_item(&keep_one.id).unwrap().is_none());

        // Clear unpinned should remove keep_two and keep pinned_img intact
        let cleared = db.clear_unpinned_clipboard().unwrap();
        assert_eq!(cleared, 1);
        let after_clear = db.list_clipboard("", 20).unwrap();
        assert_eq!(after_clear.len(), 1);
        assert_eq!(after_clear[0].id, pinned_img.id);

        let _ = std::fs::remove_dir_all(base);
    }
}

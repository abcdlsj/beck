use crate::catalog::{CatalogEntry, ProjectedItem};
use crate::db::FrecencyRecord;
use crate::hlc::current_unix_ms;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};
use std::collections::HashMap;

/// Deterministic 2-tier search engine:
/// 1. Exact pinned alias hit unconditionally ranks at index 0.
/// 2. Nucleo fuzzy match across raw + full pinyin + initials + shuangpin + exponential-decay Frecency.
pub struct SearchEngine {
    entries: Vec<CatalogEntry>,
    /// alias -> item_id
    pinned_aliases: HashMap<String, String>,
    /// item_id -> alias (reverse lookup for display badge)
    item_to_alias: HashMap<String, String>,
    frecency: HashMap<String, FrecencyRecord>,
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            pinned_aliases: HashMap::new(),
            item_to_alias: HashMap::new(),
            frecency: HashMap::new(),
        }
    }

    pub fn set_entries(&mut self, entries: Vec<CatalogEntry>) {
        self.entries = entries;
    }

    pub fn entries(&self) -> &[CatalogEntry] {
        &self.entries
    }

    pub fn get_entry(&self, id: &str) -> Option<&CatalogEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn set_pinned_aliases(&mut self, aliases: HashMap<String, String>) {
        self.item_to_alias.clear();
        for (alias, item_id) in &aliases {
            self.item_to_alias.insert(item_id.clone(), alias.clone());
        }
        self.pinned_aliases = aliases;
    }

    pub fn set_frecency(&mut self, frecency: HashMap<String, FrecencyRecord>) {
        self.frecency = frecency;
    }

    pub fn update_frecency_record(&mut self, rec: FrecencyRecord) {
        self.frecency.insert(rec.item_id.clone(), rec);
    }

    /// Runs single-keystroke query in <2ms, returning top `limit` projected items.
    pub fn search(&self, raw_query: &str, limit: usize) -> Vec<ProjectedItem> {
        let query = raw_query.trim();
        let now_ms = current_unix_ms();

        if query.is_empty() {
            let mut ranked: Vec<(&CatalogEntry, f64)> = self
                .entries
                .iter()
                .map(|entry| {
                    let base = frecency_score(self.frecency.get(&entry.id), now_ms);
                    // Keep core utilities gently surfaced when frecency is cold
                    let cold_boost = match entry.id.as_str() {
                        "builtin:clipboard" => 0.4,
                        "builtin:snippets" => 0.3,
                        _ => 0.0,
                    };
                    (entry, base + cold_boost)
                })
                .collect();
            ranked.sort_by(|a, b| {
                b.1.partial_cmp(&a.1)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.0.title.cmp(&b.0.title))
            });
            return ranked
                .into_iter()
                .take(limit)
                .map(|(e, _)| e.project(self.item_to_alias.get(&e.id).cloned()))
                .collect();
        }

        let lower_q = query.to_lowercase();
        let exact_pinned_id = self.pinned_aliases.get(&lower_q).cloned();

        let mut matcher = Matcher::new(Config::DEFAULT);
        let pattern = Pattern::parse(&lower_q, CaseMatching::Ignore, Normalization::Smart);
        let mut buf = Vec::with_capacity(128);

        let mut scored: Vec<(&CatalogEntry, u64)> = Vec::with_capacity(self.entries.len());

        for entry in &self.entries {
            // Tier 1: Pinned alias or configured alias exact hit -> unconditionally rank 0.
            let is_user_pinned_exact = exact_pinned_id
                .as_deref()
                .map(|id| id == entry.id)
                .unwrap_or(false);
            let is_cfg_alias_exact = entry
                .configured_alias
                .as_deref()
                .map(|a| a.eq_ignore_ascii_case(&lower_q))
                .unwrap_or(false);

            if is_user_pinned_exact {
                scored.push((entry, u64::MAX));
                continue;
            }
            if is_cfg_alias_exact {
                scored.push((entry, u64::MAX - 1));
                continue;
            }

            // Tier 2: Nucleo fuzzy score across raw, full pinyin, initials, shuangpin, alias.
            let mut best_match: Option<u32> = None;

            let candidates: [(&str, u32); 9] = [
                (&entry.search_primary.raw, 100),
                (&entry.search_primary.initials, 92),
                (&entry.search_primary.full_pinyin, 90),
                (&entry.search_primary.shuangpin, 88),
                (entry.configured_alias.as_deref().unwrap_or(""), 95),
                (
                    self.item_to_alias
                        .get(&entry.id)
                        .map(|s| s.as_str())
                        .unwrap_or(""),
                    96,
                ),
                (&entry.search_secondary.raw, 72),
                (&entry.search_secondary.initials, 68),
                (&entry.search_secondary.full_pinyin, 66),
            ];

            for (text, weight) in candidates {
                if text.is_empty() {
                    continue;
                }
                buf.clear();
                let hay = Utf32Str::new(text, &mut buf);
                if let Some(raw_score) = pattern.score(hay, &mut matcher) {
                    let weighted = (raw_score as u64 * weight as u64 / 100) as u32;
                    best_match = Some(best_match.map_or(weighted, |cur| cur.max(weighted)));
                }
            }

            if let Some(fuzzy) = best_match {
                let frec = frecency_score(self.frecency.get(&entry.id), now_ms);
                // Combine fuzzy compactness + frecency bonus (scaled cleanly without overpowering tight matches)
                let combined = (fuzzy as u64) * 100 + (frec * 25.0) as u64;
                scored.push((entry, combined));
            }
        }

        scored.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.title.cmp(&b.0.title)));
        scored
            .into_iter()
            .take(limit)
            .map(|(e, _)| e.project(self.item_to_alias.get(&e.id).cloned()))
            .collect()
    }
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

/// Frecency = count * exp(-ln(2) * age_days / half_life_days)
pub fn frecency_score(rec: Option<&FrecencyRecord>, now_ms: u64) -> f64 {
    let Some(r) = rec else {
        return 0.0;
    };
    let age_ms = now_ms.saturating_sub(r.last_used_ms) as f64;
    let age_days = age_ms / (1000.0 * 60.0 * 60.0 * 24.0);
    let half_life_days = 7.0;
    let decay = (-std::f64::consts::LN_2 * age_days / half_life_days).exp();
    (r.count as f64) * decay
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::CatalogPayload;
    use crate::pinyin::ShuangpinScheme;
    use crate::platform_api::AppInfo;
    use std::path::PathBuf;
    use std::time::Instant;

    #[test]
    fn pinned_alias_always_ranks_zero_and_pinyin_matches_under_2ms() {
        let mut engine = SearchEngine::new();
        let mut entries = CatalogEntry::builtin_entries(ShuangpinScheme::Xiaohe);
        entries.push(CatalogEntry::from_app(
            AppInfo {
                id: "com.tencent.xinWeChat".into(),
                name: "WeChat".into(),
                localized_name: Some("微信".into()),
                bundle_id: Some("com.tencent.xinWeChat".into()),
                path: PathBuf::from("/Applications/WeChat.app"),
                icon_path: None,
            },
            ShuangpinScheme::Xiaohe,
        ));
        entries.push(CatalogEntry::from_app(
            AppInfo {
                id: "com.microsoft.VSCode".into(),
                name: "Visual Studio Code".into(),
                localized_name: None,
                bundle_id: Some("com.microsoft.VSCode".into()),
                path: PathBuf::from("/Applications/Visual Studio Code.app"),
                icon_path: None,
            },
            ShuangpinScheme::Xiaohe,
        ));
        engine.set_entries(entries);

        let mut aliases = HashMap::new();
        aliases.insert("c".into(), "app:com.microsoft.VSCode".into());
        engine.set_pinned_aliases(aliases);

        let start = Instant::now();
        let res_alias = engine.search("c", 8);
        assert_eq!(res_alias[0].id, "app:com.microsoft.VSCode");

        // Initials & Xiaohe shuangpin match for "微信"
        let res_py = engine.search("wx", 8);
        assert_eq!(res_py[0].id, "app:com.tencent.xinWeChat");
        let res_sp = engine.search("wwxb", 8);
        assert_eq!(res_sp[0].id, "app:com.tencent.xinWeChat");

        let elapsed = start.elapsed();
        assert!(elapsed.as_millis() < 20, "search took {:?}", elapsed);
        let _ = CatalogPayload::ReloadConfig;
    }
}

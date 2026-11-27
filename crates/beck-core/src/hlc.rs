use anyhow::{Result, anyhow};
use chrono::Utc;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::fmt;

/// Hybrid Logical Clock timestamp with lexicographically sortable canonical form:
/// `{physical_ms:016x}-{logical:04x}-{node_id}`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HlcTimestamp {
    pub physical_ms: u64,
    pub logical: u16,
    pub node_id: String,
}

impl HlcTimestamp {
    pub fn encode(&self) -> String {
        format!(
            "{:016x}-{:04x}-{}",
            self.physical_ms, self.logical, self.node_id
        )
    }

    pub fn parse(s: &str) -> Result<Self> {
        let mut parts = s.splitn(3, '-');
        let phys_hex = parts
            .next()
            .ok_or_else(|| anyhow!("invalid HLC: missing physical_ms"))?;
        let log_hex = parts
            .next()
            .ok_or_else(|| anyhow!("invalid HLC: missing logical"))?;
        let node_id = parts
            .next()
            .ok_or_else(|| anyhow!("invalid HLC: missing node_id"))?;
        let physical_ms = u64::from_str_radix(phys_hex, 16)?;
        let logical = u16::from_str_radix(log_hex, 16)?;
        Ok(Self {
            physical_ms,
            logical,
            node_id: node_id.to_string(),
        })
    }
}

impl Ord for HlcTimestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.physical_ms
            .cmp(&other.physical_ms)
            .then_with(|| self.logical.cmp(&other.logical))
            .then_with(|| self.node_id.cmp(&other.node_id))
    }
}

impl PartialOrd for HlcTimestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for HlcTimestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.encode())
    }
}

/// Thread-safe monotonic HLC generator for lock-free eventual consistency.
#[derive(Debug)]
pub struct HlcClock {
    node_id: String,
    state: Mutex<(u64, u16)>,
}

impl HlcClock {
    pub fn new(node_id: impl Into<String>) -> Self {
        Self {
            node_id: node_id.into(),
            state: Mutex::new((0, 0)),
        }
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn tick(&self) -> HlcTimestamp {
        let now_ms = current_unix_ms();
        self.tick_at(now_ms)
    }

    pub fn tick_at(&self, now_ms: u64) -> HlcTimestamp {
        let mut guard = self.state.lock();
        let (last_phys, last_log) = *guard;
        let (phys, log) = if now_ms > last_phys {
            (now_ms, 0)
        } else {
            (last_phys, last_log.saturating_add(1))
        };
        *guard = (phys, log);
        HlcTimestamp {
            physical_ms: phys,
            logical: log,
            node_id: self.node_id.clone(),
        }
    }

    pub fn receive(&self, remote: &HlcTimestamp) -> HlcTimestamp {
        let now_ms = current_unix_ms();
        let mut guard = self.state.lock();
        let (last_phys, last_log) = *guard;
        let max_phys = now_ms.max(last_phys).max(remote.physical_ms);
        let log = if max_phys == last_phys && max_phys == remote.physical_ms {
            last_log.max(remote.logical).saturating_add(1)
        } else if max_phys == last_phys {
            last_log.saturating_add(1)
        } else if max_phys == remote.physical_ms {
            remote.logical.saturating_add(1)
        } else {
            0
        };
        *guard = (max_phys, log);
        HlcTimestamp {
            physical_ms: max_phys,
            logical: log,
            node_id: self.node_id.clone(),
        }
    }
}

pub fn current_unix_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hlc_monotonic_and_sortable() {
        let clock = HlcClock::new("mac-a");
        let t1 = clock.tick_at(1000);
        let t2 = clock.tick_at(1000);
        let t3 = clock.tick_at(999);
        let t4 = clock.tick_at(1005);
        assert!(t1 < t2);
        assert!(t2 < t3);
        assert!(t3 < t4);
        assert!(t1.encode() < t2.encode());
        assert!(t2.encode() < t4.encode());
        assert_eq!(HlcTimestamp::parse(&t4.encode()).unwrap(), t4);
    }

    #[test]
    fn hlc_receive_advances_past_remote() {
        let clock = HlcClock::new("mac-b");
        let remote = HlcTimestamp {
            physical_ms: 9_999_999_999_999,
            logical: 7,
            node_id: "mac-a".to_string(),
        };
        let local = clock.receive(&remote);
        assert!(local > remote);
    }
}

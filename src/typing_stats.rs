use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STATS_SCHEMA_VERSION: u32 = 1;
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);
const FLUSH_COMMIT_THRESHOLD: u64 = 10;

/// Per-device cumulative typing statistics stored in `data/typing_stats.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceTypingStats {
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub platform: String,
    #[serde(default)]
    pub total_chars: u64,
    #[serde(default)]
    pub total_commits: u64,
    #[serde(default)]
    pub first_seen_ts: u64,
    #[serde(default)]
    pub updated_ts: u64,
}

/// On-disk multi-device typing statistics JSON document (`data/typing_stats.json`).
///
/// Each device owns an immutable, globally unique `device_id` entry under `devices`,
/// enabling future lossless cross-device merging (`max` per device) and global sum display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingStatsFile {
    #[serde(default = "default_schema_version")]
    pub version: u32,
    #[serde(default)]
    pub current_device_id: String,
    #[serde(default)]
    pub devices: BTreeMap<String, DeviceTypingStats>,
}

fn default_schema_version() -> u32 {
    STATS_SCHEMA_VERSION
}

/// Read-only snapshot exposed to Settings UI (`/api/typing_stats`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TypingStatsSnapshot {
    pub total_chars_all_devices: u64,
    pub total_commits_all_devices: u64,
    pub device_count: usize,
    pub current_device_id: String,
    pub current_device_name: String,
    pub current_device_chars: u64,
    pub current_device_commits: u64,
    pub devices: BTreeMap<String, DeviceTypingStats>,
}

pub struct TypingStatsStore {
    path: PathBuf,
    data: TypingStatsFile,
    dirty_commits: u64,
    last_flush: Instant,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn detect_platform() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "android") {
        "android"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "ios") {
        "ios"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "unknown"
    }
}

fn detect_device_name() -> String {
    for var in ["COMPUTERNAME", "HOSTNAME", "HOST"] {
        if let Ok(v) = std::env::var(var) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    format!("{}-device", detect_platform())
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fnv1a_64(bytes: &[u8], mut hash: u64) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Generate a globally unique, zero-dependency device ID (`<platform>-<uuid_v4_hex>`).
fn generate_unique_device_id(path: &Path) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let stack_addr = (&nanos as *const u128) as usize as u64;
    let heap_probe = Box::new(0u64);
    let heap_addr = (&*heap_probe as *const u64) as usize as u64;

    let mut seed1 = 0xCBF2_9CE4_8422_2325u64;
    seed1 = fnv1a_64(&nanos.to_le_bytes(), seed1);
    seed1 = fnv1a_64(&pid.to_le_bytes(), seed1);
    seed1 = fnv1a_64(&stack_addr.to_le_bytes(), seed1);
    seed1 = fnv1a_64(&heap_addr.to_le_bytes(), seed1);
    seed1 = fnv1a_64(path.to_string_lossy().as_bytes(), seed1);
    for var in ["COMPUTERNAME", "HOSTNAME", "USERNAME", "USER", "USERDOMAIN"] {
        if let Ok(v) = std::env::var(var) {
            seed1 = fnv1a_64(v.as_bytes(), seed1);
        }
    }

    let hi = splitmix64(seed1 ^ (nanos as u64));
    let lo = splitmix64(hi ^ ((nanos >> 64) as u64) ^ heap_addr.rotate_left(17));

    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    // Set UUID v4 version & RFC 4122 variant bits
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;

    let prefix = match detect_platform() {
        "windows" => "win",
        "android" => "and",
        "macos" => "mac",
        "ios" => "ios",
        "linux" => "lin",
        _ => "dev",
    };
    format!(
        "{}-{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        prefix,
        b[0], b[1], b[2], b[3],
        b[4], b[5],
        b[6], b[7],
        b[8], b[9],
        b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

impl TypingStatsStore {
    /// Load or initialize `{app_root}/data/typing_stats.json`.
    pub fn load_or_create(app_root: &Path) -> Self {
        let path = app_root.join("data").join("typing_stats.json");
        let now = now_unix_secs();
        let device_name = detect_device_name();
        let platform = detect_platform().to_string();

        let mut loaded: TypingStatsFile = fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<TypingStatsFile>(&s).ok())
            .unwrap_or_else(|| TypingStatsFile {
                version: STATS_SCHEMA_VERSION,
                current_device_id: String::new(),
                devices: BTreeMap::new(),
            });

        let mut need_initial_save = !path.is_file();
        if loaded.version == 0 {
            loaded.version = STATS_SCHEMA_VERSION;
            need_initial_save = true;
        }
        if loaded.current_device_id.trim().is_empty() {
            loaded.current_device_id = generate_unique_device_id(&path);
            need_initial_save = true;
        }

        let cur_id = loaded.current_device_id.clone();
        let entry = loaded.devices.entry(cur_id).or_insert_with(|| {
            need_initial_save = true;
            DeviceTypingStats {
                device_name: device_name.clone(),
                platform: platform.clone(),
                total_chars: 0,
                total_commits: 0,
                first_seen_ts: now,
                updated_ts: now,
            }
        });
        if entry.device_name.is_empty() {
            entry.device_name = device_name;
            need_initial_save = true;
        }
        if entry.platform.is_empty() {
            entry.platform = platform;
            need_initial_save = true;
        }

        let mut store = Self {
            path,
            data: loaded,
            dirty_commits: 0,
            last_flush: Instant::now(),
        };
        if need_initial_save {
            let _ = store.flush();
        }
        store
    }

    /// Record committed text into the current device's counter (throttled atomic save).
    pub fn record_commit(&mut self, text: &str) {
        let chars = text.chars().filter(|c| !c.is_control()).count() as u64;
        if chars == 0 {
            return;
        }
        let now = now_unix_secs();
        let cur_id = self.data.current_device_id.clone();
        let entry = self
            .data
            .devices
            .entry(cur_id)
            .or_insert_with(|| DeviceTypingStats {
                device_name: detect_device_name(),
                platform: detect_platform().to_string(),
                total_chars: 0,
                total_commits: 0,
                first_seen_ts: now,
                updated_ts: now,
            });
        entry.total_chars = entry.total_chars.saturating_add(chars);
        entry.total_commits = entry.total_commits.saturating_add(1);
        if entry.first_seen_ts == 0 {
            entry.first_seen_ts = now;
        }
        entry.updated_ts = now;

        self.dirty_commits += 1;
        if self.dirty_commits >= FLUSH_COMMIT_THRESHOLD
            || self.last_flush.elapsed() >= FLUSH_INTERVAL
        {
            let _ = self.flush();
        }
        crate::events::publish(crate::events::BusEvent::LiveStatsUpdated);
    }

    /// Merge another device's `TypingStatsFile` (CRDT max-merge per device ID).
    pub fn merge_remote(&mut self, other: &TypingStatsFile) {
        let mut changed = false;
        for (dev_id, remote) in &other.devices {
            match self.data.devices.get_mut(dev_id) {
                Some(local) => {
                    if remote.total_chars > local.total_chars {
                        local.total_chars = remote.total_chars;
                        changed = true;
                    }
                    if remote.total_commits > local.total_commits {
                        local.total_commits = remote.total_commits;
                        changed = true;
                    }
                    if remote.first_seen_ts > 0
                        && (local.first_seen_ts == 0 || remote.first_seen_ts < local.first_seen_ts)
                    {
                        local.first_seen_ts = remote.first_seen_ts;
                        changed = true;
                    }
                    if remote.updated_ts > local.updated_ts {
                        local.updated_ts = remote.updated_ts;
                        if !remote.device_name.is_empty() {
                            local.device_name = remote.device_name.clone();
                        }
                        changed = true;
                    }
                }
                None => {
                    self.data.devices.insert(dev_id.clone(), remote.clone());
                    changed = true;
                }
            }
        }
        if changed {
            let _ = self.flush();
        }
    }

    /// Return aggregated multi-device statistics snapshot for Settings UI.
    pub fn snapshot(&self) -> TypingStatsSnapshot {
        let mut total_chars = 0u64;
        let mut total_commits = 0u64;
        for d in self.data.devices.values() {
            total_chars = total_chars.saturating_add(d.total_chars);
            total_commits = total_commits.saturating_add(d.total_commits);
        }
        let cur = self.data.devices.get(&self.data.current_device_id);
        TypingStatsSnapshot {
            total_chars_all_devices: total_chars,
            total_commits_all_devices: total_commits,
            device_count: self.data.devices.len(),
            current_device_id: self.data.current_device_id.clone(),
            current_device_name: cur
                .map(|d| d.device_name.clone())
                .unwrap_or_else(detect_device_name),
            current_device_chars: cur.map(|d| d.total_chars).unwrap_or(0),
            current_device_commits: cur.map(|d| d.total_commits).unwrap_or(0),
            devices: self.data.devices.clone(),
        }
    }

    /// Atomically persist `typing_stats.json` to disk.
    pub fn flush(&mut self) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create typing_stats dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(&self.data)
            .map_err(|e| format!("serialize typing_stats: {e}"))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json.as_bytes()).map_err(|e| format!("write typing_stats tmp: {e}"))?;
        if fs::rename(&tmp, &self.path).is_err() {
            let _ = fs::copy(&tmp, &self.path);
            let _ = fs::remove_file(&tmp);
        }
        self.dirty_commits = 0;
        self.last_flush = Instant::now();
        Ok(())
    }
}

impl Drop for TypingStatsStore {
    fn drop(&mut self) {
        if self.dirty_commits > 0 {
            let _ = self.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_typing_stats_persistence_and_multi_device_sum() {
        let dir = std::env::temp_dir().join(format!(
            "zime_typing_stats_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);

        let dev_id = {
            let mut store = TypingStatsStore::load_or_create(&dir);
            assert!(!store.snapshot().current_device_id.is_empty());
            store.record_commit("你好世界");
            store.record_commit("ZIME!");
            store.flush().unwrap();
            let snap = store.snapshot();
            assert_eq!(snap.total_chars_all_devices, 9);
            assert_eq!(snap.total_commits_all_devices, 2);
            assert_eq!(snap.device_count, 1);
            snap.current_device_id
        };

        // Reload must reuse the exact same unique device_id and preserve counts
        let mut store2 = TypingStatsStore::load_or_create(&dir);
        assert_eq!(store2.snapshot().current_device_id, dev_id);
        assert_eq!(store2.snapshot().total_chars_all_devices, 9);

        // Merge a simulated second device (e.g. Android) and verify global sum
        let mut remote_devices = BTreeMap::new();
        remote_devices.insert(
            "and-11111111-2222-4333-8444-555555555555".to_string(),
            DeviceTypingStats {
                device_name: "Pixel".to_string(),
                platform: "android".to_string(),
                total_chars: 100,
                total_commits: 40,
                first_seen_ts: 1000,
                updated_ts: 2000,
            },
        );
        store2.merge_remote(&TypingStatsFile {
            version: 1,
            current_device_id: "and-11111111-2222-4333-8444-555555555555".to_string(),
            devices: remote_devices,
        });
        let snap2 = store2.snapshot();
        assert_eq!(snap2.device_count, 2);
        assert_eq!(snap2.total_chars_all_devices, 109);
        assert_eq!(snap2.current_device_chars, 9);

        let _ = fs::remove_dir_all(&dir);
    }
}

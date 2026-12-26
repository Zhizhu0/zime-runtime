use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STATS_SCHEMA_VERSION: u32 = 1;
const FLUSH_INTERVAL: Duration = Duration::from_secs(5);
const FLUSH_COMMIT_THRESHOLD: u64 = 10;
/// Maximum days of per-day history persisted per device in `typing_stats.json` (keeps file tiny forever).
const MAX_DAILY_RETENTION_DAYS: usize = 30;
/// Number of consecutive calendar days returned to the Settings UI trend chart.
const TREND_WINDOW_DAYS: i64 = 14;
/// Sliding window for live CPM (characters per minute).
const LIVE_SPEED_WINDOW: Duration = Duration::from_secs(60);
/// Idle gap beyond which live typing speed drops to 0 and active duration stops accumulating.
const ACTIVE_GAP_MAX_SECS: u64 = 15;
/// Minimum denominator for live speed calculation to prevent single-commit spikes.
const MIN_LIVE_SPEED_SECS: f64 = 3.0;
/// Minimum span and chars required before updating the daily peak CPM.
const MIN_PEAK_SPAN_SECS: f64 = 5.0;
const MIN_PEAK_CHARS: u64 = 6;

/// Aggregated typing metrics for a single local calendar day (`YYYY-MM-DD`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyTypingBucket {
    #[serde(default)]
    pub chars: u64,
    #[serde(default)]
    pub commits: u64,
    #[serde(default)]
    pub active_secs: u64,
    #[serde(default)]
    pub peak_cpm: u32,
}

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
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub daily: BTreeMap<String, DailyTypingBucket>,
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

/// One calendar day row aggregated across all devices for the Settings UI trend chart.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailyStatsPoint {
    pub date: String,
    pub chars: u64,
    pub commits: u64,
    pub active_secs: u64,
    pub avg_cpm: u32,
    pub peak_cpm: u32,
}

/// Read-only snapshot exposed to Settings UI (`/api/typing_stats`) and skin widgets.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TypingStatsSnapshot {
    pub total_chars_all_devices: u64,
    pub total_commits_all_devices: u64,
    pub device_count: usize,
    pub current_device_id: String,
    pub current_device_name: String,
    pub current_device_chars: u64,
    pub current_device_commits: u64,
    pub today_date: String,
    pub today_chars_all_devices: u64,
    pub today_commits_all_devices: u64,
    pub current_device_today_chars: u64,
    pub current_device_today_commits: u64,
    pub today_active_secs: u64,
    pub live_cpm: u32,
    pub today_avg_cpm: u32,
    pub today_peak_cpm: u32,
    pub recent_days: Vec<DailyStatsPoint>,
    pub devices: BTreeMap<String, DeviceTypingStats>,
}

pub struct TypingStatsStore {
    path: PathBuf,
    data: TypingStatsFile,
    dirty_commits: u64,
    last_flush: Instant,
    /// In-memory rolling commit window for live CPM computation (never persisted).
    recent_commits: VecDeque<(Instant, u64)>,
    last_active_ts: Option<u64>,
    last_active_day: Option<i64>,
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Convert Gregorian `(year, month, day)` to days since Unix epoch (`1970-01-01`).
/// Howard Hinnant's civil-to-days algorithm (zero dependencies, exact across leap years).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let m = m as i64;
    let d = d as i64;
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = m + if m > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Convert days since Unix epoch (`1970-01-01`) to `(year, month, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn format_date_from_days(days: i64) -> String {
    let (y, m, d) = civil_from_days(days);
    format!("{:04}-{:02}-{:02}", y, m, d)
}

/// Return current local calendar day as days since `1970-01-01`.
/// Uses Win32 `GetLocalTime` on Windows (respects system timezone with zero extra crates).
fn current_local_days() -> i64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        struct SystemTimeWin {
            w_year: u16,
            w_month: u16,
            w_day_of_week: u16,
            w_day: u16,
            w_hour: u16,
            w_minute: u16,
            w_second: u16,
            w_milliseconds: u16,
        }
        extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            w_year: 0,
            w_month: 0,
            w_day_of_week: 0,
            w_day: 0,
            w_hour: 0,
            w_minute: 0,
            w_second: 0,
            w_milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        if st.w_year >= 1970 && (1..=12).contains(&st.w_month) && (1..=31).contains(&st.w_day) {
            return days_from_civil(st.w_year as i64, st.w_month as u32, st.w_day as u32);
        }
    }
    ((now_unix_secs() as i64) + 8 * 3600).div_euclid(86_400)
}

fn prune_daily_map(daily: &mut BTreeMap<String, DailyTypingBucket>) {
    while daily.len() > MAX_DAILY_RETENTION_DAYS {
        if let Some(oldest_key) = daily.keys().next().cloned() {
            daily.remove(&oldest_key);
        } else {
            break;
        }
    }
}

fn calc_avg_cpm(chars: u64, active_secs: u64) -> u32 {
    if chars == 0 || active_secs < 3 {
        return 0;
    }
    ((chars as f64 * 60.0) / active_secs as f64)
        .round()
        .clamp(0.0, 9999.0) as u32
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
                daily: BTreeMap::new(),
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
            recent_commits: VecDeque::new(),
            last_active_ts: None,
            last_active_day: None,
        };
        if need_initial_save {
            let _ = store.flush();
        }
        store
    }

    fn compute_live_speed(&self, now: Instant) -> (u32, u64, f64) {
        let Some(&(newest_at, _)) = self.recent_commits.back() else {
            return (0, 0, 0.0);
        };
        if now.duration_since(newest_at).as_secs() > ACTIVE_GAP_MAX_SECS {
            return (0, 0, 0.0);
        }
        let cutoff = now.checked_sub(LIVE_SPEED_WINDOW);
        let mut oldest_at = newest_at;
        let mut total_chars = 0u64;
        for &(ts, ch) in &self.recent_commits {
            if let Some(c) = cutoff {
                if ts < c {
                    continue;
                }
            }
            if ts < oldest_at {
                oldest_at = ts;
            }
            total_chars = total_chars.saturating_add(ch);
        }
        if total_chars == 0 {
            return (0, 0, 0.0);
        }
        let raw_span = newest_at.saturating_duration_since(oldest_at).as_secs_f64();
        let eff_span = raw_span.max(MIN_LIVE_SPEED_SECS).min(LIVE_SPEED_WINDOW.as_secs_f64());
        let cpm = ((total_chars as f64 * 60.0) / eff_span)
            .round()
            .clamp(0.0, 9999.0) as u32;
        (cpm, total_chars, raw_span)
    }

    /// Record committed text into the current device's counter (throttled atomic save).
    pub fn record_commit(&mut self, text: &str) {
        self.record_commit_at(text, Instant::now(), now_unix_secs(), current_local_days());
    }

    fn record_commit_at(&mut self, text: &str, now_inst: Instant, now_ts: u64, today_days: i64) {
        let chars = text.chars().filter(|c| !c.is_control()).count() as u64;
        if chars == 0 {
            return;
        }
        let today_key = format_date_from_days(today_days);

        // Trim expired entries from the sliding live-speed window.
        if let Some(cutoff) = now_inst.checked_sub(LIVE_SPEED_WINDOW) {
            while let Some(&(ts, _)) = self.recent_commits.front() {
                if ts < cutoff {
                    self.recent_commits.pop_front();
                } else {
                    break;
                }
            }
        }
        if let Some(&(prev_at, _)) = self.recent_commits.back() {
            if now_inst.saturating_duration_since(prev_at).as_secs() > ACTIVE_GAP_MAX_SECS {
                self.recent_commits.clear();
            }
        }
        self.recent_commits.push_back((now_inst, chars));
        let (live_cpm, win_chars, raw_span) = self.compute_live_speed(now_inst);

        // Accumulate active typing duration when consecutive commits fall within the active gap.
        let added_active_secs = match (self.last_active_ts, self.last_active_day) {
            (Some(prev_ts), Some(prev_day)) if prev_day == today_days && now_ts >= prev_ts => {
                let delta = now_ts - prev_ts;
                if delta <= ACTIVE_GAP_MAX_SECS {
                    delta
                } else {
                    1
                }
            }
            _ => 1,
        };
        self.last_active_ts = Some(now_ts);
        self.last_active_day = Some(today_days);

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
                first_seen_ts: now_ts,
                updated_ts: now_ts,
                daily: BTreeMap::new(),
            });
        entry.total_chars = entry.total_chars.saturating_add(chars);
        entry.total_commits = entry.total_commits.saturating_add(1);
        if entry.first_seen_ts == 0 {
            entry.first_seen_ts = now_ts;
        }
        entry.updated_ts = now_ts;

        let bucket = entry.daily.entry(today_key).or_default();
        bucket.chars = bucket.chars.saturating_add(chars);
        bucket.commits = bucket.commits.saturating_add(1);
        bucket.active_secs = bucket.active_secs.saturating_add(added_active_secs);
        if raw_span >= MIN_PEAK_SPAN_SECS && win_chars >= MIN_PEAK_CHARS && live_cpm > bucket.peak_cpm {
            bucket.peak_cpm = live_cpm;
        }
        prune_daily_map(&mut entry.daily);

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
                    for (date, rb) in &remote.daily {
                        let lb = local.daily.entry(date.clone()).or_insert_with(|| {
                            changed = true;
                            rb.clone()
                        });
                        if rb.chars > lb.chars {
                            lb.chars = rb.chars;
                            changed = true;
                        }
                        if rb.commits > lb.commits {
                            lb.commits = rb.commits;
                            changed = true;
                        }
                        if rb.active_secs > lb.active_secs {
                            lb.active_secs = rb.active_secs;
                            changed = true;
                        }
                        if rb.peak_cpm > lb.peak_cpm {
                            lb.peak_cpm = rb.peak_cpm;
                            changed = true;
                        }
                    }
                    prune_daily_map(&mut local.daily);
                }
                None => {
                    let mut cloned = remote.clone();
                    prune_daily_map(&mut cloned.daily);
                    self.data.devices.insert(dev_id.clone(), cloned);
                    changed = true;
                }
            }
        }
        if changed {
            let _ = self.flush();
        }
    }

    /// Return aggregated multi-device statistics snapshot for Settings UI & skin widgets.
    pub fn snapshot(&self) -> TypingStatsSnapshot {
        self.snapshot_at(Instant::now(), current_local_days())
    }

    fn snapshot_at(&self, now_inst: Instant, today_days: i64) -> TypingStatsSnapshot {
        let today_date = format_date_from_days(today_days);
        let mut total_chars = 0u64;
        let mut total_commits = 0u64;
        let mut today_chars_all = 0u64;
        let mut today_commits_all = 0u64;
        let mut today_active_secs = 0u64;
        let mut today_peak_cpm = 0u32;

        for d in self.data.devices.values() {
            total_chars = total_chars.saturating_add(d.total_chars);
            total_commits = total_commits.saturating_add(d.total_commits);
            if let Some(tb) = d.daily.get(&today_date) {
                today_chars_all = today_chars_all.saturating_add(tb.chars);
                today_commits_all = today_commits_all.saturating_add(tb.commits);
                today_active_secs = today_active_secs.saturating_add(tb.active_secs);
                if tb.peak_cpm > today_peak_cpm {
                    today_peak_cpm = tb.peak_cpm;
                }
            }
        }

        let mut recent_days = Vec::with_capacity(TREND_WINDOW_DAYS as usize);
        for offset in (0..TREND_WINDOW_DAYS).rev() {
            let date = format_date_from_days(today_days - offset);
            let mut chars = 0u64;
            let mut commits = 0u64;
            let mut active_secs = 0u64;
            let mut peak_cpm = 0u32;
            for d in self.data.devices.values() {
                if let Some(b) = d.daily.get(&date) {
                    chars = chars.saturating_add(b.chars);
                    commits = commits.saturating_add(b.commits);
                    active_secs = active_secs.saturating_add(b.active_secs);
                    if b.peak_cpm > peak_cpm {
                        peak_cpm = b.peak_cpm;
                    }
                }
            }
            recent_days.push(DailyStatsPoint {
                date,
                chars,
                commits,
                active_secs,
                avg_cpm: calc_avg_cpm(chars, active_secs),
                peak_cpm,
            });
        }

        let cur = self.data.devices.get(&self.data.current_device_id);
        let cur_today = cur.and_then(|d| d.daily.get(&today_date));
        let (live_cpm, _, _) = self.compute_live_speed(now_inst);
        let today_avg_cpm = calc_avg_cpm(today_chars_all, today_active_secs);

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
            today_date,
            today_chars_all_devices: today_chars_all,
            today_commits_all_devices: today_commits_all,
            current_device_today_chars: cur_today.map(|b| b.chars).unwrap_or(0),
            current_device_today_commits: cur_today.map(|b| b.commits).unwrap_or(0),
            today_active_secs,
            live_cpm,
            today_avg_cpm,
            today_peak_cpm,
            recent_days,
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
                daily: BTreeMap::new(),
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

    #[test]
    fn test_daily_buckets_speed_idle_and_retention() {
        let dir = std::env::temp_dir().join(format!(
            "zime_typing_daily_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let mut store = TypingStatsStore::load_or_create(&dir);
        let t0 = Instant::now();
        let d0 = days_from_civil(2026, 12, 26);
        let base_ts = 1_798_250_000u64;

        // Yesterday commits
        store.record_commit_at("昨天输入测试", t0, base_ts, d0 - 1);
        // Today burst: 27 chars over 10 seconds -> live speed ~162 CPM
        store.record_commit_at("今天第一句打字内容", t0 + Duration::from_secs(20), base_ts + 20, d0);
        store.record_commit_at("今天第二句继续输入", t0 + Duration::from_secs(25), base_ts + 25, d0);
        store.record_commit_at("今天第三句快速打完", t0 + Duration::from_secs(30), base_ts + 30, d0);

        let snap = store.snapshot_at(t0 + Duration::from_secs(31), d0);
        assert_eq!(snap.today_date, "2026-12-26");
        assert_eq!(snap.today_chars_all_devices, 27);
        assert_eq!(snap.today_commits_all_devices, 3);
        assert_eq!(snap.total_chars_all_devices, 33);
        assert_eq!(snap.recent_days.len(), 14);
        assert_eq!(snap.recent_days[12].chars, 6);
        assert_eq!(snap.recent_days[13].chars, 27);
        assert!(snap.live_cpm >= 150 && snap.live_cpm <= 170, "live_cpm={}", snap.live_cpm);
        assert!(snap.today_peak_cpm >= 150, "peak_cpm={}", snap.today_peak_cpm);
        assert!(snap.today_avg_cpm > 0, "today_avg_cpm={}", snap.today_avg_cpm);

        // After idle gap, live CPM returns to 0 while today's stats remain intact.
        let idle_snap = store.snapshot_at(t0 + Duration::from_secs(60), d0);
        assert_eq!(idle_snap.live_cpm, 0);
        assert_eq!(idle_snap.today_chars_all_devices, 27);
        assert!(idle_snap.today_peak_cpm >= 150);

        // Daily retention cap keeps only the most recent 30 days.
        for i in 0..40 {
            store.record_commit_at(
                "测",
                t0 + Duration::from_secs(100 + i),
                base_ts + 100 + i,
                d0 + 1 + i as i64,
            );
        }
        let dev = store.data.devices.get(&store.data.current_device_id).unwrap();
        assert_eq!(dev.daily.len(), MAX_DAILY_RETENTION_DAYS);

        let _ = fs::remove_dir_all(&dir);
    }
}

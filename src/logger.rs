use crate::events::{self, BusEvent};
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_MEM_LOGS: usize = 200;

struct LoggerState {
    path: PathBuf,
    file: Option<File>,
    recent: VecDeque<String>,
}

static LOGGER: OnceLock<Mutex<LoggerState>> = OnceLock::new();

pub fn init_logger(root_dir: &std::path::Path) -> PathBuf {
    let log_dir = root_dir.join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("zime.log");

    // Truncate if > 2 MB on startup to keep log tidy
    if let Ok(meta) = fs::metadata(&log_path) {
        if meta.len() > 2 * 1024 * 1024 {
            let _ = fs::write(&log_path, "");
        }
    }

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();

    let _ = LOGGER.set(Mutex::new(LoggerState {
        path: log_path.clone(),
        file,
        recent: VecDeque::with_capacity(MAX_MEM_LOGS),
    }));
    log_line("INIT", &format!("ZIME runtime started, log file: {}", log_path.display()));
    log_path
}

/// Rebind the active logger file to `<root_dir>/logs/zime.log` when the user changes `DataDir`
/// at runtime so subsequent log output never lingers in the previous directory.
pub fn rebind_logger(root_dir: &std::path::Path) -> PathBuf {
    let Some(m) = LOGGER.get() else {
        return init_logger(root_dir);
    };
    let log_dir = root_dir.join("logs");
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("zime.log");
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .ok();
    if let Ok(mut st) = m.lock() {
        st.path = log_path.clone();
        st.file = file;
    }
    log_line("INIT", &format!("ZIME log file switched to: {}", log_path.display()));
    log_path
}

pub fn log_path_string() -> String {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|s| s.path.to_string_lossy().to_string())
        .unwrap_or_default()
}

pub fn log_line(tag: &str, msg: &str) {
    let ts = format_local_hms();
    let entry = format!("[{}][{}] {}", ts, tag, msg);
    if let Some(m) = LOGGER.get() {
        if let Ok(mut st) = m.lock() {
            if st.recent.len() >= MAX_MEM_LOGS {
                st.recent.pop_front();
            }
            st.recent.push_back(entry.clone());
            if st.file.is_none() {
                st.file = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&st.path)
                    .ok();
            }
            if let Some(ref mut f) = st.file {
                let _ = writeln!(f, "{}", entry);
            }
        }
    }
    events::publish(BusEvent::LogLine(entry));
}

pub fn recent_logs() -> Vec<String> {
    LOGGER
        .get()
        .and_then(|m| m.lock().ok())
        .map(|st| st.recent.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear_logs() {
    if let Some(m) = LOGGER.get() {
        if let Ok(mut st) = m.lock() {
            st.recent.clear();
            st.file = None;
            let _ = fs::write(&st.path, "");
            st.file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&st.path)
                .ok();
        }
    }
    events::publish(BusEvent::LogsCleared);
}

pub fn current_unix_ts() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn format_local_hms() -> String {
    let secs = current_unix_ts();
    let local = secs + 8 * 3600;
    let h = (local / 3600) % 24;
    let m = (local / 60) % 60;
    let s = local % 60;
    format!("{:02}:{:02}:{:02}", h, m, s)
}

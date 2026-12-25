use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Lightweight real-time push event broadcast from `zime-runtime` subsystems
/// (runtime state/config changes, cold-boot completion, logger, pack downloader)
/// to connected Settings UI Server-Sent Events (`/api/events`) subscribers.
#[derive(Debug, Clone)]
pub enum BusEvent {
    /// Mode / punctuation / script / passthrough changed (hotkey, inline candidate, tray, API).
    InputStateChanged,
    /// Full runtime config, stats, packs, layout, or context changed.
    ConfigChanged,
    /// Background cold-start preload finished (or aborted).
    BootReady,
    /// A new runtime log line was appended.
    LogLine(String),
    /// Runtime log buffer was cleared.
    LogsCleared,
    /// Pack download progress updated (throttled for streaming chunks, immediate on start/done/error).
    DownloadProgress,
    /// Typing character stats or Phase 3 AI inference latency updated (real-time lightweight SSE push).
    LiveStatsUpdated,
    /// Skin list, metadata, assets, or skin settings changed (e.g. from Skin Editor save & apply).
    SkinChanged,
}

const SUBSCRIBER_QUEUE_CAP: usize = 256;

struct EventBus {
    subscribers: Mutex<Vec<(u64, SyncSender<BusEvent>)>>,
    next_id: AtomicU64,
    subscriber_count: AtomicUsize,
}

impl EventBus {
    fn new() -> Self {
        Self {
            subscribers: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            subscriber_count: AtomicUsize::new(0),
        }
    }

    fn subscribe(&self) -> Subscription {
        let (tx, rx) = mpsc::sync_channel(SUBSCRIBER_QUEUE_CAP);
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.push((id, tx));
            self.subscriber_count.store(subs.len(), Ordering::Release);
        }
        Subscription { id, rx }
    }

    fn unsubscribe(&self, id: u64) {
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.retain(|(sub_id, _)| *sub_id != id);
            self.subscriber_count.store(subs.len(), Ordering::Release);
        }
    }

    fn publish(&self, event: BusEvent) {
        // Fast path: when no Settings UI SSE client is connected, do zero locking/cloning.
        if self.subscriber_count.load(Ordering::Acquire) == 0 {
            return;
        }
        let Ok(mut subs) = self.subscribers.lock() else {
            return;
        };
        let mut dead = false;
        subs.retain(|(_, tx)| match tx.try_send(event.clone()) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => true, // Never block publishers for a slow browser tab
            Err(TrySendError::Disconnected(_)) => {
                dead = true;
                false
            }
        });
        if dead {
            self.subscriber_count.store(subs.len(), Ordering::Release);
        }
    }
}

static BUS: OnceLock<EventBus> = OnceLock::new();

fn bus() -> &'static EventBus {
    BUS.get_or_init(EventBus::new)
}

/// Active subscription handle; automatically unregisters from the global bus on `Drop`.
pub struct Subscription {
    id: u64,
    rx: mpsc::Receiver<BusEvent>,
}

impl Subscription {
    pub fn recv_timeout(&self, timeout: Duration) -> Result<BusEvent, RecvTimeoutError> {
        self.rx.recv_timeout(timeout)
    }

    pub fn try_recv(&self) -> Result<BusEvent, mpsc::TryRecvError> {
        self.rx.try_recv()
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        bus().unsubscribe(self.id);
    }
}

/// Subscribe to real-time runtime push events.
pub fn subscribe() -> Subscription {
    bus().subscribe()
}

/// Broadcast a push event to all connected real-time subscribers (non-blocking).
pub fn publish(event: BusEvent) {
    bus().publish(event);
}

/// Returns true if at least one real-time subscriber is currently connected.
#[inline]
pub fn has_subscribers() -> bool {
    bus().subscriber_count.load(Ordering::Acquire) > 0
}

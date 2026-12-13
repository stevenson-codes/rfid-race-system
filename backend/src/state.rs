//! State shared between the reader task and the web handlers.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::sync::broadcast;
use tracing::warn;

use crate::models::TagRead;

/// How many reads `/reads/recent` keeps.
const RECENT_LIMIT: usize = 100;

/// Cloning an `AppState` is cheap: every clone points at the same channel and
/// the same list (that's what `Arc` is for), so all handlers see the same data.
#[derive(Clone)]
pub struct AppState {
    /// Every tag read is sent here. Anyone can `subscribe()` to get a live copy.
    pub live: broadcast::Sender<TagRead>,
    /// The latest reads, oldest first. The `Mutex` makes sure only one task
    /// changes or reads the list at a time.
    pub recent: Arc<Mutex<VecDeque<TagRead>>>,
}

impl AppState {
    pub fn new() -> AppState {
        // 1024 = how many reads a slow subscriber can fall behind before it
        // starts missing some.
        let (live, _) = broadcast::channel(1024);
        AppState {
            live,
            recent: Arc::new(Mutex::new(VecDeque::with_capacity(RECENT_LIMIT))),
        }
    }

    /// Runs forever, copying every live read into `recent`.
    pub async fn record_recent(self) {
        let mut reads = self.live.subscribe();
        loop {
            match reads.recv().await {
                Ok(read) => {
                    // `lock()` only fails if another thread panicked while
                    // holding the lock, which would be a bug, so unwrap is fine.
                    let mut recent = self.recent.lock().unwrap();
                    if recent.len() == RECENT_LIMIT {
                        recent.pop_front();
                    }
                    recent.push_back(read);
                }
                Err(broadcast::error::RecvError::Lagged(missed)) => {
                    warn!("recent-reads list fell behind and skipped {missed} reads");
                }
                Err(broadcast::error::RecvError::Closed) => return,
            }
        }
    }
}

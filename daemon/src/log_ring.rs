use std::collections::VecDeque;
use std::sync::Mutex;

use chrono::Utc;
use omend_ipc::DaemonLogEntry;

/// Bounded in-memory log ring exposed to the Diagnostics ("Nerd Mode") view.
pub struct LogRing {
    capacity: usize,
    entries: Mutex<VecDeque<DaemonLogEntry>>,
}

impl LogRing {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            entries: Mutex::new(VecDeque::with_capacity(capacity)),
        }
    }

    pub fn push(&self, level: &str, target: &str, message: impl Into<String>) {
        let mut guard = self.entries.lock().unwrap();
        if guard.len() >= self.capacity {
            guard.pop_front();
        }
        guard.push_back(DaemonLogEntry {
            timestamp: Utc::now(),
            level: level.to_string(),
            target: target.to_string(),
            message: message.into(),
        });
    }

    pub fn recent(&self, limit: usize) -> Vec<DaemonLogEntry> {
        let guard = self.entries.lock().unwrap();
        let take = limit.min(guard.len());
        guard.iter().rev().take(take).cloned().collect::<Vec<_>>().into_iter().rev().collect()
    }
}

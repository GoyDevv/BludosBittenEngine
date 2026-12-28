use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const MAX_LOG_RECORDS: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogRecord {
    pub level: LogLevel,
    pub subsystem: String,
    pub message: String,
    pub elapsed_ms: u64,
}

struct LogRing {
    start: Instant,
    records: VecDeque<LogRecord>,
}

fn global_log_ring() -> &'static Mutex<LogRing> {
    static RING: OnceLock<Mutex<LogRing>> = OnceLock::new();
    RING.get_or_init(|| {
        Mutex::new(LogRing {
            start: Instant::now(),
            records: VecDeque::with_capacity(MAX_LOG_RECORDS),
        })
    })
}

pub fn log_event(level: LogLevel, subsystem: impl Into<String>, message: impl Into<String>) {
    if let Ok(mut guard) = global_log_ring().lock() {
        if guard.records.len() >= MAX_LOG_RECORDS {
            guard.records.pop_front();
        }
        let elapsed_ms = guard.start.elapsed().as_millis() as u64;
        guard.records.push_back(LogRecord {
            level,
            subsystem: subsystem.into(),
            message: message.into(),
            elapsed_ms,
        });
    }
}

pub fn drain_log_events() -> Vec<LogRecord> {
    if let Ok(mut guard) = global_log_ring().lock() {
        guard.records.drain(..).collect()
    } else {
        Vec::new()
    }
}

pub fn recent_log_events() -> Vec<LogRecord> {
    if let Ok(guard) = global_log_ring().lock() {
        guard.records.iter().cloned().collect()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_ring_records_and_drains() {
        let _ = drain_log_events();
        log_event(LogLevel::Warn, "physics", "stack drift detected");
        let drained = drain_log_events();
        assert!(drained
            .iter()
            .any(|r| r.level == LogLevel::Warn && r.subsystem == "physics"));
    }
}

use std::any::Any;
use std::backtrace::Backtrace;
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_RECENT_LOGS: usize = 250;

struct CrashState {
    storage_root: Option<PathBuf>,
    active_project: Option<String>,
    recent_logs: VecDeque<String>,
    pending_crash_report: Option<String>,
}

impl Default for CrashState {
    fn default() -> Self {
        Self {
            storage_root: None,
            active_project: None,
            recent_logs: VecDeque::with_capacity(MAX_RECENT_LOGS),
            pending_crash_report: None,
        }
    }
}

static CRASH_STATE: OnceLock<Mutex<CrashState>> = OnceLock::new();
static HOOK_ONCE: Once = Once::new();

fn crash_state() -> &'static Mutex<CrashState> {
    CRASH_STATE.get_or_init(|| Mutex::new(CrashState::default()))
}

fn unix_secs_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sanitize_project_dir_name(project: Option<&str>) -> String {
    let Some(raw) = project.map(str::trim).filter(|s| !s.is_empty()) else {
        return "_no_project".to_string();
    };
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "_no_project".to_string()
    } else {
        out
    }
}

fn extract_payload_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

fn format_panic_location(info: &PanicHookInfo<'_>) -> String {
    if let Some(loc) = info.location() {
        format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
    } else {
        "unknown:0:0".to_string()
    }
}

fn build_and_write_report(
    storage_root: Option<&Path>,
    active_project: Option<&str>,
    logs_snapshot: &[String],
    op_name: Option<&str>,
    thread_name: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) -> String {
    let ts = unix_secs_now();
    let project_label = active_project
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("_no_project");

    let mut report = String::with_capacity(2048);
    let _ = writeln!(report, "=== BBE NATIVE CRASH REPORT ===");
    let _ = writeln!(report, "Timestamp (UTC unix): {ts}");
    if let Some(op) = op_name {
        let _ = writeln!(report, "Operation: {op}");
    }
    let _ = writeln!(report, "Thread: {thread_name}");
    let _ = writeln!(report, "Project: {project_label}");
    let _ = writeln!(report, "Location: {location}");
    let _ = writeln!(report, "Panic: {message}");
    let _ = writeln!(report, "\n--- Backtrace ---\n{backtrace}");
    let _ = writeln!(report, "\n--- Recent Engine Logs ({}) ---", logs_snapshot.len());
    for line in logs_snapshot {
        let _ = writeln!(report, "{line}");
    }

    if let Some(root) = storage_root {
        let proj_dir_name = sanitize_project_dir_name(active_project);
        let crash_dir = root.join("projects").join("crashes").join(proj_dir_name);
        if fs::create_dir_all(&crash_dir).is_ok() {
            let _ = fs::write(crash_dir.join("crash.txt"), &report);
            let _ = fs::write(crash_dir.join(format!("crash_{ts}.txt")), &report);
        }
    }

    report
}

fn record_crash_report(
    op_name: Option<&str>,
    thread_name: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) {
    let (storage_root, active_project, logs_snapshot) = {
        let state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
        (
            state.storage_root.clone(),
            state.active_project.clone(),
            state.recent_logs.iter().cloned().collect::<Vec<String>>(),
        )
    };

    let report = build_and_write_report(
        storage_root.as_deref(),
        active_project.as_deref(),
        &logs_snapshot,
        op_name,
        thread_name,
        message,
        location,
        backtrace,
    );

    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    state.pending_crash_report = Some(report);
}

pub fn install_panic_hook() {
    HOOK_ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let thread_name = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let message = extract_payload_message(info.payload());
            let location = format_panic_location(info);
            let backtrace = format!("{}", Backtrace::force_capture());
            record_crash_report(None, &thread_name, &message, &location, &backtrace);
        }));
    });
}

pub fn set_storage_root(path: &Path) {
    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    state.storage_root = Some(path.to_path_buf());
}

pub fn set_active_project(name: Option<&str>) {
    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    state.active_project = name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
}

pub fn get_active_project() -> String {
    let state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    state.active_project.clone().unwrap_or_default()
}

pub fn push_log(level: &str, msg: &str) {
    let ts = unix_secs_now();
    let entry = format!("[{ts}] [{level}] {msg}");
    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    while state.recent_logs.len() >= MAX_RECENT_LOGS {
        state.recent_logs.pop_front();
    }
    state.recent_logs.push_back(entry);
}

pub fn take_pending_crash_report() -> Option<String> {
    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    state.pending_crash_report.take()
}

pub fn run_guarded<T, F: FnOnce() -> T>(op_name: &str, default: T, f: F) -> T {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(val) => val,
        Err(payload) => {
            let needs_fallback = {
                let state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
                state.pending_crash_report.is_none()
            };
            if needs_fallback {
                let message = extract_payload_message(payload.as_ref());
                let thread_name = std::thread::current()
                    .name()
                    .unwrap_or("unnamed")
                    .to_string();
                let backtrace = format!("{}", Backtrace::force_capture());
                record_crash_report(Some(op_name), &thread_name, &message, "unknown:0:0", &backtrace);
            } else {
                push_log("ERROR", &format!("Caught unwind in {op_name}"));
            }
            default
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_guard_tracks_project_logs_and_writes_reports() {
        let tmp = std::env::temp_dir().join(format!(
            "bbe_crash_guard_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let logs: Vec<String> = (0..3).map(|i| format!("[0] [INFO] line-{i}")).collect();
        let report_proj = build_and_write_report(
            Some(&tmp),
            Some("My Demo/Game"),
            &logs,
            None,
            "worker",
            "synthetic crash boom",
            "src/test.rs:10:5",
            "frame0",
        );
        assert!(report_proj.contains("synthetic crash boom"));
        assert!(report_proj.contains("Project: My Demo/Game"));
        assert!(report_proj.contains("line-2"));

        let crash_dir = tmp.join("projects").join("crashes").join("My_Demo_Game");
        let latest = fs::read_to_string(crash_dir.join("crash.txt")).expect("crash.txt must exist");
        assert!(latest.contains("synthetic crash boom"));
        let stamped_count = fs::read_dir(&crash_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("crash_") && name.ends_with(".txt")
            })
            .count();
        assert!(stamped_count >= 1);

        let report_none = build_and_write_report(
            Some(&tmp),
            None,
            &logs,
            Some("no_proj_op"),
            "worker",
            "no project panic",
            "unknown:0:0",
            "frame0",
        );
        assert!(report_none.contains("Project: _no_project"));
        let no_proj_latest = tmp
            .join("projects")
            .join("crashes")
            .join("_no_project")
            .join("crash.txt");
        assert!(no_proj_latest.exists());

        install_panic_hook();
        install_panic_hook();
        set_storage_root(&tmp);
        for i in 0..275 {
            push_log("INFO", &format!("ring-{i}"));
        }
        {
            let state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
            assert_eq!(state.recent_logs.len(), MAX_RECENT_LOGS);
            assert!(state.recent_logs.back().unwrap().contains("ring-274"));
        }

        let _ = take_pending_crash_report();
        let res = run_guarded("test_op", 42_i32, || -> i32 {
            panic!("guarded boom");
        });
        assert_eq!(res, 42);
        let caught = take_pending_crash_report().expect("pending crash report must be populated");
        assert!(caught.contains("guarded boom"));
        assert!(take_pending_crash_report().is_none());

        let _ = fs::remove_dir_all(&tmp);
    }
}

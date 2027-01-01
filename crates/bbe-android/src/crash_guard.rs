use std::any::Any;
use std::backtrace::Backtrace;
use std::cell::{Cell, UnsafeCell};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, Once, OnceLock, TryLockError};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_RECENT_LOGS: usize = 250;
const PENDING_DIR_BUF_SIZE: usize = 512;

struct SyncUnsafeBuf<const N: usize>(UnsafeCell<[u8; N]>);

unsafe impl<const N: usize> Sync for SyncUnsafeBuf<N> {}

static PENDING_CRASH_DIR_BUF: SyncUnsafeBuf<PENDING_DIR_BUF_SIZE> =
    SyncUnsafeBuf(UnsafeCell::new([0u8; PENDING_DIR_BUF_SIZE]));
static PENDING_CRASH_DIR_LEN: AtomicUsize = AtomicUsize::new(0);
static PENDING_CRASH_DIR_WRITING: AtomicBool = AtomicBool::new(false);
static PENDING_CRASH_DIR_EXPLICIT: AtomicBool = AtomicBool::new(false);

thread_local! {
    static IN_PANIC_HOOK: Cell<bool> = const { Cell::new(false) };
}

struct PanicHookReentrancyGuard;

impl PanicHookReentrancyGuard {
    fn try_enter() -> Option<Self> {
        IN_PANIC_HOOK.with(|flag| {
            if flag.replace(true) {
                None
            } else {
                Some(Self)
            }
        })
    }
}

impl Drop for PanicHookReentrancyGuard {
    fn drop(&mut self) {
        IN_PANIC_HOOK.with(|flag| flag.set(false));
    }
}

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
static HAS_PENDING_CRASH_REPORT: AtomicBool = AtomicBool::new(false);

fn crash_state() -> &'static Mutex<CrashState> {
    CRASH_STATE.get_or_init(|| Mutex::new(CrashState::default()))
}

fn try_lock_crash_state() -> Option<MutexGuard<'static, CrashState>> {
    match crash_state().try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(poisoned)) => Some(poisoned.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}

fn unix_secs_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sanitize_pending_dir_str(dir: &str) -> &str {
    let trimmed = dir.trim();
    if trimmed == "/" {
        trimmed
    } else {
        trimmed.trim_end_matches(['/', '\\'])
    }
}

fn write_pending_crash_dir_inner(dir: &str, explicit: bool) -> bool {
    let clean = sanitize_pending_dir_str(dir);
    let bytes = clean.as_bytes();
    if bytes.is_empty() || bytes.len() >= PENDING_DIR_BUF_SIZE || bytes.contains(&0) {
        return false;
    }

    while PENDING_CRASH_DIR_WRITING
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        std::hint::spin_loop();
    }

    if !explicit
        && (PENDING_CRASH_DIR_EXPLICIT.load(Ordering::Acquire)
            || PENDING_CRASH_DIR_LEN.load(Ordering::Acquire) > 0)
    {
        PENDING_CRASH_DIR_WRITING.store(false, Ordering::Release);
        return false;
    }

    PENDING_CRASH_DIR_LEN.store(0, Ordering::Release);

    unsafe {
        let ptr = PENDING_CRASH_DIR_BUF.0.get().cast::<u8>();
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len());
        *ptr.add(bytes.len()) = 0;
    }

    PENDING_CRASH_DIR_LEN.store(bytes.len(), Ordering::Release);
    if explicit {
        PENDING_CRASH_DIR_EXPLICIT.store(true, Ordering::Release);
    }
    PENDING_CRASH_DIR_WRITING.store(false, Ordering::Release);

    let _ = fs::create_dir_all(clean);
    true
}

fn copy_pending_crash_dir(dst: &mut [u8]) -> usize {
    if PENDING_CRASH_DIR_WRITING.load(Ordering::Acquire) {
        return 0;
    }
    let len = PENDING_CRASH_DIR_LEN.load(Ordering::Acquire);
    if len == 0 || len >= PENDING_DIR_BUF_SIZE || len > dst.len() {
        return 0;
    }
    unsafe {
        let src = PENDING_CRASH_DIR_BUF.0.get().cast::<u8>();
        std::ptr::copy_nonoverlapping(src, dst.as_mut_ptr(), len);
    }
    if PENDING_CRASH_DIR_WRITING.load(Ordering::Acquire)
        || PENDING_CRASH_DIR_LEN.load(Ordering::Acquire) != len
    {
        return 0;
    }
    len
}

fn get_pending_crash_dir_path() -> Option<PathBuf> {
    let mut buf = [0u8; PENDING_DIR_BUF_SIZE];
    let len = copy_pending_crash_dir(&mut buf);
    if len == 0 {
        return None;
    }
    std::str::from_utf8(&buf[..len]).ok().map(PathBuf::from)
}

pub fn set_pending_crash_dir(dir: &str) {
    let _ = write_pending_crash_dir_inner(dir, true);
}

#[cfg_attr(not(unix), allow(dead_code))]
struct StackWriter<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

#[cfg_attr(not(unix), allow(dead_code))]
impl<'a> StackWriter<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn len(&self) -> usize {
        self.pos
    }

    fn push_byte(&mut self, b: u8) {
        if self.pos < self.buf.len() {
            self.buf[self.pos] = b;
            self.pos += 1;
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        let avail = self.buf.len().saturating_sub(self.pos);
        let n = bytes.len().min(avail);
        if n > 0 {
            self.buf[self.pos..self.pos + n].copy_from_slice(&bytes[..n]);
            self.pos += n;
        }
    }

    fn push_u64_dec(&mut self, mut val: u64) {
        let mut tmp = [0u8; 20];
        let mut idx = 0usize;
        if val == 0 {
            self.push_byte(b'0');
            return;
        }
        while val > 0 {
            tmp[idx] = b'0' + (val % 10) as u8;
            val /= 10;
            idx += 1;
        }
        while idx > 0 {
            idx -= 1;
            self.push_byte(tmp[idx]);
        }
    }

    fn push_i32_dec(&mut self, val: i32) {
        if val < 0 {
            self.push_byte(b'-');
            let mag = val.unsigned_abs() as u64;
            self.push_u64_dec(mag);
        } else {
            self.push_u64_dec(val as u64);
        }
    }

    fn push_usize_hex(&mut self, mut val: usize) {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        self.push_bytes(b"0x");
        if val == 0 {
            self.push_byte(b'0');
            return;
        }
        let mut tmp = [0u8; 16];
        let mut idx = 0usize;
        while val > 0 {
            tmp[idx] = HEX[val & 0xf];
            val >>= 4;
            idx += 1;
        }
        while idx > 0 {
            idx -= 1;
            self.push_byte(tmp[idx]);
        }
    }

    fn finish_cstr(&mut self) -> bool {
        if self.pos < self.buf.len() {
            self.buf[self.pos] = 0;
            true
        } else {
            false
        }
    }
}

#[cfg(unix)]
mod unix_signals {
    use super::{StackWriter, copy_pending_crash_dir, PENDING_DIR_BUF_SIZE};
    use std::cell::{Cell, UnsafeCell};
    use std::mem::MaybeUninit;
    use std::sync::atomic::{AtomicBool, Ordering};

    const ALT_STACK_SIZE: usize = 32 * 1024;

    const HANDLED_SIGNALS: [libc::c_int; 5] = [
        libc::SIGSEGV,
        libc::SIGABRT,
        libc::SIGBUS,
        libc::SIGFPE,
        libc::SIGILL,
    ];

    struct PrevActionSlot {
        valid: AtomicBool,
        action: UnsafeCell<MaybeUninit<libc::sigaction>>,
    }

    unsafe impl Sync for PrevActionSlot {}

    impl PrevActionSlot {
        const fn empty() -> Self {
            Self {
                valid: AtomicBool::new(false),
                action: UnsafeCell::new(MaybeUninit::uninit()),
            }
        }
    }

    static PREV_ACTIONS: [PrevActionSlot; 5] = [
        PrevActionSlot::empty(),
        PrevActionSlot::empty(),
        PrevActionSlot::empty(),
        PrevActionSlot::empty(),
        PrevActionSlot::empty(),
    ];

    static SIGNAL_HANDLERS_INSTALLED: AtomicBool = AtomicBool::new(false);
    static IN_SIGNAL_HANDLER: AtomicBool = AtomicBool::new(false);

    thread_local! {
        static THREAD_ALT_STACK_INSTALLED: Cell<bool> = const { Cell::new(false) };
    }

    fn signal_slot(sig: libc::c_int) -> Option<usize> {
        match sig {
            libc::SIGSEGV => Some(0),
            libc::SIGABRT => Some(1),
            libc::SIGBUS => Some(2),
            libc::SIGFPE => Some(3),
            libc::SIGILL => Some(4),
            _ => None,
        }
    }

    #[cfg(target_os = "android")]
    unsafe fn current_errno() -> libc::c_int {
        unsafe { *libc::__errno() }
    }

    #[cfg(any(target_os = "linux", target_os = "l4re"))]
    unsafe fn current_errno() -> libc::c_int {
        unsafe { *libc::__errno_location() }
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    unsafe fn current_errno() -> libc::c_int {
        unsafe { *libc::__error() }
    }

    #[cfg(not(any(
        target_os = "android",
        target_os = "linux",
        target_os = "l4re",
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    )))]
    unsafe fn current_errno() -> libc::c_int {
        0
    }

    fn signal_name(sig: libc::c_int) -> &'static [u8] {
        match sig {
            libc::SIGSEGV => b"SIGSEGV",
            libc::SIGABRT => b"SIGABRT",
            libc::SIGBUS => b"SIGBUS",
            libc::SIGFPE => b"SIGFPE",
            libc::SIGILL => b"SIGILL",
            _ => b"UNKNOWN",
        }
    }

    pub(super) fn write_native_signal_crash_file(
        dir: &[u8],
        sig: libc::c_int,
        si_code: libc::c_int,
        si_addr: usize,
        pid: libc::pid_t,
    ) -> bool {
        if dir.is_empty() {
            return false;
        }

        let mut path_buf = [0u8; 640];
        let mut pw = StackWriter::new(&mut path_buf);
        pw.push_bytes(dir);
        if dir[dir.len() - 1] != b'/' {
            pw.push_byte(b'/');
        }
        pw.push_bytes(b"native_signal_");
        pw.push_i32_dec(sig);
        pw.push_byte(b'_');
        pw.push_i32_dec(pid);
        pw.push_bytes(b".txt");
        if !pw.finish_cstr() {
            return false;
        }

        let mut body_buf = [0u8; 1024];
        let mut bw = StackWriter::new(&mut body_buf);
        bw.push_bytes(b"=== BBE NATIVE SIGNAL CRASH REPORT ===\n");
        bw.push_bytes(b"Signal: ");
        bw.push_bytes(signal_name(sig));
        bw.push_bytes(b" (");
        bw.push_i32_dec(sig);
        bw.push_bytes(b")\n");
        bw.push_bytes(b"si_code: ");
        bw.push_i32_dec(si_code);
        bw.push_byte(b'\n');
        bw.push_bytes(b"Fault Address (si_addr): ");
        bw.push_usize_hex(si_addr);
        bw.push_byte(b'\n');
        bw.push_bytes(b"PID: ");
        bw.push_i32_dec(pid);
        bw.push_byte(b'\n');
        bw.push_bytes(b"Note: Captured by async-signal-safe native POSIX signal handler.\n");
        let body_len = bw.len();

        unsafe {
            let fd = libc::open(
                path_buf.as_ptr().cast::<libc::c_char>(),
                libc::O_CREAT | libc::O_WRONLY | libc::O_TRUNC,
                0o600 as libc::c_uint,
            );
            if fd < 0 {
                return false;
            }
            let mut written = 0usize;
            while written < body_len {
                let n = libc::write(
                    fd,
                    body_buf.as_ptr().add(written).cast::<libc::c_void>(),
                    body_len - written,
                );
                if n > 0 {
                    written += n as usize;
                } else if n < 0 && current_errno() == libc::EINTR {
                    continue;
                } else {
                    break;
                }
            }
            let _ = libc::fsync(fd);
            let _ = libc::close(fd);
            written == body_len
        }
    }

    extern "C" fn native_signal_handler(
        sig: libc::c_int,
        info: *mut libc::siginfo_t,
        _ucontext: *mut libc::c_void,
    ) {
        if IN_SIGNAL_HANDLER
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
        {
            let pid = unsafe { libc::getpid() };
            let (si_code, si_addr) = if info.is_null() {
                (0_i32, 0_usize)
            } else {
                unsafe {
                    let code = (*info).si_code;
                    let addr = (*info).si_addr() as usize;
                    (code, addr)
                }
            };
            let mut dir_buf = [0u8; PENDING_DIR_BUF_SIZE];
            let dir_len = copy_pending_crash_dir(&mut dir_buf);
            if dir_len > 0 {
                let _ = write_native_signal_crash_file(
                    &dir_buf[..dir_len],
                    sig,
                    si_code,
                    si_addr,
                    pid,
                );
            }
        }
        unsafe {
            let mut restored = false;
            if let Some(idx) = signal_slot(sig) {
                if PREV_ACTIONS[idx].valid.load(Ordering::Acquire) {
                    let prev_ptr = (*PREV_ACTIONS[idx].action.get()).as_ptr();
                    if (*prev_ptr).sa_sigaction != native_signal_handler as *const () as usize
                        && libc::sigaction(sig, prev_ptr, std::ptr::null_mut()) == 0
                    {
                        restored = true;
                    }
                }
            }
            if !restored {
                libc::signal(sig, libc::SIG_DFL);
            }
            libc::raise(sig);
        }
    }

    pub(super) fn ensure_thread_alt_stack_impl() {
        THREAD_ALT_STACK_INSTALLED.with(|installed| {
            if installed.get() {
                return;
            }
            let mut stack =
                vec![0u128; ALT_STACK_SIZE / std::mem::size_of::<u128>()].into_boxed_slice();
            let ss = libc::stack_t {
                ss_sp: stack.as_mut_ptr().cast::<libc::c_void>(),
                ss_flags: 0,
                ss_size: ALT_STACK_SIZE,
            };
            let rc = unsafe { libc::sigaltstack(&ss, std::ptr::null_mut()) };
            if rc == 0 {
                let _ = Box::leak(stack);
                installed.set(true);
            }
        });
    }

    pub(super) fn install_signal_handlers_impl() {
        ensure_thread_alt_stack_impl();
        if SIGNAL_HANDLERS_INSTALLED.swap(true, Ordering::AcqRel) {
            return;
        }
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = native_signal_handler as *const () as usize;
            sa.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK | libc::SA_RESETHAND;
            libc::sigemptyset(&mut sa.sa_mask);
            for (idx, &sig) in HANDLED_SIGNALS.iter().enumerate() {
                let mut prev: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(sig, &sa, &mut prev) == 0 {
                    (*PREV_ACTIONS[idx].action.get()).write(prev);
                    PREV_ACTIONS[idx].valid.store(true, Ordering::Release);
                }
            }
        }
    }
}

#[cfg(unix)]
pub fn ensure_thread_alt_stack() {
    unix_signals::ensure_thread_alt_stack_impl();
}

#[cfg(not(unix))]
pub fn ensure_thread_alt_stack() {}

#[cfg(unix)]
pub fn install_signal_handlers() {
    unix_signals::install_signal_handlers_impl();
}

#[cfg(not(unix))]
pub fn install_signal_handlers() {}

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

fn write_pending_panic_file(ts: u64, report: &str) {
    if let Some(pending_dir) = get_pending_crash_dir_path() {
        if fs::create_dir_all(&pending_dir).is_ok() {
            let file_path = pending_dir.join(format!("rust_panic_{ts}.txt"));
            if let Ok(mut file) = fs::File::create(file_path) {
                let _ = file.write_all(report.as_bytes());
                let _ = file.sync_all();
            }
        }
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
    let _ = writeln!(
        report,
        "\n--- Recent Engine Logs ({}) ---",
        logs_snapshot.len()
    );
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

    write_pending_panic_file(ts, &report);

    report
}

fn record_crash_report(
    op_name: Option<&str>,
    thread_name: &str,
    message: &str,
    location: &str,
    backtrace: &str,
) {
    let (storage_root, active_project, logs_snapshot) = match try_lock_crash_state() {
        Some(state) => (
            state.storage_root.clone(),
            state.active_project.clone(),
            state.recent_logs.iter().cloned().collect::<Vec<String>>(),
        ),
        None => (None, None, Vec::new()),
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

    if let Some(mut state) = try_lock_crash_state() {
        state.pending_crash_report = Some(report);
        HAS_PENDING_CRASH_REPORT.store(true, Ordering::Release);
    }
}

pub fn install_panic_hook() {
    HOOK_ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let Some(_reentrancy_guard) = PanicHookReentrancyGuard::try_enter() else {
                return;
            };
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
    install_signal_handlers();
}

pub fn install() {
    install_panic_hook();
}

pub fn set_storage_root(path: &Path) {
    {
        let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
        state.storage_root = Some(path.to_path_buf());
    }
    if PENDING_CRASH_DIR_LEN.load(Ordering::Acquire) == 0 {
        let fallback = path.join("pending_crashes");
        if let Some(fallback_str) = fallback.to_str() {
            let _ = write_pending_crash_dir_inner(fallback_str, false);
        }
    }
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

pub fn has_pending_crash_report() -> bool {
    HAS_PENDING_CRASH_REPORT.load(Ordering::Relaxed)
}

pub fn take_pending_crash_report() -> Option<String> {
    let mut state = crash_state().lock().unwrap_or_else(|e| e.into_inner());
    let report = state.pending_crash_report.take();
    HAS_PENDING_CRASH_REPORT.store(false, Ordering::Release);
    report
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
                record_crash_report(
                    Some(op_name),
                    &thread_name,
                    &message,
                    "unknown:0:0",
                    &backtrace,
                );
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

    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn reset_pending_crash_dir_for_test() {
        PENDING_CRASH_DIR_LEN.store(0, Ordering::Release);
        PENDING_CRASH_DIR_EXPLICIT.store(false, Ordering::Release);
        PENDING_CRASH_DIR_WRITING.store(false, Ordering::Release);
    }

    #[test]
    fn crash_guard_tracks_project_logs_and_writes_reports() {
        let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_pending_crash_dir_for_test();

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
        let latest =
            fs::read_to_string(crash_dir.join("crash.txt")).expect("crash.txt must exist");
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
        let caught =
            take_pending_crash_report().expect("pending crash report must be populated");
        assert!(caught.contains("guarded boom"));
        assert!(take_pending_crash_report().is_none());

        let pending_dir = tmp.join("pending_crashes");
        let panic_file_count = fs::read_dir(&pending_dir)
            .expect("fallback pending_crashes dir must exist")
            .filter_map(Result::ok)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("rust_panic_") && name.ends_with(".txt")
            })
            .count();
        assert!(panic_file_count >= 1);

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn pending_crash_dir_buffer_and_storage_fallback() {
        let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_pending_crash_dir_for_test();

        let tmp = std::env::temp_dir().join(format!(
            "bbe_pending_dir_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        set_storage_root(&tmp);
        let fallback_expected = tmp.join("pending_crashes");
        assert_eq!(
            get_pending_crash_dir_path().as_deref(),
            Some(fallback_expected.as_path())
        );

        let explicit_dir = tmp.join("no_backup_pending");
        let explicit_with_slash = format!("{}/", explicit_dir.to_string_lossy());
        set_pending_crash_dir(&explicit_with_slash);
        assert_eq!(
            get_pending_crash_dir_path().as_deref(),
            Some(explicit_dir.as_path())
        );

        let mut buf = [0u8; PENDING_DIR_BUF_SIZE];
        let n = copy_pending_crash_dir(&mut buf);
        assert_eq!(&buf[..n], explicit_dir.to_string_lossy().as_bytes());

        let oversized = "a".repeat(PENDING_DIR_BUF_SIZE);
        set_pending_crash_dir(&oversized);
        assert_eq!(
            get_pending_crash_dir_path().as_deref(),
            Some(explicit_dir.as_path())
        );

        let other_root = tmp.join("other_root");
        set_storage_root(&other_root);
        assert_eq!(
            get_pending_crash_dir_path().as_deref(),
            Some(explicit_dir.as_path())
        );

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn stack_writer_formats_decimal_and_hex_safely() {
        let mut buf = [0u8; 64];
        let mut w = StackWriter::new(&mut buf);
        w.push_bytes(b"u=");
        w.push_u64_dec(0);
        w.push_bytes(b",i=");
        w.push_i32_dec(-12345);
        w.push_bytes(b",min=");
        w.push_i32_dec(i32::MIN);
        w.push_bytes(b",h0=");
        w.push_usize_hex(0);
        w.push_bytes(b",h=");
        w.push_usize_hex(0xdead_beef);
        assert!(w.finish_cstr());
        let len = w.len();
        assert_eq!(
            &buf[..len],
            b"u=0,i=-12345,min=-2147483648,h0=0x0,h=0xdeadbeef"
        );
        assert_eq!(buf[len], 0);

        let mut tiny = [0u8; 4];
        let mut tw = StackWriter::new(&mut tiny);
        tw.push_bytes(b"abcdef");
        assert_eq!(tw.len(), 4);
        assert!(!tw.finish_cstr());
        assert_eq!(&tiny, b"abcd");
    }

    #[test]
    fn reentrancy_guard_and_try_lock_prevent_panic_deadlock() {
        let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_pending_crash_dir_for_test();

        {
            let first = PanicHookReentrancyGuard::try_enter();
            assert!(first.is_some());
            assert!(PanicHookReentrancyGuard::try_enter().is_none());
        }
        assert!(PanicHookReentrancyGuard::try_enter().is_some());

        let tmp = std::env::temp_dir().join(format!(
            "bbe_deadlock_guard_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        set_pending_crash_dir(&tmp.to_string_lossy());

        {
            let _held = crash_state().lock().unwrap_or_else(|e| e.into_inner());
            record_crash_report(
                Some("locked_op"),
                "worker",
                "locked panic",
                "src/lib.rs:1:1",
                "bt",
            );
        }

        let panic_files = fs::read_dir(&tmp)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name.starts_with("rust_panic_") && name.ends_with(".txt")
            })
            .count();
        assert!(panic_files >= 1);

        ensure_thread_alt_stack();
        ensure_thread_alt_stack();

        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(unix)]
    #[test]
    fn raw_posix_signal_crash_writer_persists_report() {
        let _guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());

        let tmp = std::env::temp_dir().join(format!(
            "bbe_posix_signal_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let dir_str = tmp.to_string_lossy().to_string();
        let ok = unix_signals::write_native_signal_crash_file(
            dir_str.as_bytes(),
            libc::SIGSEGV,
            1,
            0xdead_beef,
            12345,
        );
        assert!(ok);

        let expected_file = tmp.join(format!("native_signal_{}_12345.txt", libc::SIGSEGV));
        let contents =
            fs::read_to_string(&expected_file).expect("native signal crash file must exist");
        assert!(contents.contains("SIGSEGV"));
        assert!(contents.contains("si_code: 1"));
        assert!(contents.contains("0xdeadbeef"));
        assert!(contents.contains("PID: 12345"));
        assert!(contents.contains("async-signal-safe"));

        let _ = fs::remove_dir_all(&tmp);
    }
}

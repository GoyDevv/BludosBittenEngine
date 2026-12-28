use crossbeam_deque::{Injector, Steal, Stealer, Worker};
use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TaskPriority {
    PerfBarrier,
    BackgroundAsync,
}

#[derive(Copy, Clone, Debug)]
pub struct JobPoolConfig {
    pub perf_threads: usize,
    pub background_threads: usize,
    pub inline_threshold: usize,
}

impl Default for JobPoolConfig {
    fn default() -> Self {
        let cpus = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let perf_threads = (cpus / 4).clamp(1, 4);
        let background_threads = (cpus.saturating_sub(perf_threads)).clamp(1, 2);
        Self {
            perf_threads,
            background_threads,
            inline_threshold: 256,
        }
    }
}

type JobFn = Box<dyn FnOnce() + Send + 'static>;
type Latch = (AtomicUsize, Mutex<bool>, Condvar);
type PanicSlot = Mutex<Option<Box<dyn Any + Send + 'static>>>;

struct LaneWake {
    lock: Mutex<u64>,
    cv: Condvar,
}

impl LaneWake {
    fn new() -> Self {
        Self {
            lock: Mutex::new(0),
            cv: Condvar::new(),
        }
    }

    fn notify_one(&self) {
        {
            let mut epoch = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            *epoch = epoch.wrapping_add(1);
        }
        self.cv.notify_one();
    }

    fn notify_all(&self) {
        {
            let mut epoch = self.lock.lock().unwrap_or_else(|e| e.into_inner());
            *epoch = epoch.wrapping_add(1);
        }
        self.cv.notify_all();
    }
}

#[derive(Copy, Clone)]
struct ErasedFn {
    data: *const (),
    call: unsafe fn(*const (), usize),
}

unsafe impl Send for ErasedFn {}
unsafe impl Sync for ErasedFn {}

impl ErasedFn {
    fn new<F: Fn(usize) + Sync>(f: &F) -> Self {
        unsafe fn trampoline<F: Fn(usize) + Sync>(ptr: *const (), idx: usize) {
            let func = unsafe { &*(ptr as *const F) };
            func(idx);
        }
        Self {
            data: (f as *const F).cast::<()>(),
            call: trampoline::<F>,
        }
    }

    unsafe fn invoke(self, idx: usize) {
        unsafe { (self.call)(self.data, idx) };
    }
}

struct LatchDropGuard {
    latch: Arc<Latch>,
}

impl Drop for LatchDropGuard {
    fn drop(&mut self) {
        if self.latch.0.fetch_sub(1, Ordering::AcqRel) == 1 {
            let mut done = self.latch.1.lock().unwrap_or_else(|e| e.into_inner());
            *done = true;
            drop(done);
            self.latch.2.notify_all();
        }
    }
}

struct WaitGuard {
    latch: Arc<Latch>,
}

impl Drop for WaitGuard {
    fn drop(&mut self) {
        if self.latch.0.load(Ordering::Acquire) == 0 {
            return;
        }
        let mut done = self.latch.1.lock().unwrap_or_else(|e| e.into_inner());
        while !*done && self.latch.0.load(Ordering::Acquire) > 0 {
            done = self.latch.2.wait(done).unwrap_or_else(|e| e.into_inner());
        }
    }
}

struct PoolShared {
    perf_injector: Injector<JobFn>,
    bg_injector: Injector<JobFn>,
    shutdown: AtomicBool,
    perf_wake: LaneWake,
    bg_wake: LaneWake,
}

pub struct JobSystem {
    shared: Arc<PoolShared>,
    handles: Vec<JoinHandle<()>>,
    inline_threshold: usize,
    perf_threads: usize,
    background_threads: usize,
}

impl JobSystem {
    pub fn new(config: JobPoolConfig) -> Self {
        let shared = Arc::new(PoolShared {
            perf_injector: Injector::new(),
            bg_injector: Injector::new(),
            shutdown: AtomicBool::new(false),
            perf_wake: LaneWake::new(),
            bg_wake: LaneWake::new(),
        });

        let mut perf_workers = Vec::with_capacity(config.perf_threads);
        let mut perf_stealers = Vec::with_capacity(config.perf_threads);
        for _ in 0..config.perf_threads {
            let w = Worker::<JobFn>::new_fifo();
            perf_stealers.push(w.stealer());
            perf_workers.push(w);
        }

        let mut bg_workers = Vec::with_capacity(config.background_threads);
        let mut bg_stealers = Vec::with_capacity(config.background_threads);
        for _ in 0..config.background_threads {
            let w = Worker::<JobFn>::new_fifo();
            bg_stealers.push(w.stealer());
            bg_workers.push(w);
        }

        let mut handles = Vec::with_capacity(config.perf_threads + config.background_threads);
        for (idx, worker) in perf_workers.into_iter().enumerate() {
            let s = Arc::clone(&shared);
            let stealers = perf_stealers.clone();
            let handle = thread::Builder::new()
                .name(format!("bbe-perf-{idx}"))
                .spawn(move || {
                    worker_loop(worker, &s.perf_injector, &stealers, &s.perf_wake, &s);
                })
                .expect("failed to spawn perf worker thread");
            handles.push(handle);
        }

        for (idx, worker) in bg_workers.into_iter().enumerate() {
            let s = Arc::clone(&shared);
            let stealers = bg_stealers.clone();
            let handle = thread::Builder::new()
                .name(format!("bbe-bg-{idx}"))
                .spawn(move || {
                    worker_loop(worker, &s.bg_injector, &stealers, &s.bg_wake, &s);
                })
                .expect("failed to spawn background worker thread");
            handles.push(handle);
        }

        Self {
            shared,
            handles,
            inline_threshold: config.inline_threshold,
            perf_threads: config.perf_threads,
            background_threads: config.background_threads,
        }
    }

    pub fn background_thread_count(&self) -> usize {
        self.background_threads
    }

    pub fn spawn(&self, priority: TaskPriority, job: impl FnOnce() + Send + 'static) {
        let guarded = move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(job)).is_err() {
                crate::logging::log_event(
                    crate::logging::LogLevel::Error,
                    "jobs",
                    "spawned job panicked and was isolated from worker thread",
                );
            }
        };
        let has_workers = match priority {
            TaskPriority::PerfBarrier => self.perf_threads > 0,
            TaskPriority::BackgroundAsync => self.background_threads > 0,
        };
        if !has_workers {
            guarded();
            return;
        }
        let boxed: JobFn = Box::new(guarded);
        let lane = match priority {
            TaskPriority::PerfBarrier => {
                self.shared.perf_injector.push(boxed);
                &self.shared.perf_wake
            }
            TaskPriority::BackgroundAsync => {
                self.shared.bg_injector.push(boxed);
                &self.shared.bg_wake
            }
        };
        lane.notify_one();
    }

    pub fn parallel_for<F>(&self, count: usize, f: F)
    where
        F: Fn(usize) + Sync,
    {
        if count == 0 {
            return;
        }
        if count < self.inline_threshold || self.perf_threads <= 1 {
            for i in 0..count {
                f(i);
            }
            return;
        }

        let workers = self.perf_threads.min(count);
        let chunk = count.div_ceil(workers);
        let actual_workers = count.div_ceil(chunk);
        if actual_workers <= 1 {
            for i in 0..count {
                f(i);
            }
            return;
        }

        let dispatched = actual_workers - 1;
        let latch: Arc<Latch> = Arc::new((
            AtomicUsize::new(dispatched),
            Mutex::new(false),
            Condvar::new(),
        ));
        let panic_slot: Arc<PanicSlot> = Arc::new(Mutex::new(None));
        let f_ptr = ErasedFn::new(&f);
        let wait_guard = WaitGuard {
            latch: Arc::clone(&latch),
        };

        for w in 1..actual_workers {
            let start = w * chunk;
            let end = (start + chunk).min(count);
            let guard = LatchDropGuard {
                latch: Arc::clone(&latch),
            };
            let panic_slot = Arc::clone(&panic_slot);
            let job: JobFn = Box::new(move || {
                let _guard = guard;
                let res = panic::catch_unwind(AssertUnwindSafe(|| {
                    for i in start..end {
                        unsafe { f_ptr.invoke(i) };
                    }
                }));
                if let Err(payload) = res {
                    let mut slot = panic_slot.lock().unwrap_or_else(|e| e.into_inner());
                    if slot.is_none() {
                        *slot = Some(payload);
                    }
                }
            });
            self.shared.perf_injector.push(job);
        }

        self.shared.perf_wake.notify_all();

        let chunk0_end = chunk.min(count);
        let chunk0_res = panic::catch_unwind(AssertUnwindSafe(|| {
            for i in 0..chunk0_end {
                f(i);
            }
        }));
        if let Err(payload) = chunk0_res {
            let mut slot = panic_slot.lock().unwrap_or_else(|e| e.into_inner());
            if slot.is_none() {
                *slot = Some(payload);
            }
        }

        wait_for_latch(&self.shared, &latch);
        drop(wait_guard);

        if let Some(payload) = panic_slot
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            panic::resume_unwind(payload);
        }
    }

    pub fn perf_thread_count(&self) -> usize {
        self.perf_threads
    }
}

impl Drop for JobSystem {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        self.shared.perf_wake.notify_all();
        self.shared.bg_wake.notify_all();
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

fn wait_for_latch(shared: &PoolShared, latch: &Latch) {
    while latch.0.load(Ordering::Acquire) > 0 {
        match shared.perf_injector.steal() {
            Steal::Success(job) => {
                job();
                continue;
            }
            Steal::Retry => {
                std::hint::spin_loop();
                continue;
            }
            Steal::Empty => {}
        }
        let mut done = latch.1.lock().unwrap_or_else(|e| e.into_inner());
        while !*done && latch.0.load(Ordering::Acquire) > 0 {
            if let Steal::Success(job) = shared.perf_injector.steal() {
                drop(done);
                job();
                done = latch.1.lock().unwrap_or_else(|e| e.into_inner());
                continue;
            }
            done = latch.2.wait(done).unwrap_or_else(|e| e.into_inner());
        }
    }
}

fn worker_loop(
    local: Worker<JobFn>,
    injector: &Injector<JobFn>,
    stealers: &[Stealer<JobFn>],
    lane: &LaneWake,
    shared: &PoolShared,
) {
    loop {
        let seen = *lane.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(job) = find_task(&local, injector, stealers) {
            job();
            continue;
        }
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        let mut guard = lane.lock.lock().unwrap_or_else(|e| e.into_inner());
        while !shared.shutdown.load(Ordering::Acquire) && *guard == seen {
            guard = lane.cv.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }
}

fn find_task(
    local: &Worker<JobFn>,
    injector: &Injector<JobFn>,
    stealers: &[Stealer<JobFn>],
) -> Option<JobFn> {
    local.pop().or_else(|| {
        std::iter::repeat_with(|| {
            injector
                .steal_batch_and_pop(local)
                .or_else(|| stealers.iter().map(|s| s.steal()).collect::<Steal<JobFn>>())
        })
        .find(|s| !s.is_retry())
        .and_then(|s| s.success())
    })
}

#[cfg(test)]
mod tests {
    use super::{find_task, JobFn, JobPoolConfig, JobSystem, TaskPriority};
    use crossbeam_deque::{Injector, Worker};
    use std::panic::{self, AssertUnwindSafe};
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn job_system_runs_async_and_parallel_for() {
        let jobs = JobSystem::new(JobPoolConfig {
            perf_threads: 2,
            background_threads: 1,
            inline_threshold: 64,
        });
        let counter = Arc::new(AtomicUsize::new(0));
        for _ in 0..32 {
            let c = Arc::clone(&counter);
            jobs.spawn(TaskPriority::BackgroundAsync, move || {
                c.fetch_add(1, Ordering::Relaxed);
            });
        }
        while counter.load(Ordering::Relaxed) < 32 {
            std::thread::yield_now();
        }
        let sum = AtomicUsize::new(0);
        jobs.parallel_for(512, |i| {
            sum.fetch_add(i, Ordering::Relaxed);
        });
        assert_eq!(sum.load(Ordering::Relaxed), (0..512).sum::<usize>());
    }

    #[test]
    fn parallel_for_exact_partitioning_and_fast_paths() {
        let jobs = JobSystem::new(JobPoolConfig {
            perf_threads: 4,
            background_threads: 1,
            inline_threshold: 16,
        });

        let zero_called = AtomicUsize::new(0);
        jobs.parallel_for(0, |_| {
            zero_called.fetch_add(1, Ordering::Relaxed);
        });
        assert_eq!(zero_called.load(Ordering::Relaxed), 0);

        let small_sum = AtomicUsize::new(0);
        jobs.parallel_for(10, |i| {
            small_sum.fetch_add(i, Ordering::Relaxed);
        });
        assert_eq!(small_sum.load(Ordering::Relaxed), (0..10).sum::<usize>());

        let count = 1003;
        let visits: Vec<AtomicUsize> = (0..count).map(|_| AtomicUsize::new(0)).collect();
        jobs.parallel_for(count, |i| {
            visits[i].fetch_add(1, Ordering::Relaxed);
        });
        for (i, slot) in visits.iter().enumerate() {
            assert_eq!(slot.load(Ordering::Relaxed), 1, "index {i} visit mismatch");
        }

        let single = JobSystem::new(JobPoolConfig {
            perf_threads: 1,
            background_threads: 1,
            inline_threshold: 4,
        });
        let single_sum = AtomicUsize::new(0);
        single.parallel_for(128, |i| {
            single_sum.fetch_add(i, Ordering::Relaxed);
        });
        assert_eq!(single_sum.load(Ordering::Relaxed), (0..128).sum::<usize>());
    }

    #[test]
    fn parallel_for_propagates_panic_and_keeps_pool_healthy() {
        let jobs = JobSystem::new(JobPoolConfig {
            perf_threads: 4,
            background_threads: 1,
            inline_threshold: 8,
        });

        let panic_res = panic::catch_unwind(AssertUnwindSafe(|| {
            jobs.parallel_for(256, |i| {
                if i == 200 {
                    panic!("worker chunk panic");
                }
            });
        }));
        assert!(panic_res.is_err());

        let sum = AtomicUsize::new(0);
        jobs.parallel_for(256, |i| {
            sum.fetch_add(i, Ordering::Relaxed);
        });
        assert_eq!(sum.load(Ordering::Relaxed), (0..256).sum::<usize>());
    }

    #[test]
    fn find_task_steals_past_empty_stealers() {
        let local = Worker::<JobFn>::new_fifo();
        let peer_empty = Worker::<JobFn>::new_fifo();
        let peer_busy = Worker::<JobFn>::new_fifo();
        let injector = Injector::<JobFn>::new();

        let executed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&executed);
        peer_busy.push(Box::new(move || {
            flag.store(true, Ordering::Release);
        }));

        let stealers = vec![peer_empty.stealer(), peer_busy.stealer()];
        let stolen = find_task(&local, &injector, &stealers);
        assert!(stolen.is_some());
        stolen.unwrap()();
        assert!(executed.load(Ordering::Acquire));
    }

    #[test]
    fn job_system_clean_shutdown_and_no_lost_wakeups() {
        let jobs = JobSystem::new(JobPoolConfig {
            perf_threads: 2,
            background_threads: 2,
            inline_threshold: 64,
        });

        for lane in [TaskPriority::PerfBarrier, TaskPriority::BackgroundAsync] {
            for _ in 0..100 {
                let done = Arc::new(AtomicBool::new(false));
                let flag = Arc::clone(&done);
                jobs.spawn(lane, move || {
                    flag.store(true, Ordering::Release);
                });
                while !done.load(Ordering::Acquire) {
                    std::thread::yield_now();
                }
            }
        }

        drop(jobs);

        let idle = JobSystem::new(JobPoolConfig {
            perf_threads: 2,
            background_threads: 2,
            inline_threshold: 64,
        });
        std::thread::sleep(std::time::Duration::from_millis(5));
        drop(idle);
    }
}

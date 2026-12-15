use crossbeam_deque::{Injector, Steal, Stealer, Worker};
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

struct PoolShared {
    perf_injector: Injector<JobFn>,
    bg_injector: Injector<JobFn>,
    shutdown: AtomicBool,
    wake_lock: Mutex<()>,
    wake_cv: Condvar,
}

pub struct JobSystem {
    shared: Arc<PoolShared>,
    handles: Vec<JoinHandle<()>>,
    inline_threshold: usize,
    perf_threads: usize,
}

impl JobSystem {
    pub fn new(config: JobPoolConfig) -> Self {
        let shared = Arc::new(PoolShared {
            perf_injector: Injector::new(),
            bg_injector: Injector::new(),
            shutdown: AtomicBool::new(false),
            wake_lock: Mutex::new(()),
            wake_cv: Condvar::new(),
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
                .spawn(move || worker_loop(worker, &s.perf_injector, &stealers, &s))
                .expect("failed to spawn perf worker thread");
            handles.push(handle);
        }

        for (idx, worker) in bg_workers.into_iter().enumerate() {
            let s = Arc::clone(&shared);
            let stealers = bg_stealers.clone();
            let handle = thread::Builder::new()
                .name(format!("bbe-bg-{idx}"))
                .spawn(move || worker_loop(worker, &s.bg_injector, &stealers, &s))
                .expect("failed to spawn background worker thread");
            handles.push(handle);
        }

        Self {
            shared,
            handles,
            inline_threshold: config.inline_threshold,
            perf_threads: config.perf_threads,
        }
    }

    pub fn spawn(&self, priority: TaskPriority, job: impl FnOnce() + Send + 'static) {
        let boxed: JobFn = Box::new(job);
        match priority {
            TaskPriority::PerfBarrier => self.shared.perf_injector.push(boxed),
            TaskPriority::BackgroundAsync => self.shared.bg_injector.push(boxed),
        }
        self.shared.wake_cv.notify_one();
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
        let remaining = AtomicUsize::new(workers);
        let f_ref = &f;

        std::thread::scope(|scope| {
            for w in 0..workers {
                let start = w * chunk;
                let end = (start + chunk).min(count);
                let rem = &remaining;
                scope.spawn(move || {
                    for i in start..end {
                        f_ref(i);
                    }
                    rem.fetch_sub(1, Ordering::Release);
                });
            }
        });
        debug_assert_eq!(remaining.load(Ordering::Acquire), 0);
    }

    pub fn perf_thread_count(&self) -> usize {
        self.perf_threads
    }
}

impl Drop for JobSystem {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        self.shared.wake_cv.notify_all();
        for handle in self.handles.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(
    local: Worker<JobFn>,
    injector: &Injector<JobFn>,
    stealers: &[Stealer<JobFn>],
    shared: &PoolShared,
) {
    loop {
        if let Some(job) = find_task(&local, injector, stealers) {
            job();
            continue;
        }
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        let guard = shared.wake_lock.lock().unwrap();
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        let _ = shared.wake_cv.wait_timeout(guard, std::time::Duration::from_millis(2));
    }
}

fn find_task(
    local: &Worker<JobFn>,
    injector: &Injector<JobFn>,
    stealers: &[Stealer<JobFn>],
) -> Option<JobFn> {
    local.pop().or_else(|| {
        std::iter::repeat_with(|| {
            injector.steal_batch_and_pop(local).or_else(|| {
                stealers
                    .iter()
                    .map(|s| s.steal())
                    .find(|res| !res.is_retry())
                    .unwrap_or(Steal::Empty)
            })
        })
        .find(|s| !s.is_retry())
        .and_then(|s| s.success())
    })
}

#[cfg(test)]
mod tests {
    use super::{JobPoolConfig, JobSystem, TaskPriority};
    use std::sync::atomic::{AtomicUsize, Ordering};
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
}

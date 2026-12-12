use super::{
    plan::{HostEnvelope, ReactorChoice},
    *,
};

/// How long an idle worker spins before it parks. Sized to catch immediate
/// intra-process cross-Unit handoffs (~0.3–1.5 us) while avoiding excessive
/// SMT PAUSE burn on idle hyperthread siblings.
pub(super) const IDLE_SPIN_NS: u64 = 2_000;
static NEXT_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(super) struct Installation;

impl Drop for Installation {
    #[expect(clippy::unwrap_used, reason = "a live pool is taken once")]
    fn drop(&mut self) {
        crate::unit::disable_pool();
        LIVE.store(0, Ordering::SeqCst);
        let pool = POOL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .unwrap();
        pool.pollers.unpublish();
        NEXT_GENERATION.store(pool.units.next_generation(), Ordering::Release);
    }
}

/// Environment variable overriding the default untied worker count when no
/// compiled `build.workers` count is set.
pub const UNTIED_WORKERS_ENV: &str = "HIRSEL_UNTIED";

/// Default upper bound on untied worker threads for dev-mode processes and
/// single-purpose platform/fleet helper services when `HIRSEL_UNTIED` is unset.
pub const HELPER_DEFAULT_MAX_WORKERS: usize = 4;

/// Parse a positive worker count from an `HIRSEL_UNTIED` environment value.
pub fn parse_untied_workers(value: Option<&std::ffi::OsStr>) -> Option<usize> {
    let workers = value?.to_str()?.trim().parse::<usize>().ok()?;
    (workers > 0).then_some(workers)
}

/// Read an explicit positive worker count from `HIRSEL_UNTIED`, if set.
pub fn env_untied_workers() -> Option<usize> {
    parse_untied_workers(std::env::var_os(UNTIED_WORKERS_ENV).as_deref())
}

/// Pure helper for [`resolve_workers`]: honors an explicit compiled
/// `build.workers` count first, then an explicit positive `HIRSEL_UNTIED`
/// override, and otherwise derives `max(1, allowed_cpus - pinned_lanes)`.
pub fn resolve_workers_with(
    configured: u64,
    pinned_lanes: usize,
    env_override: Option<usize>,
    allowed_cpus: usize,
) -> usize {
    if configured != 0 {
        usize::try_from(configured).unwrap_or(usize::MAX)
    } else if let Some(workers) = env_override.filter(|&w| w > 0) {
        workers
    } else {
        allowed_cpus.saturating_sub(pinned_lanes).max(1)
    }
}

/// Default bounded worker count for a dev-mode or single-purpose helper
/// process when `HIRSEL_UNTIED` is unset: `min(allowed_cpus, cap).max(1)`.
pub fn capped_default_workers(cap: usize, allowed_cpus: usize) -> usize {
    allowed_cpus.min(cap).max(1)
}

/// Resolve the worker pool count: an explicit `build.workers` count is used
/// as given; otherwise an explicit positive `HIRSEL_UNTIED` override is used;
/// otherwise zero (omitted) derives `max(1, C - P)` from the CPUs this
/// process may run on when it starts and its `P` pinned foreign lanes.
pub fn resolve_workers(configured: u64, pinned_lanes: usize) -> usize {
    resolve_workers_with(
        configured,
        pinned_lanes,
        env_untied_workers(),
        crate::host::sys::allowed_cpu_count(),
    )
}

/// Run `run` as `k` root units (a program has one; the reference bench two) on
/// `w` workers; the worst status wins.
pub fn launch(
    k: usize,
    w: usize,
    root_limit: u64,
    stderr_fd: i32,
    run: &(dyn Fn() -> u8 + Sync),
) -> u8 {
    match try_launch(k, w, root_limit, run) {
        Ok(status) => status,
        Err(error) => {
            crate::process::diagnostic(stderr_fd, format!("not started: {error}\n").as_bytes());
            crate::process::NOT_STARTED
        }
    }
}

// Serialize startup, foreign reservations, and retirement of the current pool.
pub(super) fn reserve_pool() -> Result<std::sync::MutexGuard<'static, ()>, String> {
    static START: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let reservation = START
        .try_lock()
        .map_err(|_| "untied pool already starting or installed")?;
    if installed_pool().is_some() {
        return Err("untied pool already installed".into());
    }
    Ok(reservation)
}

pub(super) fn try_launch(
    k: usize,
    w: usize,
    root_limit: u64,
    run: &(dyn Fn() -> u8 + Sync),
) -> Result<u8, String> {
    if k == 0 {
        return Err("program launch requires a root Unit".into());
    }
    let _reservation = reserve_pool()?;
    let (plan, pollers) = prepare_pool(k, w, root_limit, None)?;
    launch_with_initial_lane(plan, pollers, None, run, IDLE_SPIN_NS, None)
}

pub fn launch_foreign(
    configured_workers: u64,
    dedicated: DedicatedConfig,
    placement: Option<CorePlan>,
    root_limit: u64,
    stderr_fd: i32,
    foreign: &crate::foreign::Plan<'_>,
    run: impl Fn(&crate::foreign::Run) -> u8 + Sync,
) -> u8 {
    let launch = || {
        let _reservation = reserve_pool()?;
        let (layout, core_plan) =
            resolve_worker_layout(configured_workers, foreign.pinned, dedicated, placement)?;
        let (plan, pollers) = dedicated::prepare_pool_with_dedicated(
            1,
            layout.pool,
            layout.shards,
            root_limit,
            Some(foreign),
        )?;
        let foreign = Arc::new(
            foreign
                .start_reserved()
                .map_err(|e| format!("foreign helpers: {e}"))?,
        );
        let root = || {
            // Root cleanup joins its descendants, including spawned units,
            // and releases the remaining native handles before returning.
            let status = run(&foreign);
            foreign.close_initial();
            status
        };
        let placement = (layout.shards != 0).then_some((core_plan, dedicated.spin_us));
        launch_with_initial_lane(
            plan,
            pollers,
            placement,
            &root,
            IDLE_SPIN_NS,
            Some(&foreign),
        )
    };
    match launch() {
        Ok(status) => status,
        Err(error) => {
            crate::process::diagnostic(stderr_fd, format!("not started: {error}\n").as_bytes());
            crate::process::NOT_STARTED
        }
    }
}

fn prepare_pool(
    k: usize,
    w: usize,
    root_limit: u64,
    foreign: Option<&crate::foreign::Plan<'_>>,
) -> Result<(UntiedPlan, Arc<hirsel_rt_reactor::SlotPollers>), String> {
    super::dedicated::prepare_pool_with_dedicated(k, w, 0, root_limit, foreign)
}

pub fn launch_planned(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    run: &(dyn Fn() -> u8 + Sync),
    spin_ns: u64,
) -> Result<u8, String> {
    let _reservation = reserve_pool()?;
    launch_with_initial_lane(plan, pollers, None, run, spin_ns, None)
}

pub(super) fn launch_with_initial_lane(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    dedicated: Option<(CorePlan, u32)>,
    run: &(dyn Fn() -> u8 + Sync),
    spin_ns: u64,
    foreign: Option<&Arc<crate::foreign::Run>>,
) -> Result<u8, String> {
    // SAFETY: launch_executions joins the workers before these roots go out of scope.
    let run: &'static (dyn Fn() -> u8 + Sync) = unsafe { std::mem::transmute(run) };
    let mut execution = crate::run_stop::Execution::for_units(run);
    if let Some(foreign) = foreign {
        let foreign = Arc::clone(foreign);
        execution.bind_lane_wake(move || foreign.close_lanes());
    }
    let roots = vec![&execution; plan.initial_units];
    with_workers(plan, pollers, dedicated, &roots, spin_ns, || {
        if let Some(foreign) = foreign {
            foreign.serve_initial();
        }
    })?;
    if let Some(stop) = execution.stop() {
        crate::process::uncontained_stop(stop);
    }
    Ok(execution.worst.load(Ordering::Relaxed))
}

pub fn launch_executions(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    roots: &[&crate::run_stop::Execution],
    spin_ns: u64,
) -> Result<(), String> {
    let _reservation = reserve_pool()?;
    with_workers(plan, pollers, None, roots, spin_ns, || ())
}

pub(super) struct SlotIo {
    pub(super) poller: Arc<hirsel_rt_reactor::Poller>,
    pub(super) handle: hirsel_rt_reactor::ready::Handle,
    pub(super) waker: Option<hirsel_rt_reactor::ready::Waker>,
}

impl Slot {
    pub(super) fn new(poller: Option<Arc<hirsel_rt_reactor::Poller>>) -> Self {
        let io = OnceLock::new();
        if let Some(poller) = poller {
            let _ = io.set(SlotIo {
                handle: poller.handle(),
                waker: poller.waker(),
                poller,
            });
        }
        Slot {
            io,
            timers: Mutex::new(Deadlines::default()),
            next_timer: AtomicU64::new(u64::MAX),
            last_poll: AtomicU64::new(0),
        }
    }

    pub(super) fn init_poller(&self, poller: Arc<hirsel_rt_reactor::Poller>) {
        let _ = self.io.set(SlotIo {
            handle: poller.handle(),
            waker: poller.waker(),
            poller,
        });
    }

    #[expect(
        clippy::expect_used,
        reason = "a live worker slot initializes its poller before running or parking"
    )]
    pub(super) fn io(&self) -> &SlotIo {
        self.io.get().expect("worker slot poller initialized")
    }

    pub(super) fn poller(&self) -> &Arc<hirsel_rt_reactor::Poller> {
        &self.io().poller
    }
}

struct SpawnState {
    next: usize,
    closing: bool,
    handles: Vec<std::thread::JoinHandle<()>>,
}

/// Manages lazy worker spawn (`1..w`) and clean join of only spawned workers.
pub(super) struct WorkerSpawner {
    active: std::sync::atomic::AtomicUsize,
    state: std::sync::Mutex<SpawnState>,
}

impl WorkerSpawner {
    fn external(w: usize) -> Self {
        Self {
            active: std::sync::atomic::AtomicUsize::new(w),
            state: std::sync::Mutex::new(SpawnState {
                next: w,
                closing: true,
                handles: Vec::new(),
            }),
        }
    }

    fn lazy(w: usize) -> Self {
        let initial = w.min(1);
        Self {
            active: std::sync::atomic::AtomicUsize::new(initial),
            state: std::sync::Mutex::new(SpawnState {
                next: initial,
                closing: false,
                handles: Vec::new(),
            }),
        }
    }

    pub(super) fn live_count(&self) -> usize {
        self.active.load(Ordering::SeqCst)
    }

    pub(super) fn has_unspawned(&self, target: usize) -> bool {
        self.active.load(Ordering::Acquire) < target
    }

    fn push_initial(&self, handle: std::thread::JoinHandle<()>) {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .handles
            .push(handle);
    }

    /// Lazily spawn the next worker (`1..p.w`) when queued work exceeds active
    /// searchers and no idle worker was available to wake.
    pub(super) fn maybe_spawn(&self, p: &Pool, reserved: usize) -> bool {
        let Some(pool_arc) = installed_pool().filter(|installed| ptr::eq(&**installed, p)) else {
            return false;
        };
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if state.closing
            || state.next >= p.w
            || p.stop.load(Ordering::SeqCst)
            || crate::run_stop::is_ended()
        {
            return false;
        }
        let s = p.searching.load(Ordering::SeqCst) + reserved;
        if p.work.queued(Ordering::SeqCst) <= s {
            return false;
        }
        let ix = state.next;
        self.active.fetch_add(1, Ordering::SeqCst);
        p.searching.fetch_add(1, Ordering::SeqCst);
        match std::thread::Builder::new()
            .name(format!("hirsel-w{ix}"))
            .stack_size(p.plan.worker_stack_bytes)
            .spawn(move || lazy_worker_main(pool_arc, ix))
        {
            Ok(handle) => {
                state.next = ix + 1;
                state.handles.push(handle);
                true
            }
            Err(_) => {
                p.searching.fetch_sub(1, Ordering::SeqCst);
                self.active.fetch_sub(1, Ordering::SeqCst);
                false
            }
        }
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "join every spawned worker before resuming the first worker panic"
    )]
    fn join_all_returning(&self) -> Option<Box<dyn std::any::Any + Send>> {
        let mut panic: Option<Box<dyn std::any::Any + Send>> = None;
        loop {
            let handles = {
                let mut state = self
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if state.handles.is_empty() {
                    state.closing = true;
                    break;
                }
                std::mem::take(&mut state.handles)
            };
            for handle in handles {
                if let Err(err) = handle.join()
                    && panic.is_none()
                {
                    panic = Some(err);
                }
            }
        }
        panic
    }
}

impl Pool {
    /// Number of worker threads currently spawned in this pool (`1..=w`).
    pub fn spawned_workers(&self) -> usize {
        self.workers.live_count()
    }
}

fn abort_lazy_worker(p: &Pool) {
    p.workers.active.fetch_sub(1, Ordering::SeqCst);
    p.searching.fetch_sub(1, Ordering::SeqCst);
    if p.work.queued(Ordering::SeqCst) > 0 {
        notify_worker(p, 0, None);
    }
}

fn lazy_worker_main(p: Arc<Pool>, ix: usize) {
    let Ok(alternate) = crate::fiber::Alternate::install() else {
        abort_lazy_worker(&p);
        return;
    };
    if let Some(pool_cpus) = p.dedicated_pool_cpus()
        && crate::host::sys::pin_current_thread_to_cpus(pool_cpus).is_err()
    {
        abort_lazy_worker(&p);
        return;
    }
    let Ok(poller) = p.pollers.get_or_init(ix) else {
        abort_lazy_worker(&p);
        return;
    };
    p.slots[ix].init_poller(poller);
    p.memory.ensure_spare(ix);
    worker_main_with(&p, ix, true);
    drop(alternate);
}

struct JoinWorkers<'a>(&'a Pool);

impl Drop for JoinWorkers<'_> {
    fn drop(&mut self) {
        let worker_panic = self.0.workers.join_all_returning();
        let shard_panic = self.0.dedicated.join_all();
        if let Some(err) = worker_panic.or(shard_panic)
            && !std::thread::panicking()
        {
            std::panic::resume_unwind(err);
        }
    }
}

fn with_workers<R>(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    dedicated: Option<(CorePlan, u32)>,
    roots: &[&crate::run_stop::Execution],
    spin_ns: u64,
    body: impl FnOnce() -> R,
) -> Result<R, String> {
    crate::fiber::arm_embedded().map_err(|e| crate::run_stop::Stop::from(e).name().to_owned())?;
    let (k, w) = (plan.initial_units, plan.workers);
    assert_eq!(roots.len(), k);
    if w == 0 {
        return Err("workers (0 requested): at least one worker required".into());
    }
    install_pool(new_pool_with_dedicated(
        plan, pollers, dedicated, spin_ns, true,
    )?)?;
    let _installation = Installation;
    LIVE.store(k, Ordering::SeqCst);
    let p = pool();
    let memory_cpus = p.dedicated_pool_cpus().map(<[usize]>::to_vec);
    let memory_thread = p
        .memory
        .start_with_cpus(p.plan.memory_stack_bytes, memory_cpus)
        .map_err(|error| format!("untied memory thread: {error}"))?;
    let output = {
        let _join = JoinWorkers(&p);
        start_initial_workers(&p, || {
            // SAFETY: worker 0, any dedicated shards, and the memory thread have started.
            unsafe { crate::unit::enable_pool() };
            if crate::wake_phases::enabled() {
                crate::wake_phases::record_phase(None, "pool_adopted");
            }
            for (i, execution) in roots.iter().enumerate() {
                create_unit(i as u32, execution);
            }
        })
        .map(|()| body())
    }
    .map_err(|error| format!("workers ({w} requested): {error}"))?;
    p.helpers.shutdown();
    drop(memory_thread);
    // Every recording block is in its file before the run reports.
    #[cfg(feature = "record")]
    crate::recording::flush();
    if xstats_enabled() {
        report::print(&p);
    }
    if crate::wake_phases::enabled() {
        crate::wake_phases::flush_all();
    }
    Ok(output)
}

pub(super) type StartGate = (std::sync::Mutex<Option<bool>>, std::sync::Condvar);

/// Release waiting startup worker(s), to work only if the start succeeded.
struct Release<'a>(&'a StartGate, bool);

impl Drop for Release<'_> {
    fn drop(&mut self) {
        let (ready, changed) = self.0;
        *ready
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(self.1);
        changed.notify_all();
    }
}

pub(super) fn wait_start_gate(gate: &StartGate) -> bool {
    let (ready, changed) = gate;
    changed
        .wait_while(
            ready
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            |go| go.is_none(),
        )
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .unwrap_or(false)
}

/// Start worker `0` and any eager dedicated shards (`D > 0`) synchronously and
/// hold all of them on `StartGate` until every fallible setup step succeeds and
/// `adopt` finishes. Workers `1..w` spawn lazily on demand; when `D == 0` zero
/// shard threads or affinity calls run.
fn start_initial_workers(p: &Arc<Pool>, adopt: impl FnOnce()) -> Result<(), String> {
    let start: Arc<StartGate> = Arc::new((std::sync::Mutex::new(None), std::sync::Condvar::new()));
    let mut release = Release(&start, false);
    let (started, reported) = std::sync::mpsc::channel();

    // 1. Spawn general worker 0.
    {
        let worker_pool = Arc::clone(p);
        let worker_start = Arc::clone(&start);
        let started = started.clone();
        let handle = std::thread::Builder::new()
            .name("hirsel-w0".into())
            .stack_size(p.plan.worker_stack_bytes)
            .spawn(move || {
                let prepared = (|| -> Result<crate::fiber::Alternate, String> {
                    let alternate =
                        crate::fiber::Alternate::install().map_err(|s| s.name().to_owned())?;
                    if let Some(pool_cpus) = worker_pool.dedicated_pool_cpus() {
                        crate::host::sys::pin_current_thread_to_cpus(pool_cpus)?;
                    }
                    Ok(alternate)
                })();
                let _ = started.send(prepared.as_ref().map(|_| ()).map_err(Clone::clone));
                drop(started);
                if wait_start_gate(&worker_start)
                    && let Ok(alternate) = prepared
                {
                    worker_main_with(&worker_pool, 0, true);
                    drop(alternate);
                }
            })
            .map_err(|error| error.to_string())?;
        p.workers.push_initial(handle);
    }

    // 2. When `D > 0`, eagerly start all `D` dedicated shards.
    let shards = super::dedicated::spawn_dedicated_shards(p, &start, &started)?;

    drop(started);
    let expected = 1 + shards;
    let mut received = 0usize;
    for report in reported {
        report?;
        received += 1;
    }
    if received != expected {
        return Err(format!(
            "{} of {expected} workers stopped before starting",
            expected - received
        ));
    }
    // Count worker 0 as searching before `adopt` queues initial roots so a
    // single-root launch does not eagerly spawn worker 1.
    p.searching.fetch_add(1, Ordering::SeqCst);
    adopt();
    release.1 = true;
    Ok(())
}

/// Spawn `w` workers in `scope`. Each runs `prepare` and reports; `adopt`
/// runs only once all `w` reported success, and no worker runs `work` before
/// `adopt` returns. A worker that fails or panics before it reports fails the
/// start, and every worker is released on every exit path.
#[cfg(test)]
fn start_workers<'scope, P>(
    scope: &'scope std::thread::Scope<'scope, '_>,
    w: usize,
    stack_bytes: usize,
    prepare: impl Fn() -> Result<P, String> + Send + Copy + 'scope,
    work: impl Fn(usize, P) + Send + Copy + 'scope,
    start: &'scope StartGate,
    adopt: impl FnOnce(),
) -> Result<(), String> {
    let mut release = Release(start, false);
    let (ready, changed) = start;
    let (started, workers) = std::sync::mpsc::channel();
    for ix in 0..w {
        let started = started.clone();
        std::thread::Builder::new()
            .name(format!("hirsel-w{ix}"))
            .stack_size(stack_bytes)
            .spawn_scoped(scope, move || {
                let prepared = prepare();
                let _ = started.send(prepared.as_ref().map(|_| ()).map_err(Clone::clone));
                // A worker holds its sender only until it reports, so a peer
                // that dies first ends the count short instead of hanging it.
                drop(started);
                let go = changed
                    .wait_while(
                        ready
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner),
                        |go| go.is_none(),
                    )
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .unwrap_or(false);
                // A released start succeeded only once every worker prepared.
                if go && let Ok(prepared) = prepared {
                    work(ix, prepared);
                }
            })
            .map_err(|error| error.to_string())?;
    }
    drop(started);
    let mut received = 0;
    for report in workers {
        report?;
        received += 1;
    }
    if received != w {
        return Err(format!(
            "{} of {w} workers stopped before starting",
            w - received
        ));
    }
    // Start no program work until every worker exists.
    adopt();
    release.1 = true;
    Ok(())
}

/// An independently supervised pack host owns one untied pool for its lifetime.
/// No host capability is installed in the guest import table.
pub struct HostPool {
    _private: (),
}

impl HostPool {
    pub fn scope<R>(
        workers: usize,
        root_limit: u64,
        serve: impl FnOnce(&Self) -> R,
    ) -> Result<R, String> {
        let _reservation = reserve_pool()?;
        let (plan, pollers) = prepare_pool(0, workers, root_limit, None)?;
        Self::serve(plan, pollers, serve)
    }

    pub fn embedded<R>(
        root_limit: u64,
        foreign: Option<&crate::foreign::Plan<'_>>,
        serve: impl FnOnce(&Self, Option<Arc<crate::foreign::Run>>) -> R,
    ) -> Result<R, String> {
        let _reservation = reserve_pool()?;
        hirsel_rt_reactor::set_embedded_diagnostics();
        let host = HostEnvelope::observe().map_err(|e| e.to_string())?;
        let reservation = foreign
            .map(|plan| plan.reservation(host))
            .transpose()
            .map_err(|e| format!("foreign helpers: {e}"))?
            .unwrap_or_default();
        let plan = UntiedPlan::with_foreign(
            0,
            1,
            root_limit,
            host,
            ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
            reservation,
        )?;
        let pollers = hirsel_rt_reactor::slot_readiness_pollers(plan.workers, here)
            .map_err(|e| e.to_string())?;
        let native = foreign
            .map(|plan| plan.start_reserved().map(Arc::new))
            .transpose()
            .map_err(|e| format!("foreign helpers: {e}"))?;
        Self::serve(plan, pollers, |pool| serve(pool, native))
    }

    fn serve<R>(
        plan: UntiedPlan,
        pollers: Arc<hirsel_rt_reactor::SlotPollers>,
        serve: impl FnOnce(&Self) -> R,
    ) -> Result<R, String> {
        with_workers(plan, pollers, None, &[], IDLE_SPIN_NS, || {
            pool().units.open_admission();
            let host = Self { _private: () };
            serve(&host)
        })
    }
}

impl Drop for HostPool {
    fn drop(&mut self) {
        pool().units.close_admission();
    }
}

#[cfg(feature = "sim-world")]
pub(super) fn new_pool(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    spin_ns: u64,
) -> Result<Pool, String> {
    new_pool_with_dedicated(plan, pollers, None, spin_ns, false)
}

pub(super) fn new_pool_with_dedicated(
    plan: UntiedPlan,
    pollers: Arc<hirsel_rt_reactor::SlotPollers>,
    dedicated: Option<(CorePlan, u32)>,
    spin_ns: u64,
    lazy_workers: bool,
) -> Result<Pool, String> {
    let w = plan.workers;
    let total_slots = plan.total_slots();
    let generation =
        u32::try_from(NEXT_GENERATION.load(Ordering::Acquire)).map_err(|_| "UnitIdSpace")?;
    let slots = (0..pollers.len())
        .map(|ix| Slot::new(pollers.get(ix).cloned()))
        .collect();
    let workers = if lazy_workers {
        WorkerSpawner::lazy(w)
    } else {
        WorkerSpawner::external(w)
    };
    let dedicated_table = super::dedicated::build_dedicated_table(&plan, dedicated)?;
    Ok(Pool {
        w,
        work: WorkQueues::new(w),
        dedicated: dedicated_table,
        plan,
        units: UnitDirectory::new(
            plan.initial_units,
            plan.max_units,
            plan.logical_units_hint,
            generation,
        ),
        helpers: Helpers::default(),
        memory: Arc::new(Memory::try_new(plan).map_err(|s| s.name().to_owned())?),
        searching: CachePadded(AtomicUsize::new(0)),
        idle: Mutex::new(Vec::with_capacity(total_slots)),
        nsleep: CachePadded(AtomicUsize::new(0)),
        handed: (0..total_slots).map(|_| AtomicBool::new(false)).collect(),
        workers,
        slots,
        pollers,
        net_used: AtomicBool::new(false),
        stop: AtomicBool::new(false),
        spin_ns,
    })
}

pub(super) fn pool_done(p: &Pool) -> bool {
    crate::run_stop::is_ended()
        || (p.stop.load(Ordering::SeqCst) && p.work.queued(Ordering::SeqCst) == 0)
}

#[inline(always)]
fn idle_search(p: &Pool, ix: usize) -> Option<UnitPointer<Unit>> {
    // Poll ready slot completions once before spinning so an already-posted
    // CQE is claimed immediately without burning PAUSE iterations.
    check_slot(p, ix);
    if p.work.queued(Ordering::Relaxed) > 0
        && let Some(u) = find(p, ix)
    {
        return Some(u);
    }
    let t0 = now();
    let mut i = 0u32;
    loop {
        if p.work.queued(Ordering::Relaxed) > 0
            && let Some(u) = find(p, ix)
        {
            return Some(u);
        }
        i = i.wrapping_add(1);
        if i & 15 == 0 {
            if now() - t0 > p.spin_ns
                || p.stop.load(Ordering::Relaxed)
                || crate::run_stop::is_ended()
            {
                return None;
            }
            if i & 63 == 0 {
                check_slot(p, ix);
            }
        }
        std::hint::spin_loop();
    }
}

pub(super) struct ClearPoolTls;
impl Drop for ClearPoolTls {
    fn drop(&mut self) {
        crate::worker_tls::set_pool_here(std::ptr::null());
    }
}

/// Run slot `ix` on this thread until the pool stops.
fn run_slot(p: &Pool, ix: usize, initially_handed: bool) {
    crate::worker_tls::set_worker_ix_here(ix);
    crate::worker_tls::set_pool_here(std::ptr::from_ref(p).cast());
    let _clear_pool = ClearPoolTls;
    let mut host: *mut u8 = std::ptr::null_mut();
    // A wake or lazy spawn handed this worker the search role (already counted).
    let mut handed = initially_handed;
    let mut arena_warmed = false;
    let mut collect = super::poll::WorkerCollect::new();
    loop {
        if !crate::run_stop::is_ended()
            && let Some(u) = find(p, ix)
        {
            if std::mem::take(&mut handed) {
                p.searching.fetch_sub(1, Ordering::SeqCst);
            }
            // SAFETY: a dequeued unit.
            unsafe { run_unit(p, ix, u, &mut host) };
            collect.on_turn();
            continue;
        }
        if pool_done(p) {
            if handed {
                p.searching.fetch_sub(1, Ordering::SeqCst);
            }
            break;
        }
        // Release any handed search slot once nothing is immediately runnable:
        // at most one worker stays in `idle_search` while the pool is idle.
        if std::mem::take(&mut handed) {
            p.searching.fetch_sub(1, Ordering::SeqCst);
        }
        // Warm this worker's glibc arena once when it first goes idle so
        // steady-state wakes make no mapping calls, without paying 1 MiB
        // arena churn before `main()` or on short-lived single-turn CLIs.
        if !arena_warmed {
            arena_warmed = true;
            memory::warm_arena();
        }
        let got = if p.spin_ns > 0
            && p.searching
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            let got = idle_search(p, ix);
            p.searching.fetch_sub(1, Ordering::SeqCst);
            got
        } else {
            None
        };
        if let Some(u) = got {
            // SAFETY: a dequeued unit.
            unsafe { run_unit(p, ix, u, &mut host) };
            collect.on_turn();
            continue;
        }
        if pool_done(p) {
            break;
        }
        crate::code::worker_park();
        handed = park_slot(p, ix, &mut collect);
    }
}

#[cfg(feature = "unit-check")]
pub(super) fn worker_main(p: &Pool, ix: usize) {
    worker_main_with(p, ix, false);
}

fn worker_main_with(p: &Pool, ix: usize, initially_handed: bool) {
    #[cfg(feature = "prof")]
    let _worker_profile = crate::prof::Worker::enter();
    run_slot(p, ix, initially_handed);
    if p.slots[ix].poller().drain_files().is_err() {
        std::process::abort();
    }
    report::flush_worker();
    #[cfg(feature = "testing")]
    observe::flush();
}

#[cfg(test)]
#[allow(clippy::panic, reason = "a test fails by panicking")]
mod tests {
    use super::{
        HELPER_DEFAULT_MAX_WORKERS, StartGate, capped_default_workers, parse_untied_workers,
        resolve_workers_with, start_workers,
    };
    use std::ffi::OsStr;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    #[test]
    fn parse_untied_workers_accepts_only_positive_integers() {
        assert_eq!(parse_untied_workers(None), None);
        for invalid in ["", "   ", "0", "-1", "abc", "4x"] {
            assert_eq!(parse_untied_workers(Some(OsStr::new(invalid))), None);
        }
        assert_eq!(parse_untied_workers(Some(OsStr::new("1"))), Some(1));
        assert_eq!(parse_untied_workers(Some(OsStr::new(" 4 "))), Some(4));
        assert_eq!(parse_untied_workers(Some(OsStr::new("32"))), Some(32));
    }

    #[test]
    fn resolve_workers_honors_configured_and_env_override_and_full_default() {
        // Explicit compiled build.workers always wins.
        assert_eq!(resolve_workers_with(8, 0, None, 32), 8);
        assert_eq!(resolve_workers_with(8, 3, Some(2), 32), 8);
        // Explicit HIRSEL_UNTIED overrides default allowed_cpus (both smaller and larger).
        assert_eq!(resolve_workers_with(0, 0, Some(4), 32), 4);
        assert_eq!(resolve_workers_with(0, 2, Some(16), 32), 16);
        assert_eq!(resolve_workers_with(0, 0, Some(12), 4), 12);
        // Zero override is ignored and falls back to full allowed_cpus - pinned_lanes.
        assert_eq!(resolve_workers_with(0, 0, Some(0), 32), 32);
        // Unthrottled production default uses full allowed_cpus.
        assert_eq!(resolve_workers_with(0, 0, None, 32), 32);
        assert_eq!(resolve_workers_with(0, 4, None, 32), 28);
        assert_eq!(resolve_workers_with(0, 8, None, 4), 1);
    }

    #[test]
    fn capped_default_workers_bounds_wide_hosts_without_inflating_small_hosts() {
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 32), 4);
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 16), 4);
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 4), 4);
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 2), 2);
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 1), 1);
        assert_eq!(capped_default_workers(HELPER_DEFAULT_MAX_WORKERS, 0), 1);
        assert_eq!(capped_default_workers(0, 32), 1);
    }

    /// A worker that panics before it reports fails the start: the
    /// coordinator neither waits forever on the survivors (`w >= 2`) nor
    /// adopts a pool short of workers (`w == 1`), and no worker runs.
    #[test]
    fn a_worker_panicking_before_it_reports_fails_the_start() {
        for w in [2, 4, 1] {
            let (done, outcome) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let (prepared, adopted, worked) = (
                    AtomicUsize::new(0),
                    AtomicBool::new(false),
                    AtomicBool::new(false),
                );
                let start: StartGate = Default::default();
                let started = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    std::thread::scope(|scope| {
                        let prepare = || {
                            if prepared.fetch_add(1, Ordering::SeqCst) == 0 {
                                panic!("worker setup failed");
                            }
                            Ok(())
                        };
                        let work = |_, ()| worked.store(true, Ordering::SeqCst);
                        start_workers(scope, w, 1 << 20, prepare, work, &start, || {
                            adopted.store(true, Ordering::SeqCst)
                        })
                    })
                }));
                let _ = done.send((
                    started.is_ok_and(|result| result.is_ok()),
                    adopted.into_inner(),
                    worked.into_inner(),
                ));
            });
            let outcome = outcome
                .recv_timeout(std::time::Duration::from_secs(60))
                .unwrap_or_else(|_| panic!("start of {w} workers hung"));
            assert_eq!(outcome, (false, false, false), "{w} workers");
        }
    }
}

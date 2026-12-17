use super::*;
use crate::{
    Context,
    extent::reserve_range,
    heap::SLAB,
    host::REFUSE_DISCARD,
    run_stop::{EndReason, Execution, ExecutionScope, Stop},
};

fn claim_slab() -> Slab {
    Slab::claim(0, |count| reserve_range(count, SLAB, 0)).unwrap()
}

#[test]
fn slab_discard_refusal_stops_on_worker_and_off_worker() {
    const MODE: &str = "HIRSEL_TEST_SLAB_DISCARD_REFUSAL";
    const TEST: &str = concat!(
        module_path!(),
        "::slab_discard_refusal_stops_on_worker_and_off_worker"
    );
    if let Ok(mode) = std::env::var(MODE) {
        run_discard_refusal(&mode);
        return;
    }
    let exe = std::env::current_exe().unwrap();
    let test = TEST.split_once("::").unwrap().1;
    for mode in ["worker", "memory thread", "teardown"] {
        let output = std::process::Command::new(&exe)
            .args(["--exact", test, "--test-threads=1"])
            .env(MODE, mode)
            .output()
            .unwrap();
        let (code, stderr) = if mode == "worker" {
            (0, b"".as_slice())
        } else {
            (102, b"run stop: HostMemory\n".as_slice())
        };
        assert_eq!(output.status.code(), Some(code), "{mode}: {output:?}");
        assert_eq!(output.stderr, stderr, "{mode}: {output:?}");
        if mode == "worker" {
            assert!(String::from_utf8_lossy(&output.stdout).contains("1 passed"));
        }
    }
}

fn run_discard_refusal(mode: &str) {
    use super::super::{UntiedPlan, plan};

    let mut plan = UntiedPlan::derive(
        1,
        1,
        64 << 20,
        plan::HostEnvelope::observe().unwrap(),
        plan::ReactorChoice::Readiness(hirsel_rt_reactor::Fallback::Planned),
    )
    .unwrap();
    let slab = claim_slab();
    // Keep a neighbor claimed so release_extent must discard the slab's
    // pages in place instead of unmapping the entire range.
    let _neighbor = claim_slab();
    let start = slab.start().addr().get();
    if mode == "worker" {
        plan.reclaim_slots = 0;
        let mut reclaim = WorkerReclaim {
            memory: Memory::new(plan),
            slab: Some(slab),
        };
        let execution = Execution::contained();
        // SAFETY: the execution lives through the scope and the worker stays on this thread.
        let _scope = unsafe { ExecutionScope::enter(&execution) };
        let mut context = crate::context::new(1 << 20);
        crate::causes::task_start(&mut context).unwrap();
        let mut input = &raw mut reclaim;
        // SAFETY: the context and the copied fixture pointer stay valid through the root.
        let result = unsafe {
            crate::tasks::run_root_contained(
                &raw mut context,
                reclaim_on_worker,
                (&raw mut input).cast(),
                std::ptr::NonNull::dangling().as_ptr(),
                size_of::<*mut WorkerReclaim>(),
                0,
                Default::default(),
            )
        };
        assert_eq!(
            result,
            Err(EndReason::RunStop(Stop::from_static(b"HostMemory")))
        );
        assert!(reclaim.slab.is_none());
        assert_ne!(claim_slab().start().addr().get(), start);
        return;
    }

    let memory = Arc::new(Memory::new(plan));
    memory.release(SLAB, Reclaim::Slab(slab));
    let refuse = move || {
        assert!(crate::worker_fault::current_slot().is_none());
        REFUSE_DISCARD.set(Some(start));
        crate::process::set_stop_fd_here(libc::STDOUT_FILENO);
    };
    if mode == "memory thread" {
        memory.post(refuse);
        drop(memory.start(plan.memory_stack_bytes).unwrap());
    } else {
        refuse();
        drop(memory);
    }
    panic!("off-worker reclaim returned after discard refusal");
}

struct WorkerReclaim {
    memory: Memory,
    slab: Option<Slab>,
}

unsafe extern "C" fn reclaim_on_worker(_: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: the root argument contains the pointer to the pinned test fixture.
    let reclaim = unsafe { &mut **input.cast::<*mut WorkerReclaim>() };
    let slab = reclaim.slab.take().unwrap();
    REFUSE_DISCARD.set(Some(slab.start().addr().get()));
    reclaim.memory.release(SLAB, Reclaim::Slab(slab));
    0
}

#[test]
fn idle_pool_reclaims_late_external_returns() {
    use std::{
        thread,
        time::{Duration, Instant},
    };
    let _lock = super::super::hooks::TEST_POOL_LOCK.lock().unwrap();
    super::super::HostPool::scope(1, 64 << 20, |_| {
        let pool = super::super::pool();
        let wait = |ready: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(2);
            while !ready() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(1));
            }
        };
        let slab = claim_slab();
        let neighbor = claim_slab();
        let start = slab.start().addr().get();
        // SAFETY: this slab is exclusively owned and page aligned.
        unsafe { slab.start().as_ptr().write_bytes(0x55, SLAB) };
        let resident = || unsafe { crate::host::resident_pages(start, SLAB) };
        assert!(resident() > 0);
        wait(&|| pool.nsleep.load(Ordering::SeqCst) == 1);
        thread::sleep(Duration::from_millis(20));
        drop(slab);
        wait(&|| resident() == 0);
        wait(&|| pool.memory.work.lock().unwrap().retired);
        let (tx, rx) = std::sync::mpsc::channel();
        pool.memory.post(move || {
            tx.send(thread::current().name().unwrap().to_owned())
                .unwrap()
        });
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            "hirsel-memory"
        );
        neighbor.dispose().unwrap();
    })
    .unwrap();
}

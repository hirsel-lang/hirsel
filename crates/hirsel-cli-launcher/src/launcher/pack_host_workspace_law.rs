use super::*;

#[test]
fn a_workspace_widen_never_passes_the_class_line_memory() {
    let memory = 64 << 20;
    let root_limit = 40 << 20;
    let Request::Start(mut start) = launch(0, Mode::Serving(1, serve(1, None))) else {
        unreachable!("launch builds a Start")
    };
    start.memory = Some(memory);
    let pool = super::super::pack_host::WorkspacePool::new(
        crate::launcher::pack_host::WorkspaceSettings {
            bytes: 1 << 30,
            reserve: 0,
            hold_ms: 60_000,
        },
    );
    let workspace = SeatWorkspace::admit(&pool, &start, root_limit, true)
        .unwrap()
        .1
        .unwrap();
    let room = memory - root_limit;
    assert_eq!(workspace.lend(room + 1), Err(room));
    assert_eq!(workspace.lend(room - 4096), Ok(memory));
    assert_eq!(workspace.lend(4097), Err(4096));
    assert_eq!(workspace.lend(4096), Ok(memory));
    assert_eq!(workspace.lend(1), Err(0));
    workspace.repay(8192);
    assert_eq!(workspace.lend(8193), Err(8192));
    assert_eq!(workspace.lend(8192), Ok(memory));
}

#[test]
fn the_workspace_pool_funds_phases_and_keeps_its_reserve_for_stopping_closes() {
    use std::time::{Duration, Instant};
    let mib = 1 << 20;
    let pool = WorkspacePool::new(crate::launcher::pack_host::WorkspaceSettings {
        bytes: 16 * mib,
        reserve: 4 * mib,
        hold_ms: 1_000,
    });
    let Request::Start(start) = launch(0, Mode::Serving(1, serve(1, None))) else {
        unreachable!("launch builds a Start")
    };
    let mut second = start.clone();
    second.mode = Mode::Serving(2, serve(1, None));
    let (a, b) = (
        SeatWorkspace::admit(&pool, &start, 0, true)
            .unwrap()
            .1
            .unwrap(),
        SeatWorkspace::admit(&pool, &second, 0, true)
            .unwrap()
            .1
            .unwrap(),
    );
    assert_eq!(a.lend(12 * mib), Ok(u64::MAX));
    assert_eq!(b.lend(1), Err(0), "a claim on an empty pool takes nothing");
    b.hold().close();
    assert_eq!(b.lend(4 * mib + 1), Err(4 * mib));
    assert_eq!(b.lend(4 * mib), Ok(u64::MAX));
    drop(b);
    let c = SeatWorkspace::admit(&pool, &second, 0, true)
        .unwrap()
        .1
        .unwrap();
    assert_eq!(
        c.lend(1),
        Err(0),
        "the reserve stays kept from a Place not stopping"
    );
    a.repay(12 * mib);
    assert_eq!(c.lend(12 * mib), Ok(u64::MAX));
    assert_eq!(c.lend(1), Err(0));

    let hold = Duration::from_secs(1);
    let now = Instant::now();
    assert_eq!(c.hold().overdue(now, hold), None);
    let late = now + hold + Duration::from_millis(1);
    assert_eq!(
        c.hold().overdue(late, hold),
        Some(super::super::pack_host::Overdue::Stop)
    );
    assert_eq!(
        c.hold().overdue(late, hold),
        None,
        "a Place is stopped once"
    );
    let later = late + hold + Duration::from_millis(1);
    assert_eq!(
        c.hold().overdue(later, hold),
        Some(super::super::pack_host::Overdue::Kill)
    );
    assert_eq!(c.hold().overdue(later, hold), None);
    let idle = sibling(&pool);
    assert_eq!(idle.hold().overdue(later + hold * 10, hold), None);
}

#[test]
fn a_phase_need_above_usable_pool_is_refused_before_spending_the_reserve() {
    let mib = 1 << 20;
    let pool = WorkspacePool::new(WorkspaceSettings {
        bytes: 16 * mib,
        reserve: 4 * mib,
        hold_ms: 60_000,
    });
    assert_eq!(pool.usable(), 12 * mib);
    let Request::Start(start) = launch(0, Mode::Serving(1, serve(1, None))) else {
        unreachable!("launch builds a Start")
    };
    let a = SeatWorkspace::admit(&pool, &start, 0, true)
        .unwrap()
        .1
        .unwrap();
    let mut second = start.clone();
    second.mode = Mode::Serving(2, serve(1, None));
    let b = SeatWorkspace::admit(&pool, &second, 0, true)
        .unwrap()
        .1
        .unwrap();
    assert_eq!(a.lend(12 * mib + 1), Err(12 * mib));
    a.hold().close();
    assert_eq!(a.lend(12 * mib + 1), Err(12 * mib));
    assert_eq!(b.lend(12 * mib), Ok(u64::MAX));
}

use super::super::pack_host::{SeatWorkspace, WorkspacePool, WorkspaceSettings};
use hirsel_rt_host::secret::rights::Workspace;
use std::sync::{Arc, Barrier};

const ROOT: u64 = 134_217_728;
const CLASS: u64 = 268_435_456;
const PHASE: u64 = 35_932_060;

fn pool() -> Arc<WorkspacePool> {
    WorkspacePool::new(WorkspaceSettings {
        bytes: 67_108_864,
        reserve: 16_777_216,
        hold_ms: 1_000,
    })
}

fn bounded(gen_id: u64) -> Launch {
    let Request::Start(mut start) = launch(0, Mode::Serving(gen_id, serve(1, None))) else {
        unreachable!("launch builds a Start")
    };
    start.memory = Some(CLASS);
    start
}

fn start(pool: &Arc<WorkspacePool>, launch: &Launch) -> Result<SeatWorkspace, u64> {
    Ok(SeatWorkspace::admit(pool, launch, ROOT, true)?.1.unwrap())
}

fn sibling(pool: &Arc<WorkspacePool>) -> SeatWorkspace {
    let mut launch = bounded(1);
    launch.group.name = "sibling".into();
    start(pool, &launch).unwrap()
}

#[test]
fn two_roots_exclude_even_a_stopping_phase() {
    let pool = pool();
    let old = start(&pool, &bounded(1)).unwrap();
    let new = start(&pool, &bounded(2)).unwrap();
    old.hold().close();
    let barrier = Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let other = scope.spawn(|| {
            barrier.wait();
            old.lend(PHASE)
        });
        barrier.wait();
        (new.lend(PHASE), other.join().unwrap())
    });
    let independent = sibling(&pool);
    assert_eq!(
        (results, independent.lend(50_331_648)),
        ((Err(0), Err(0)), Ok(CLASS))
    );
    drop(independent);
    drop(new);
    assert_eq!(old.lend(PHASE), Ok(CLASS));
}

#[test]
fn a_phase_blocks_a_second_root_until_repaid() {
    let pool = pool();
    let old = start(&pool, &bounded(1)).unwrap();
    assert_eq!(old.lend(PHASE), Ok(CLASS));
    let refused = start(&pool, &bounded(2));
    assert_eq!(
        (refused.err(), sibling(&pool).lend(14_399_589)),
        (Some(98_285_668), Err(14_399_588))
    );
    old.repay(PHASE - 1);
    assert_eq!(start(&pool, &bounded(2)).err(), Some(134_217_727));
    old.repay(1);
    let new = start(&pool, &bounded(2)).unwrap();
    assert_eq!(new.lend(1), Err(0));
    assert_eq!(sibling(&pool).lend(50_331_648), Ok(CLASS));
}

#[test]
fn racing_root_and_loan_have_exactly_one_winner() {
    let pool = pool();
    let old = start(&pool, &bounded(1)).unwrap();
    let barrier = Barrier::new(2);
    let (loan, root) = std::thread::scope(|scope| {
        let other = scope.spawn(|| {
            barrier.wait();
            start(&pool, &bounded(2))
        });
        barrier.wait();
        (old.lend(PHASE), other.join().unwrap())
    });
    match (loan, root) {
        (Ok(CLASS), Err(98_285_668)) => {
            assert_eq!(sibling(&pool).lend(14_399_589), Err(14_399_588));
            old.repay(PHASE);
        }
        (Err(0), Ok(new)) => {
            assert_eq!(new.lend(1), Err(0));
            assert_eq!(sibling(&pool).lend(50_331_648), Ok(CLASS));
        }
        (loan, root) => panic!("loan {loan:?}, root {:?}", root.map(drop)),
    }
    assert_eq!(old.lend(PHASE), Ok(CLASS));
}

#[test]
fn live_ceilings_and_generation_debits_cannot_be_replaced() {
    let pool = pool();
    let (execution, old) = SeatWorkspace::admit(&pool, &bounded(1), ROOT, true).unwrap();
    let old = old.unwrap();
    assert_eq!(start(&pool, &bounded(1)).err(), Some(0));
    let mut other = bounded(2);
    for ceiling in [None, Some(CLASS + 1), Some(CLASS - 1)] {
        other.memory = ceiling;
        assert_eq!(start(&pool, &other).err(), Some(0));
    }
    assert_eq!(old.lend(1), Ok(CLASS));
    other.group.incarnation = 2;
    let next = start(&pool, &other).unwrap();
    assert_eq!(next.lend(50_331_648), Err(50_331_647));
    assert_eq!(next.lend(50_331_647), Ok(CLASS - 1));
    assert_eq!(old.lend(u64::MAX), Err(0));
    drop(next);
    let watch = old.hold();
    drop(old);
    assert_eq!(
        watch.overdue(
            Instant::now() + Duration::from_secs(10),
            Duration::from_secs(1)
        ),
        None
    );
    assert_eq!(start(&pool, &bounded(1)).err(), Some(0));
    assert_eq!(sibling(&pool).lend(50_331_648), Ok(CLASS));
    drop(execution);
    other.group.incarnation = 1;
    other.memory = None;
    let unbounded = pool.reserve(&other, u64::MAX).unwrap();
    other.mode = Mode::Serving(3, serve(1, None));
    assert_eq!(pool.reserve(&other, 1).err(), Some(0));
    drop(unbounded);
    assert_eq!(start(&pool, &bounded(1)).unwrap().lend(PHASE), Ok(CLASS));
}

#[test]
fn nonjournal_reservations_rollback_before_retry_and_retire_before_notification() {
    let pool = pool();
    let old = start(&pool, &bounded(1)).unwrap();
    let new = bounded(2);
    let reserve = || SeatWorkspace::admit(&pool, &new, ROOT, false).unwrap();
    {
        let (_staging, seat) = reserve();
        assert!(seat.is_none());
        assert_eq!(old.lend(1), Err(0));
        assert_eq!(start(&pool, &new).err(), Some(0));
    }
    assert_eq!(old.lend(PHASE), Ok(CLASS));
    old.repay(PHASE);
    let (publishing, _) = reserve();
    assert_eq!(old.lend(1), Err(0));
    drop(publishing);
    let (serving, _) = reserve();
    let rejected = serving.until_retired(|()| panic!("refused serve must not send Ended"));
    assert_eq!(old.lend(1), Err(0));
    drop(rejected);
    let (serving, _) = reserve();
    let ended = serving.until_retired(|()| old.lend(PHASE));
    assert_eq!(old.lend(1), Err(0));
    assert_eq!(ended(()), Ok(CLASS));
}

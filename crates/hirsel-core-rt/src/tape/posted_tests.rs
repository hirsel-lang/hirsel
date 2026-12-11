//! Law 5 Stage-1 (`G-134`) tests for `Posted[T]` in record-capable builds:
//! 1. Recording OFF (`current_group() == None`) runs `posted` normally with 0 leaks.
//! 2. Recording ON (`live.recording() == true`) cuts the stream on `posted` and never seals.
use super::super::*;
use hirsel_core_layout::charge;
use hirsel_rt_kernel::{
    Context, causes, context,
    posted::{
        hirsel_core_posted_new, hirsel_core_posted_publish, hirsel_core_posted_publisher_drop,
        hirsel_core_posted_read, hirsel_core_posted_read_if_newer, hirsel_core_posted_reader,
        hirsel_core_posted_reader_drop,
    },
    shared::{hirsel_core_shared_new, hirsel_core_shared_release},
    tasks::{SchedulerProvider, run_root},
    unit::cross::Cross,
};
use std::ptr;

const SHARED_U64_CHARGE: u64 = charge::SHARED_NODE + 8;

fn cross_u64() -> Cross {
    Cross {
        bytes: 8,
        owners: ptr::null(),
        count: 0,
        at: 0,
        len: 8,
    }
}

fn run_posted_sequence(c: *mut Context) {
    // SAFETY: live root task context.
    unsafe {
        let before = (*c).available();
        let desc = cross_u64();
        let v1 = 41u64;
        let s1 = hirsel_core_shared_new(c, (&raw const v1).cast(), &desc, SHARED_U64_CHARGE);
        assert!(!s1.node.is_null());
        let reg = hirsel_core_posted_new(c, s1.node);
        assert!(!reg.publisher.is_null());

        let snap1 = hirsel_core_posted_read(reg.reader);
        assert_eq!(snap1.version, 1);
        assert_eq!(snap1.node.add(8).cast::<u64>().read_unaligned(), 41);
        hirsel_core_shared_release(c, snap1.node);

        let none = hirsel_core_posted_read_if_newer(reg.reader, 1);
        assert_eq!(none.version, 0);
        assert!(none.node.is_null());

        let v2 = 42u64;
        let s2 = hirsel_core_shared_new(c, (&raw const v2).cast(), &desc, SHARED_U64_CHARGE);
        assert_eq!(hirsel_core_posted_publish(c, reg.publisher, s2.node), 2);

        let r2 = hirsel_core_posted_reader(reg.reader);
        let snap2 = hirsel_core_posted_read_if_newer(r2, 1);
        assert_eq!(snap2.version, 2);
        assert_eq!(snap2.node.add(8).cast::<u64>().read_unaligned(), 42);
        hirsel_core_shared_release(c, snap2.node);

        hirsel_core_posted_publisher_drop(c, reg.publisher);
        hirsel_core_posted_reader_drop(c, reg.reader);
        hirsel_core_posted_reader_drop(c, r2);
        assert_eq!((*c).available(), before);
    }
}

#[test]
fn posted_runs_normally_when_recording_is_off() {
    unsafe extern "C" fn body(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
        assert!(hirsel_rt_kernel::tasks::running::current_group().is_none());
        run_posted_sequence(c);
        0
    }
    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut arg = 0u64;
    let mut out = 0u64;
    // SAFETY: pinned context and stack slots live for the run.
    let failed = unsafe {
        run_root(
            &raw mut ctx,
            body,
            (&raw mut arg).cast(),
            (&raw mut out).cast(),
            8,
            8,
            SchedulerProvider::default(),
        )
    };
    assert_eq!(failed, 0);
}

#[test]
fn posted_cuts_recording_stream_and_never_seals() {
    let mut store = Box::<Store>::default();
    let h = header(REVISION);
    // Open a recording tape using the in-memory provider store.
    let (tape, _) =
        unsafe { Tape::open(REVISION, store.dir(), b"t", Mode::Record, &h, &expect()) }.unwrap();
    let group = tape.group();

    thread_local! {
        static ACTIVE_GROUP: std::cell::Cell<Option<hirsel_rt_kernel::recording::group::Group>> =
            const { std::cell::Cell::new(None) };
    }
    ACTIVE_GROUP.set(Some(group));

    unsafe extern "C" fn body(c: *mut Context, _out: *mut u8, _input: *mut u8) -> u8 {
        if let Some(group) = ACTIVE_GROUP.take() {
            hirsel_rt_kernel::tasks::attach_tape(group);
        }
        assert!(hirsel_rt_kernel::tasks::running::current_group().is_some());
        run_posted_sequence(c);
        0
    }

    let mut ctx = context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut arg = 0u64;
    let mut out = 0u64;
    // SAFETY: pinned context and stack slots live for the run.
    let failed = unsafe {
        run_root(
            &raw mut ctx,
            body,
            (&raw mut arg).cast(),
            (&raw mut out).cast(),
            8,
            8,
            SchedulerProvider::default(),
        )
    };
    assert_eq!(failed, 0);

    // Finishing the tape MUST NOT seal it because `posted_guard` cut the stream.
    tape.end(&ending()).unwrap();
    let recorded = store.file().to_vec();
    let (replay_tape, _) =
        unsafe { Tape::open(REVISION, store.dir(), b"t", Mode::Replay, &h, &expect()) }.unwrap();
    let verdict = replay_tape.end(&ending());
    assert!(
        matches!(
            verdict,
            Err(Fault::Diverged(Divergence {
                kind: Mismatch::Missing,
                ..
            })) | Err(Fault::Truncated(_))
        ),
        "cut stream must never seal (bytes={}), got verdict: {verdict:?}",
        recorded.len()
    );
}

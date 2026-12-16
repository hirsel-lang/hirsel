use crate::net_tests::carrier;
use hirsel_rt_host::net::*;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::Joined;
use std::{ptr, time::Duration};

/// An idle wait releases a waiting task's stack only once it has run
/// `RELEASE_DELAY_MS` with nothing to run. A wake that brings no work, between
/// a busy reader's reads, leaves the stack resident; a quiet spell releases it.
#[test]
fn short_idle_wakes_keep_a_busy_reader_stack() {
    crate::net_tests::isolated("short_wake_keeps_stack");
}
const SHORT_WAKE_ROUNDS: usize = 40;
const SHORT_WAKE_WARMUP: usize = 4;
const DEEP_BYTES: usize = 32 << 10;

struct ShortWakeScenario {
    key: u64,
    /// Minor faults touching the deep stack after each read.
    faults: Vec<i64>,
}

fn thread_minor_faults() -> i64 {
    hirsel_rt_kernel::host::sys::thread_minor_faults()
}

/// Writes pages of stack well below the reader's parked frame.
#[inline(never)]
fn touch_deep_stack() {
    let mut deep = [0u8; DEEP_BYTES];
    for offset in (0..DEEP_BYTES).step_by(4096) {
        // SAFETY: in bounds of the local array.
        unsafe { deep.as_mut_ptr().add(offset).write_volatile(1) };
    }
    std::hint::black_box(&mut deep);
}

unsafe extern "C" fn short_wake_reader(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    // SAFETY: the root pins the scenario until it joins this reader.
    unsafe {
        let scenario = input.cast::<*mut ShortWakeScenario>().read();
        let mut received = 0;
        while received < SHORT_WAKE_ROUNDS + 1 {
            let mut bytes = [0u8; 8];
            let mut b = carrier(&mut bytes, 0);
            let out = hirsel_core_host_recv_bounded(
                context,
                (*scenario).key,
                &mut b,
                u64::MAX,
                0,
                0,
                0,
                1,
            );
            assert_eq!(out.error.tag, 0);
            assert!(b.len > 0);
            received += b.len;
            let before = thread_minor_faults();
            touch_deep_stack();
            (*scenario).faults.push(thread_minor_faults() - before);
        }
    }
    0
}

unsafe extern "C" fn short_wake_root(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    use hirsel_rt_kernel::tasks::*;
    // SAFETY: run_root pins the scenario through this body.
    unsafe {
        let mut child_input = input.cast::<*mut ShortWakeScenario>().read();
        let child = hirsel_core_spawn(
            context,
            0,
            8192,
            (&raw mut child_input).cast(),
            short_wake_reader,
            crate::tasks_tests::layout::<*mut ShortWakeScenario, ()>(0),
            1,
        );
        assert!(!child.task.is_null());
        let joined = hirsel_core_join(context, child.task, ptr::null_mut(), 2);
        assert_eq!((joined.kind, joined.status), (0, 0));
    }
    0
}

unsafe fn short_wake_law(context: *mut Context) {
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
    };
    unsafe {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut peer =
            crate::loopback::accept_from_address(&listener, socket.local_addr().unwrap()).unwrap();
        socket.set_nonblocking(true).unwrap();
        peer.set_nodelay(true).unwrap();
        let key = (*(*context).host_files.open())
            .insert(socket.into())
            .unwrap();
        let halves = hirsel_core_net_split(context, key, 1);
        let mut scenario = ShortWakeScenario {
            key: halves.value,
            faults: Vec::with_capacity(2 * SHORT_WAKE_ROUNDS),
        };
        // Each read is followed by a wake that names no waiting operation, so
        // the scheduler wakes, finds nothing to run, and waits again.
        let writer = std::thread::spawn(move || {
            for _ in 0..SHORT_WAKE_ROUNDS {
                std::thread::sleep(Duration::from_millis(2));
                peer.write_all(&[1]).unwrap();
                std::thread::sleep(Duration::from_millis(1));
                hirsel_rt_kernel::readiness::hirsel_core_ready(u64::MAX - 1);
            }
            // A quiet spell past the release delay: the stack goes back.
            std::thread::sleep(Duration::from_millis(
                3 * hirsel_rt_kernel::task_heap::RELEASE_DELAY_MS as u64,
            ));
            peer.write_all(&[1]).unwrap();
            peer
        });
        let mut input = &raw mut scenario;
        hirsel_rt_kernel::causes::task_start(&mut *context).unwrap();
        let failed = hirsel_rt_kernel::tasks::run_root(
            context,
            short_wake_root,
            (&raw mut input).cast(),
            ptr::null_mut(),
            size_of::<*mut ShortWakeScenario>(),
            0,
            hirsel_rt_kernel::tasks::SchedulerProvider::default(),
        );
        assert_eq!(failed, 0);
        drop(writer.joined());
        let (tail, busy) = scenario.faults.split_last().unwrap();
        let busy = &busy[SHORT_WAKE_WARMUP.min(busy.len())..];
        let busy_faults: i64 = busy.iter().sum();
        assert!(
            busy_faults < busy.len() as i64,
            "short wakes released a busy reader's stack: {:?}",
            scenario.faults
        );
        assert!(
            *tail >= 2,
            "a quiet spell kept a waiting reader's stack: {:?}",
            scenario.faults
        );
        hirsel_core_socket_drop(context, halves.value);
        hirsel_core_socket_drop(context, halves.written);
    }
}

/// A busy socket reader's freed spread slab stays resident across short wakes
/// (< `RELEASE_DELAY_MS`) and is trimmed once after a quiet spell past
/// `RELEASE_DELAY_MS`, leaving the global deferred-bytes counter at 0.
#[test]
fn short_wake_keeps_heap_slab_and_quiet_trims_it() {
    crate::net_tests::isolated("short_wake_keeps_heap_slab");
}

struct HeapWakeScenario {
    key: u64,
    resident_on_wake: Vec<usize>,
    deferred_on_wake: Vec<usize>,
}

unsafe extern "C" fn heap_wake_reader(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    use hirsel_rt_kernel::{block, extent::page_bytes, heap::SLAB, task_heap::deferred_trim_bytes};
    const ROUNDS: usize = 8;
    const SLOT_BYTES: usize = 512;
    const COUNT: usize = 96;
    // SAFETY: the root pins the scenario until it joins this reader.
    unsafe {
        let scenario = input.cast::<*mut HeapWakeScenario>().read();
        let mut last_probe: Option<usize> = None;
        let mut received = 0;
        while received < ROUNDS + 1 {
            let mut bytes = [0u8; 8];
            let mut b = carrier(&mut bytes, 0);
            let out = hirsel_core_host_recv_bounded(
                context,
                (*scenario).key,
                &mut b,
                u64::MAX,
                0,
                0,
                0,
                1,
            );
            assert_eq!(out.error.tag, 0);
            assert!(b.len > 0);
            received += b.len;
            if let Some(probe) = last_probe {
                (*scenario)
                    .resident_on_wake
                    .push(hirsel_rt_kernel::host::resident_pages(
                        probe,
                        SLAB - page_bytes(),
                    ));
                (*scenario).deferred_on_wake.push(deferred_trim_bytes());
            }
            let blocks: Vec<_> = (0..COUNT)
                .map(|_| {
                    let blk = block::Block::new(&*context, Some(SLOT_BYTES as u64), SLOT_BYTES, 8)
                        .unwrap();
                    blk.pointer().as_ptr().write_bytes(0x5a, SLOT_BYTES);
                    blk
                })
                .collect();
            last_probe = Some((blocks[0].pointer().addr().get() & !(SLAB - 1)) + page_bytes());
            for blk in blocks {
                block::free_in(&*context, blk.into_raw(), SLOT_BYTES as u64);
            }
        }
    }
    0
}

unsafe extern "C" fn heap_wake_root(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
    use hirsel_rt_kernel::tasks::*;
    // SAFETY: run_root pins the scenario through this body.
    unsafe {
        let mut child_input = input.cast::<*mut HeapWakeScenario>().read();
        let child = hirsel_core_spawn(
            context,
            0,
            131_072,
            (&raw mut child_input).cast(),
            heap_wake_reader,
            crate::tasks_tests::layout::<*mut HeapWakeScenario, ()>(0),
            1,
        );
        assert!(!child.task.is_null());
        let joined = hirsel_core_join(context, child.task, ptr::null_mut(), 2);
        assert_eq!((joined.kind, joined.status), (0, 0));
    }
    0
}

unsafe fn short_wake_heap_law(context: *mut Context) {
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
    };
    const ROUNDS: usize = 8;
    unsafe {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        let mut peer =
            crate::loopback::accept_from_address(&listener, socket.local_addr().unwrap()).unwrap();
        socket.set_nonblocking(true).unwrap();
        peer.set_nodelay(true).unwrap();
        let key = (*(*context).host_files.open())
            .insert(socket.into())
            .unwrap();
        let halves = hirsel_core_net_split(context, key, 1);
        let mut scenario = HeapWakeScenario {
            key: halves.value,
            resident_on_wake: Vec::new(),
            deferred_on_wake: Vec::new(),
        };
        let writer = std::thread::spawn(move || {
            for _ in 0..ROUNDS {
                std::thread::sleep(Duration::from_millis(5));
                peer.write_all(&[1]).unwrap();
            }
            std::thread::sleep(Duration::from_millis(
                3 * hirsel_rt_kernel::task_heap::RELEASE_DELAY_MS as u64,
            ));
            peer.write_all(&[1]).unwrap();
            peer
        });
        let mut input = &raw mut scenario;
        hirsel_rt_kernel::causes::task_start(&mut *context).unwrap();
        let failed = hirsel_rt_kernel::tasks::run_root(
            context,
            heap_wake_root,
            (&raw mut input).cast(),
            ptr::null_mut(),
            size_of::<*mut HeapWakeScenario>(),
            0,
            hirsel_rt_kernel::tasks::SchedulerProvider::default(),
        );
        assert_eq!(failed, 0);
        drop(writer.joined());
        let (&tail_res, busy_res) = scenario.resident_on_wake.split_last().unwrap();
        assert!(
            busy_res.iter().all(|&pages| pages >= 2),
            "short wakes discarded a busy reader's spread slab: {:?}",
            scenario.resident_on_wake
        );
        assert_eq!(
            tail_res, 0,
            "a quiet spell past RELEASE_DELAY_MS kept freed slab pages: {:?}",
            scenario.resident_on_wake
        );
        assert!(
            scenario.deferred_on_wake.iter().all(|&b| b == 0),
            "deferred counter did not return to 0 on wake: {:?}",
            scenario.deferred_on_wake
        );
        assert_eq!(hirsel_rt_kernel::task_heap::deferred_trim_bytes(), 0);
        hirsel_core_socket_drop(context, halves.value);
        hirsel_core_socket_drop(context, halves.written);
    }
}

/// The socket laws this module owns, run in `net_tests`' isolated child.
pub(crate) unsafe fn socket_law(law: &str, context: *mut Context, n: u64) {
    match law {
        // SAFETY: the child pins the context and its files through the law.
        "busy_turns" => unsafe { busy_turns(context) },
        "short_wake_keeps_stack" => unsafe { short_wake_law(context) },
        "short_wake_keeps_heap_slab" => unsafe { short_wake_heap_law(context) },
        "accept_emfile_and_econnaborted" => unsafe { crate::net_accept_tests::law(context, n) },
        _ => panic!("unknown socket law {law}"),
    }
}

#[test]
fn busy_turns_deliver_readiness_and_ready_reads_share_the_processor() {
    crate::net_tests::isolated("busy_turns");
}

unsafe fn busy_turns(context: *mut Context) {
    use hirsel_rt_kernel::{steps, tasks::*};
    use std::{
        io::Write,
        net::{TcpListener, TcpStream},
    };
    struct Exchange {
        key: u64,
        peer: TcpStream,
        progress: [usize; 2],
    }
    unsafe extern "C" fn read(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: the owner pins the exchange until join. Both tasks run on one Unit.
        unsafe {
            let state = input.cast::<*mut Exchange>().read();
            for round in 1..=4 {
                let mut bytes = [0u8; 1];
                let mut b = carrier(&mut bytes, 0);
                let out = hirsel_core_host_recv_bounded(
                    context,
                    (*state).key,
                    &mut b,
                    u64::MAX,
                    0,
                    0,
                    0,
                    1,
                );
                assert_eq!((out.error.tag, b.len, bytes[0]), (0, 1, 7));
                (*state).progress[0] = round;
                let before = (*state).progress[1];
                assert!(steps::take_many(context, steps::SLICE, 90));
                assert!((*state).progress[1] > before);
            }
            0
        }
    }
    unsafe extern "C" fn compute(context: *mut Context, _: *mut u8, input: *mut u8) -> u8 {
        // SAFETY: no reference to the exchange spans a switch.
        unsafe {
            let mut state = input.cast::<*mut Exchange>().read();
            let child = hirsel_core_spawn(
                context,
                0,
                8192,
                (&raw mut state).cast(),
                read,
                crate::tasks_tests::layout::<*mut Exchange, ()>(0),
                91,
            );
            assert!(!child.task.is_null());
            assert!(steps::take_many(context, steps::SLICE, 92));
            assert_eq!((*state).progress[0], 0);
            (*state).peer.write_all(&[7; 4]).unwrap();
            for _ in 0..4096 {
                (*state).progress[1] += 1;
                assert!(steps::take_many(context, steps::SLICE, 93));
                if (*state).progress[0] == 4 {
                    break;
                }
            }
            assert_eq!((*state).progress[0], 4);
            (*state).progress[1] += 1;
            let joined = hirsel_core_join(context, child.task, ptr::null_mut(), 94);
            assert_eq!((joined.kind, joined.status), (0, 0));
        }
        0
    }
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let socket = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let peer =
        crate::loopback::accept_from_address(&listener, socket.local_addr().unwrap()).unwrap();
    socket.set_nonblocking(true).unwrap();
    // SAFETY: the isolated process owns both socket halves and pins its state.
    unsafe {
        let key = (*(*context).host_files.open())
            .insert(socket.into())
            .unwrap();
        let halves = hirsel_core_net_split(context, key, 1);
        let mut state = Exchange {
            key: halves.value,
            peer,
            progress: [0; 2],
        };
        let mut input = &raw mut state;
        hirsel_rt_kernel::causes::task_start(&mut *context).unwrap();
        assert_eq!(
            run_root(
                context,
                compute,
                (&raw mut input).cast(),
                ptr::null_mut(),
                size_of::<*mut Exchange>(),
                0,
                SchedulerProvider::default()
            ),
            0
        );
        hirsel_core_socket_drop(context, halves.value);
        hirsel_core_socket_drop(context, halves.written);
    }
}

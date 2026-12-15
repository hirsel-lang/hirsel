use super::*;
use crate::{
    driver,
    proof::{module, root},
};
use hirsel_core_contained::wasmtime::{Instance, Module as Guest, Store, Val};
use hirsel_rt_kernel::{causes, foreign};
use std::cell::RefCell;

const I32: u8 = 0x7f;
const I64: u8 = 0x7e;
const F32: u8 = 0x7d;
const F64: u8 = 0x7c;

fn leb(mut n: usize, out: &mut Vec<u8>) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n == 0 { byte } else { byte | 0x80 });
        if n == 0 {
            break;
        }
    }
}

fn vec(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    leb(items.len(), &mut out);
    items.iter().for_each(|item| out.extend(item));
    out
}

fn name(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    leb(text.len(), &mut out);
    out.extend(text.as_bytes());
    out
}

const SIGNATURES: [(&str, &[u8], &[u8]); 7] = [
    ("all", &[I32, I32, I64, I64, F32, F64], &[I64]),
    ("unit", &[I32], &[]),
    ("r_i32", &[], &[I32]),
    ("r_u32", &[], &[I32]),
    ("r_u64", &[], &[I64]),
    ("r_f32", &[], &[F32]),
    ("r_f64", &[], &[F64]),
];

fn guest() -> Guest {
    let mut types: Vec<_> = SIGNATURES
        .iter()
        .map(|(_, params, results)| {
            let mut ty = vec![0x60];
            ty.extend(vec(&params.iter().map(|&t| vec![t]).collect::<Vec<_>>()));
            ty.extend(vec(&results.iter().map(|&t| vec![t]).collect::<Vec<_>>()));
            ty
        })
        .collect();
    types.push(vec![0x60, 1, I32, 0]);
    let imports: Vec<_> = (SIGNATURES.iter().enumerate())
        .map(|(i, (field, ..))| [name("env"), name(field), vec![0, i as u8]].concat())
        .collect();
    let count = SIGNATURES.len() as u8;
    let functions: Vec<_> = (0..=count).map(|i| vec![i]).collect();
    let mut exports = vec![[name("memory"), vec![2, 0]].concat()];
    exports.extend(
        (SIGNATURES.iter().enumerate())
            .map(|(i, (field, ..))| [name(field), vec![0, count + i as u8]].concat()),
    );
    exports.push([name("repeat"), vec![0, 2 * count]].concat());
    let mut bodies: Vec<_> = (SIGNATURES.iter().enumerate())
        .map(|(i, (_, params, _))| {
            let mut code = vec![0];
            (0..params.len() as u8).for_each(|p| code.extend([0x20, p]));
            code.extend([0x10, i as u8, 0x0b]);
            code
        })
        .collect();
    bodies.push(vec![
        0, 0x02, 0x40, 0x03, 0x40, 0x20, 0, 0x45, 0x0d, 1, 0x20, 0, 0x10, 1, 0x20, 0, 0x41, 1,
        0x6b, 0x21, 0, 0x0c, 0, 0x0b, 0x0b, 0x0b,
    ]);
    let bodies: Vec<_> = (bodies.iter())
        .map(|body| {
            let mut sized = Vec::new();
            leb(body.len(), &mut sized);
            sized.extend(body);
            sized
        })
        .collect();
    let mut bytes = b"\0asm\x01\0\0\0".to_vec();
    for (id, body) in [
        (1, vec(&types)),
        (2, vec(&imports)),
        (3, vec(&functions)),
        (5, vec(&[vec![0, 1]])),
        (7, vec(&exports)),
        (10, vec(&bodies)),
    ] {
        bytes.push(id);
        leb(body.len(), &mut bytes);
        bytes.extend(body);
    }
    module(&bytes)
}

#[derive(Clone, Copy)]
enum Mode {
    Complete,
    Request(u64),
    MissingWord,
    InvalidStatus,
    FailThenExit,
    ExitThenFail,
    FailOnly,
    Silent,
}

thread_local! {
    static MODE: RefCell<Mode> = const { RefCell::new(Mode::Complete) };
    static SEEN: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "C" fn all(
    context: *mut Context,
    state: *mut c_void,
    token: *mut c_void,
    words: *mut u64,
    out: *mut u64,
    site: u64,
) -> u8 {
    assert!(state.is_null());
    assert_eq!(site, 73);
    // SAFETY: the engine lends six lane words and the scoped memory.
    unsafe {
        let words = std::slice::from_raw_parts(words, 6);
        SEEN.with_borrow_mut(|seen| seen.extend(words));
        let mut size = 0;
        let mut word = 0;
        assert_eq!(
            crate::guest::hirsel_core_guest_size(context, token, &mut size, site),
            0
        );
        assert_eq!(size, 65536);
        assert_eq!(
            crate::guest::hirsel_core_store_u64(context, token, 65528, words[3], site),
            0
        );
        assert_eq!(
            crate::guest::hirsel_core_load_u64(context, token, 65528, &mut word, site),
            0
        );
        assert_eq!(word, words[3]);
        out.write(words[2].wrapping_add(1));
    }
    v4::OK
}

unsafe extern "C" fn unit(
    context: *mut Context,
    _: *mut c_void,
    _: *mut c_void,
    words: *mut u64,
    out: *mut u64,
    site: u64,
) -> u8 {
    // SAFETY: the engine lends one lane word.
    unsafe {
        SEEN.with_borrow_mut(|seen| seen.push(words.read()));
        match MODE.with_borrow(|mode| *mode) {
            Mode::Complete => return v4::OK,
            Mode::Request(word) => {
                out.write(word);
                return v4::TYPED_BOUNDARY_STOP;
            }
            Mode::MissingWord => return v4::TYPED_BOUNDARY_STOP,
            Mode::InvalidStatus => return 3,
            Mode::FailThenExit => {
                foreign::fail(context, site, b"target failed");
                out.write(v4::exit_word(9));
                return v4::TYPED_BOUNDARY_STOP;
            }
            Mode::ExitThenFail => {
                out.write(v4::exit_word(9));
                foreign::fail(context, site, b"cleanup failed");
                return v4::TYPED_BOUNDARY_STOP;
            }
            Mode::FailOnly => foreign::fail(context, site, b"target failed"),
            Mode::Silent => {}
        }
    }
    v4::RECORDED_CAUSE
}

macro_rules! result {
    ($name:ident, $word:expr) => {
        unsafe extern "C" fn $name(
            _: *mut Context,
            _: *mut c_void,
            _: *mut c_void,
            _: *mut u64,
            out: *mut u64,
            _: u64,
        ) -> u8 {
            // SAFETY: the engine lends the result word.
            unsafe { out.write($word) };
            v4::OK
        }
    };
}
result!(r_i32, 0xffff_ffff_8000_0001);
result!(r_u32, 0x1234_5678_dead_beef);
result!(r_u64, u64::MAX - 1);
result!(r_f32, 0xffff_ffff_7fa0_0001);
result!(r_f64, 1.5f64.to_bits());

fn rows() -> &'static mut [Row] {
    static LANES: [&[u8]; 7] = [
        &[
            v4::LANE_I32,
            v4::LANE_U32,
            v4::LANE_I64,
            v4::LANE_U64,
            v4::LANE_F32,
            v4::LANE_F64,
        ],
        &[v4::LANE_U32],
        &[],
        &[],
        &[],
        &[],
        &[],
    ];
    let results = [
        v4::LANE_I64,
        v4::RESULT_UNIT,
        v4::LANE_I32,
        v4::LANE_U32,
        v4::LANE_U64,
        v4::LANE_F32,
        v4::LANE_F64,
    ];
    let wrappers: [Wrapper; 7] = [all, unit, r_i32, r_u32, r_u64, r_f32, r_f64];
    let rows: Vec<_> = (0..7)
        .map(|i| Row {
            namespace: b"env".as_ptr(),
            namespace_len: 3,
            field: SIGNATURES[i].0.as_ptr(),
            field_len: SIGNATURES[i].0.len(),
            lanes: LANES[i].as_ptr(),
            param_count: LANES[i].len(),
            result: results[i],
            requesting: u8::from(i == 1),
            reserved: [0; 6],
            invoke: wrappers[i],
        })
        .collect();
    Box::leak(rows.into_boxed_slice())
}

/// # Safety
/// This task owns its context and store.
unsafe fn enter<R>(
    ctx: *mut Context,
    store: &mut Option<Store<State>>,
    crossing: &Crossing,
    operation: impl AsyncFnOnce(&mut Store<State>) -> Result<R, Error>,
) -> Result<R, End> {
    // SAFETY: as above.
    unsafe {
        let _guard = driver::Guard::enter(ctx, false, 73)?;
        let mut invoke = invoke(crossing);
        let mut task = driver::Task {
            context: ctx,
            site: 73,
            callback: Some(&mut invoke),
        };
        continuation::drive(store, &mut task, operation)
    }
}

struct Bound {
    store: Option<Store<State>>,
    instance: Instance,
    crossing: Crossing,
}

impl Bound {
    /// # Safety
    /// As [`enter`].
    unsafe fn new(ctx: *mut Context, guest: &Guest, rows: &'static [Row]) -> Self {
        let mut linker = Linker::new(guest.engine());
        bind(&mut linker, rows, None).unwrap();
        let pre = linker.instantiate_pre(guest).unwrap();
        let mut store = Store::new(guest.engine(), State::new(words(rows)));
        store.limiter_async(|s| s);
        continuation::configure(&mut store).unwrap();
        let crossing = Crossing {
            rows,
            words: store.data().words.clone(),
            state: std::ptr::null_mut(),
            site: 73,
        };
        let mut store = Some(store);
        // SAFETY: as above.
        let instance = unsafe {
            enter(ctx, &mut store, &crossing, async |s| {
                pre.instantiate_async(s).await
            })
            .unwrap()
        };
        let memory = instance
            .get_memory(store.as_mut().unwrap(), "memory")
            .unwrap();
        store
            .as_mut()
            .unwrap()
            .data_mut()
            .exchange
            .bind(memory, (0, 0));
        Self {
            store,
            instance,
            crossing,
        }
    }

    /// # Safety
    /// As [`enter`].
    unsafe fn call(
        &mut self,
        ctx: *mut Context,
        name: &str,
        params: &[Val],
    ) -> Result<Option<Val>, End> {
        let store = self.store.as_mut().unwrap();
        let function = self.instance.get_func(&mut *store, name).unwrap();
        let mut results = vec![Val::I32(0); function.ty(&*store).results().len()];
        // SAFETY: as above.
        unsafe {
            enter(ctx, &mut self.store, &self.crossing, async |s| {
                function.call_async(s, params, &mut results).await
            })?;
        }
        Ok(results.first().cloned())
    }
}

fn with_guest(mut body: impl FnMut(*mut Context, &Guest)) {
    let guest = guest();
    root(|ctx| unsafe {
        let before = (*ctx).available();
        (*ctx).contained = Some(crate::TaskInstances {
            instances: Box::<crate::Instances>::default(),
            operations: &crate::hirsel_core_contained_ops_named_v4,
        });
        body(ctx, &guest);
        drop((*ctx).contained.take());
        assert!(!(*ctx).contained_active);
        assert_eq!((*ctx).available(), before);
    });
}

#[test]
fn rows_bind_each_scalar_lane_and_result() {
    with_guest(|ctx, guest| unsafe {
        let mut bound = Bound::new(ctx, guest, rows());
        SEEN.with_borrow_mut(Vec::clear);
        let nan64 = 0x7ff4_0000_0000_0001u64;
        let out = bound.call(
            ctx,
            "all",
            &[
                Val::I32(-5),
                Val::I32(0xffff_fff0u32 as i32),
                Val::I64(-7),
                Val::I64(-1),
                Val::F32(0x8000_0000),
                Val::F64(nan64),
            ],
        );
        // Narrow lanes zero-extend; a NaN reaches Hirsel canonical (FFI-14).
        let expected = [
            0xffff_fffb,
            0xffff_fff0,
            (-7i64) as u64,
            u64::MAX,
            0x8000_0000,
            0x7ff8_0000_0000_0000,
        ];
        assert_eq!(SEEN.with_borrow(Vec::clone), expected);
        assert!(matches!(out, Ok(Some(Val::I64(-6)))));
        let memory = bound
            .instance
            .get_memory(bound.store.as_mut().unwrap(), "memory")
            .unwrap();
        let mut stored = [0; 8];
        memory
            .read(bound.store.as_ref().unwrap(), 65528, &mut stored)
            .unwrap();
        assert_eq!(u64::from_le_bytes(stored), u64::MAX);
        let mut results = vec![];
        for name in ["r_i32", "r_u32", "r_u64", "r_f32", "r_f64"] {
            results.push(bound.call(ctx, name, &[]).unwrap().unwrap());
        }
        assert!(matches!(
            results[..],
            [
                Val::I32(-2147483647),
                Val::I32(-559038737),
                Val::I64(-2),
                Val::F32(0x7fc0_0000),
                Val::F64(bits),
            ] if bits == 1.5f64.to_bits()
        ));
        SEEN.with_borrow_mut(Vec::clear);
        MODE.set(Mode::Complete);
        assert!(matches!(bound.call(ctx, "unit", &[Val::I32(-1)]), Ok(None)));
        assert_eq!(SEEN.with_borrow(Vec::clone), [0xffff_ffff]);
    });
}

#[test]
fn normal_requests_end_dispatch_without_a_reply_or_a_cause() {
    with_guest(|ctx, guest| unsafe {
        let mut bound = Bound::new(ctx, guest, rows());
        let primary = (*ctx).primary.as_ref().unwrap().as_ptr();
        for code in [0, 7, 255, 256, 1 << 31, u32::MAX] {
            MODE.set(Mode::Request(v4::exit_word(code)));
            SEEN.with_borrow_mut(Vec::clear);
            let result = bound.call(ctx, "repeat", &[Val::I32(2)]);
            assert!(matches!(result, Err(End::RequestExit(c)) if c == code));
            assert_eq!(SEEN.with_borrow(Vec::clone), [2]);
        }
        MODE.set(Mode::Request(10));
        assert!(matches!(
            bound.call(ctx, "unit", &[Val::I32(1)]),
            Err(End::RequestTrap)
        ));
        assert!((*ctx).causes.is_empty());
        assert_eq!((*ctx).primary.as_ref().unwrap().as_ptr(), primary);

        // A finalizer runs with an unrelated primary still pending.
        let resource = causes::resource_new(&*ctx, 8, 0, 8, 8).unwrap();
        foreign::fail(ctx, 71, b"primary");
        causes::finalizer_begin(&mut *ctx, resource);
        assert!(matches!(
            bound.call(ctx, "unit", &[Val::I32(1)]),
            Err(End::RequestTrap)
        ));
        assert_eq!(
            (*ctx).causes.iter().map(|c| c.site).collect::<Vec<_>>(),
            [71]
        );
        MODE.set(Mode::FailThenExit);
        assert!(matches!(
            bound.call(ctx, "unit", &[Val::I32(1)]),
            Err(End::Recorded)
        ));
        causes::finalizer_end(&mut *ctx, resource);
        causes::resource_free(resource, 8);
        assert_eq!(
            (*ctx).causes.iter().map(|c| c.site).collect::<Vec<_>>(),
            [71, 73]
        );
        (*ctx).primary = (*ctx).causes.take_first();
        drop((*ctx).causes.take_first());
        MODE.set(Mode::Complete);
    });
}

#[test]
fn malformed_or_unauthorized_requests_are_boundary_failures() {
    with_guest(|ctx, guest| unsafe {
        let mut bound = Bound::new(ctx, guest, rows());
        for mode in [
            Mode::Request(0),
            Mode::Request(8),
            Mode::Request(11),
            Mode::Request(0x109),
            Mode::Request((1 << 32) | 10),
            Mode::MissingWord,
            Mode::InvalidStatus,
            Mode::Silent,
        ] {
            MODE.set(mode);
            assert!(matches!(
                bound.call(ctx, "unit", &[Val::I32(1)]),
                Err(End::Boundary(_))
            ));
        }
        for requesting in [0, 2] {
            let table = rows();
            table[1].requesting = requesting;
            let mut bare = Bound::new(ctx, guest, table);
            MODE.set(Mode::Request(10));
            assert!(matches!(
                bare.call(ctx, "unit", &[Val::I32(1)]),
                Err(End::Boundary(_))
            ));
        }
        MODE.set(Mode::Complete);
    });
}

#[test]
fn new_host_failure_wins_even_over_a_forged_request() {
    for mode in [Mode::FailOnly, Mode::FailThenExit] {
        with_guest(|ctx, guest| unsafe {
            let mut bound = Bound::new(ctx, guest, rows());
            MODE.set(mode);
            assert!(matches!(
                bound.call(ctx, "unit", &[Val::I32(1)]),
                Err(End::Recorded)
            ));
            assert_eq!(
                (*ctx).causes.iter().map(|c| c.site).collect::<Vec<_>>(),
                [73]
            );
            MODE.set(Mode::Complete);
        });
    }
}

#[test]
fn exit_then_fail_cleanup_failure_wins_over_written_request() {
    for (mode, expected_msg) in [
        (Mode::ExitThenFail, b"cleanup failed".as_slice()),
        (Mode::FailThenExit, b"target failed".as_slice()),
    ] {
        with_guest(|ctx, guest| unsafe {
            let mut bound = Bound::new(ctx, guest, rows());
            MODE.set(mode);
            assert!(matches!(
                bound.call(ctx, "unit", &[Val::I32(1)]),
                Err(End::Recorded)
            ));
            assert_eq!(
                (*ctx).causes.iter().map(|c| c.site).collect::<Vec<_>>(),
                [73]
            );
            let message = (*ctx).causes.iter().next().unwrap().message().unwrap();
            assert_eq!(
                std::slice::from_raw_parts(message.data, message.len as usize),
                expected_msg
            );
            MODE.set(Mode::Complete);
        });
    }

    // With a pending primary in a finalizer, post-request cleanup failure still
    // appends the new cause and takes precedence over the written exit request.
    with_guest(|ctx, guest| unsafe {
        let mut bound = Bound::new(ctx, guest, rows());
        let resource = causes::resource_new(&*ctx, 8, 0, 8, 8).unwrap();
        foreign::fail(ctx, 71, b"primary");
        causes::finalizer_begin(&mut *ctx, resource);
        MODE.set(Mode::ExitThenFail);
        assert!(matches!(
            bound.call(ctx, "unit", &[Val::I32(1)]),
            Err(End::Recorded)
        ));
        causes::finalizer_end(&mut *ctx, resource);
        causes::resource_free(resource, 8);
        assert_eq!(
            (*ctx).causes.iter().map(|c| c.site).collect::<Vec<_>>(),
            [71, 73]
        );
        let msgs: Vec<_> = (*ctx)
            .causes
            .iter()
            .map(|c| {
                let m = c.message().unwrap();
                std::slice::from_raw_parts(m.data, m.len as usize).to_vec()
            })
            .collect();
        assert_eq!(msgs, [b"primary".to_vec(), b"cleanup failed".to_vec()]);
        (*ctx).primary = (*ctx).causes.take_first();
        drop((*ctx).causes.take_first());
        MODE.set(Mode::Complete);
    });
}

#[test]
#[ignore = "isolated allocation counter, invoked by the named parent"]
fn crossing_allocations_child() {
    with_guest(|ctx, guest| unsafe {
        let mut bound = Bound::new(ctx, guest, rows());
        MODE.set(Mode::Complete);
        SEEN.with_borrow_mut(|seen| seen.reserve(4096));
        let mut counts = Vec::new();
        for n in [0, 1, 64, 1024, 0, 1024] {
            SEEN.with_borrow_mut(Vec::clear);
            let params = [Val::I32(n)];
            let before = crate::measure::ALLOCS.load(Ordering::Relaxed);
            bound.call(ctx, "repeat", &params).unwrap();
            counts.push(crate::measure::ALLOCS.load(Ordering::Relaxed) - before);
        }
        assert!(
            counts[1..].iter().all(|&count| count == counts[4]),
            "{counts:?}"
        );
        // Measure the stop publication itself separately from Wasmtime's
        // engine error allocation and fiber disposal.
        let primary = (*ctx).primary.as_ref().unwrap().as_ptr();
        let before = crate::measure::ALLOCS.load(Ordering::Relaxed);
        for word in (0..=10).chain([v4::exit_word(u32::MAX)]) {
            let mut out = u64::MAX;
            let status = crate::report(ctx, &mut out, crate::Stop::Guest(word), 73, false);
            assert_eq!((status, out), (2, word));
        }
        assert_eq!(crate::measure::ALLOCS.load(Ordering::Relaxed), before);
        assert_eq!((*ctx).primary.as_ref().unwrap().as_ptr(), primary);
        assert!((*ctx).causes.is_empty());
    });
    println!("crossings allocate nothing");
}

#[test]
fn refused_writes_leave_the_entire_parked_page_unchanged_before_discard() {
    use crate::{guest::*, steps};
    use hirsel_rt_kernel::provider::Buffer;

    unsafe extern "C" fn write(
        ctx: *mut Context,
        _: *mut c_void,
        token: *mut c_void,
        words: *mut u64,
        _: *mut u64,
        site: u64,
    ) -> u8 {
        static SOURCE: [u8; 49152] = [93; 49152];
        let src = Buffer {
            data: SOURCE.as_ptr().cast_mut(),
            len: SOURCE.len(),
            capacity: 0,
        };
        unsafe {
            match words.read() {
                0 => hirsel_core_guest_write(ctx, token, 65535, &src, site),
                1 => hirsel_core_guest_write(ctx, token, u32::MAX - 15, &src, site),
                2 => hirsel_core_store_u32(ctx, token, 65533, u32::MAX, site),
                3 => hirsel_core_store_u64(ctx, token, 65529, u64::MAX, site),
                4 => hirsel_core_store_u64(ctx, token, u32::MAX - 2, u64::MAX, site),
                _ => {
                    let left = steps::remaining(&*ctx).unwrap();
                    assert!(steps::take_many(ctx, left - 2, site));
                    hirsel_core_guest_write(ctx, token, 3, &src, site)
                }
            }
        }
    }

    with_guest(|ctx, guest| unsafe {
        let table = rows();
        table[1].invoke = write;
        for case in 0..6 {
            let mut bound = Bound::new(ctx, guest, table);
            let store = bound.store.as_mut().unwrap();
            let memory = bound.instance.get_memory(&mut *store, "memory").unwrap();
            memory.data_mut(&mut *store).fill(37);
            let before = memory.data(&*store).to_vec();
            let mut budget = steps::Slot::new();
            assert!(steps::hirsel_core_step_enter(ctx, budget.get(), 32));
            let result = bound.call(ctx, "unit", &[Val::I32(case)]);
            assert_eq!(memory.data(bound.store.as_ref().unwrap()), before);
            if case == 5 {
                assert!(matches!(result, Err(End::Recorded)));
                assert!(steps::hirsel_core_step_catch(ctx).caught);
            } else {
                assert!(
                    matches!(result, Err(End::Engine(e)) if e.downcast_ref::<crate::Trap>() == Some(&crate::Trap::MemoryOutOfBounds))
                );
                assert_eq!(steps::remaining(&*ctx), Some(30));
                steps::leave(&mut *ctx);
            }
            assert!((*ctx).causes.is_empty());
        }
    });
}

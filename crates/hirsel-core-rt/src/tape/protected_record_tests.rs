//! Synthetic calls exercise custody and tape encoding. Only the driver tests
//! invoke the linked protected kernel.
use super::*;
use crate::provide::hirsel_core_provide_random;
use hirsel_rt_host::{
    host_file,
    host_ops::hirsel_core_host_io,
    os::OsProvider,
    secret::{
        Made, hirsel_core_protected_invoke, hirsel_core_secret_drop,
        hirsel_core_secret_hmac_sha256, hirsel_core_secret_seal,
        protected::{Entry, observed as protected_observed},
        resolve,
        sink::MacTape,
    },
};
use hirsel_rt_kernel::{
    causes, context,
    steps::{hirsel_core_step_enter, hirsel_core_step_leave},
};
use std::ptr::{null, null_mut};

const SHARED_INPUT: [u8; 32] = [
    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f,
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f,
];
const SHARED_HEX: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const SHARED_B64: &str = "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8=";
// RFC 5869 HKDF-SHA256(salt = "byte salt", ikm = SHARED_INPUT, info = "info", len = 24).
const DERIVED_PRK_HEX: &str = "53c8663008c57485017384451899e98de83a7a7ab5b063a9c0a1e8fda6e8d74f";
const DERIVED_OKM_HEX: &str = "40ada6ea88cc5e0c0b61102b7c3114cb0795f1e669e814b3";
const DERIVED_OKM_B64: &str = "QK2m6ojMXgwLYRArfDEUyweV8eZp6BSz";
// Independent HMAC-SHA256("check") under DERIVED_OKM.
const EXPECTED_MAC_TAG: [u8; 32] = [
    124, 59, 165, 237, 151, 193, 202, 86, 45, 156, 73, 234, 149, 210, 210, 84, 175, 92, 244, 30,
    88, 30, 58, 173, 123, 29, 100, 130, 37, 202, 240, 20,
];
const HKDF_CANONICAL_MODE: u8 = 0x80;
const KEM_SHARED_ORIGIN_KIND: u8 = 8;
const DERIVED_ORIGIN_KIND: u8 = 2;

fn ro_view(bytes: &[u8]) -> Buffer {
    Buffer {
        data: bytes.as_ptr().cast_mut(),
        len: bytes.len(),
        capacity: 0,
    }
}

fn observed_delta(start: [u64; 4]) -> [u64; 4] {
    let end = protected_observed();
    std::array::from_fn(|i| end[i] - start[i])
}

#[path = "../../tests/protected/fixtures.rs"]
mod fixtures;
use fixtures::invoke_fixture;

fn derivation() -> (hirsel_core_net::protected::Inventory, Entry) {
    let (table, entry) = fixtures::ordinary();
    (
        table,
        Entry {
            scratch: 192,
            ..entry
        },
    )
}

unsafe fn refuse_derivation(
    context: *mut hirsel_rt_kernel::Context,
    entry: &Entry,
    parent: u64,
    len: u64,
    uses: &[u8],
) -> Outcome {
    let (table, _) = derivation();
    unsafe {
        invoke_fixture(
            &table,
            |_| panic!("refusal entered kernel"),
            context,
            entry,
            &[parent],
            0,
            &ro_view(b"byte salt"),
            &ro_view(b"info"),
            len,
            &ro_view(uses),
            null(),
            null_mut(),
            2,
        )
    }
}

// Supply a known result without calculating a KDF in Rust.
unsafe fn deliver_vector(
    context: *mut hirsel_rt_kernel::Context,
    parent: u64,
    live: Option<(&[u8; 32], &str)>,
) -> Outcome {
    let start = protected_observed();
    let (table, entry) = derivation();
    let vector = live.map(|(source, output)| (source, unhex(output)));
    unsafe {
        let child = invoke_fixture(
            &table,
            |views| {
                let (source, output) = vector.as_ref().expect("replay never enters the body");
                assert_eq!(views.len(), 6);
                assert_eq!(
                    [
                        views[0].len,
                        views[1].len,
                        views[2].len,
                        views[3].len,
                        views[4].len,
                        views[5].len
                    ],
                    [32, 0, 9, 4, 192, 24]
                );
                assert_eq!(std::slice::from_raw_parts(views[0].data, 32), *source);
                std::slice::from_raw_parts_mut(views[5].data, 24).copy_from_slice(output);
                0
            },
            context,
            &entry,
            &[parent],
            0,
            &ro_view(b"byte salt"),
            &ro_view(b"info"),
            24,
            &ro_view(b"mac"),
            null(),
            null_mut(),
            5,
        );
        assert_eq!(observed_delta(start), [u64::from(live.is_some()), 0, 1, 1]);
        child
    }
}

unsafe fn framing_seal_private(
    context: *mut hirsel_rt_kernel::Context,
    shared: &[u8; 32],
    site: u64,
) -> Outcome {
    let (table, entry) = fixtures::seal();
    unsafe {
        invoke_fixture(
            &table,
            |views| {
                assert_eq!(
                    [views[0].len, views[1].len, views[4].len, views[5].len],
                    [32, 0, 0, 32]
                );
                std::ptr::copy_nonoverlapping(views[0].data, views[5].data, 32);
                0
            },
            context,
            &entry,
            &[],
            0,
            null(),
            null(),
            0,
            null(),
            &ro_view(shared),
            null_mut(),
            site,
        )
    }
}

unsafe fn framing_draw(
    context: *mut hirsel_rt_kernel::Context,
    random: u64,
    out: &mut Buffer,
    len: u64,
    site: u64,
) -> Outcome {
    let (table, entry) = fixtures::fixture(&format!("3 {len} {len} 0 - - 0"));
    unsafe {
        invoke_fixture(
            &table,
            |views| {
                assert_eq!(views[1].len as u64, len);
                assert_eq!(views[5].len as u64, len);
                std::ptr::copy_nonoverlapping(views[1].data, views[5].data, len as usize);
                0
            },
            context,
            &entry,
            &[],
            random,
            null(),
            null(),
            0,
            null(),
            null(),
            out,
            site,
        )
    }
}

#[test]
fn shared_secret_frame_records_canonical_derivation_and_replays_without_loans() {
    assert_eq!(format::FORMAT, 36);
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());

    for mode in [Mode::Record, Mode::Replay] {
        in_task(mode == Mode::Record, &mut |context| {
            // SAFETY: the root task pins the tape store, host files, and carriers.
            unsafe {
                let (provider, handle) = store.dir();
                let dir = Inner { provider, handle };
                let input = match mode {
                    Mode::Record => TapeInput::Record {
                        dir,
                        name: b"t",
                        header: &h,
                    },
                    Mode::Replay => TapeInput::Replay(ReplayInput::open(dir, b"t").unwrap()),
                };
                let (tape, _) = Tape::open_with_startup(REVISION, input, &expect()).unwrap();
                hirsel_rt_kernel::tasks::attach_tape(tape.group());
                let before = (*context).available();

                let replay_dummy = [0xffu8; 32];
                let shared_bytes = if mode == Mode::Record {
                    &SHARED_INPUT
                } else {
                    &replay_dummy
                };
                let seal_start = protected_observed();
                let parent = framing_seal_private(context, shared_bytes, 1);
                assert_eq!(parent.error, IoError::OK);
                assert_eq!(observed_delta(seal_start), [1, 0, 1, 1]);
                assert_eq!((*context).available(), before - 64);
                {
                    let resolved_parent = resolve(context, parent.value);
                    assert!(matches!(resolved_parent.origin.made, Made::KemShared(0)));
                    assert!(resolved_parent.origin.opaque());
                }

                let counted = Counted::new(None);
                (*host_file::files(context)).secret_mac_tape =
                    Some(MacTape::new(counted.provider(), 0));
                let refuse_start = protected_observed();
                let unqualified = Entry {
                    component_length: 0,
                    ..fixtures::seal().1
                };
                assert_eq!(
                    hirsel_core_protected_invoke(
                        context,
                        &unqualified,
                        null(),
                        0,
                        0,
                        null(),
                        null(),
                        0,
                        null(),
                        &ro_view(shared_bytes),
                        null_mut(),
                        2,
                    )
                    .error
                    .tag,
                    1
                );
                let entry = derivation().1;
                for refused_entry in [
                    Entry {
                        component_length: 0,
                        ..derivation().1
                    },
                    Entry {
                        contract_id: [0; 32],
                        ..derivation().1
                    },
                ] {
                    let refused =
                        refuse_derivation(context, &refused_entry, parent.value, 24, b"mac");
                    assert_eq!(
                        (
                            refused.status,
                            refused.error.tag,
                            refused.value,
                            refused.written
                        ),
                        (0, 1, 0, 0)
                    );
                }
                for disallowed in [
                    b"sign(ed25519)".as_slice(),
                    b"seed(ed25519)",
                    b"wrap",
                    b"tls_send(alpha.test)",
                    b"mtls_client_id(alpha.test)",
                ] {
                    let refused = refuse_derivation(context, &entry, parent.value, 24, disallowed);
                    assert_eq!((refused.status, refused.error.tag), (0, 1));
                }
                for len in [0, 15, 8161] {
                    let refused = refuse_derivation(context, &entry, parent.value, len, b"mac");
                    assert_eq!((refused.status, refused.error.tag), (0, 1));
                }
                let narrowed = hirsel_core_secret_seal(context, &view(b""), &view(b"mac"), 3);
                assert_eq!(narrowed.error, IoError::OK);
                let refused = refuse_derivation(context, &entry, narrowed.value, 24, b"mac");
                assert_eq!((refused.status, refused.error.tag), (0, 1));
                hirsel_core_secret_drop(context, narrowed.value);
                assert_eq!(observed_delta(refuse_start), [0; 4]);
                let mut tag = [0x55u8; 32];
                assert_eq!(
                    hirsel_core_secret_hmac_sha256(
                        context,
                        parent.value,
                        &view(b"check"),
                        tag.as_mut_ptr(),
                        4,
                    )
                    .error
                    .tag,
                    1
                );
                assert_eq!(tag, [0x55u8; 32]);
                assert_eq!((*context).available(), before - 64);
                assert_eq!(counted.calls.get(), 0);

                (*host_file::files(context)).secret_mac_tape = Some(tape.secret_mac());
                let live = (mode == Mode::Record).then_some((&SHARED_INPUT, DERIVED_OKM_HEX));
                let child = deliver_vector(context, parent.value, live);
                assert_eq!(child.error, IoError::OK);
                assert_eq!((*context).available(), before - 64 - 56);
                {
                    let resolved_child = resolve(context, child.value);
                    assert!(resolved_child.origin.opaque());
                    assert_eq!(resolved_child.bytes.is_some(), mode == Mode::Record);
                }

                let signed = hirsel_core_secret_hmac_sha256(
                    context,
                    child.value,
                    &view(b"check"),
                    tag.as_mut_ptr(),
                    6,
                );
                assert_eq!(signed.error, IoError::OK);
                assert_eq!(tag, EXPECTED_MAC_TAG);

                hirsel_core_secret_drop(context, child.value);
                // Capacity refusal is a scheduler event. Keep it after the pinned delivery.
                (*host_file::files(context)).secret_mac_tape =
                    Some(MacTape::new(counted.provider(), 0));
                let capacity_start = protected_observed();
                (*context).limit_enter(55).unwrap();
                let refused = refuse_derivation(context, &entry, parent.value, 24, b"mac");
                assert_eq!(
                    (refused.error.tag, refused.value, refused.written),
                    (2, 56, 55)
                );
                assert_eq!((*context).available(), 55);
                (*context).limit_exit();
                assert_eq!(observed_delta(capacity_start), [0; 4]);
                assert_eq!(counted.calls.get(), 0);
                (*host_file::files(context)).secret_mac_tape = Some(tape.secret_mac());
                hirsel_core_secret_drop(context, parent.value);
                assert_eq!((*context).available(), before);
                tape.end(&Ending::returned(&[])).unwrap();
            }
        });

        if mode == Mode::Record {
            let bytes = store.file();
            // Header block payload starts at byte 20 with little-endian FORMAT (36).
            assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), format::FORMAT);
            let frames = tape_frames(bytes);
            let kdf_ops: Vec<_> = frames
                .iter()
                .filter_map(|frame| match frame {
                    Frame::Op {
                        op: SECRET_KDF,
                        object,
                        args,
                        out,
                        ..
                    } => Some((*object, args, out)),
                    _ => None,
                })
                .collect();
            assert_eq!(kdf_ops.len(), 1);
            let (kdf_object, kdf_args, kdf_out) = kdf_ops[0];
            assert_eq!(kdf_object, 0);
            assert_eq!(kdf_out.status, Status::Ok);
            // The first operation commits at event 1 and delivers at event 2.
            assert_eq!(kdf_out.value, 2);
            assert!(kdf_out.payload.is_empty());

            // All lengths and ordinals here fit a single LEB128 byte.
            let head = [
                HKDF_CANONICAL_MODE,
                KEM_SHARED_ORIGIN_KIND,
                0,
                0,
                0,
                0,
                0,
                3,
                3,
                9,
                24,
            ];
            let args =
                |h: &[u8]| format::Args::of_parts(&[h, b"kdf", b"mac", b"byte salt", b"info"]);
            assert_eq!(*kdf_args, args(&head));
            assert_ne!(*kdf_args, args(&head[1..]));
            for (at, value) in [(0, 0x81), (1, 1), (6, 1), (10, 32)] {
                let mut changed = head;
                changed[at] = value;
                assert_ne!(*kdf_args, args(&changed));
            }

            let mac_ops: Vec<_> = frames
                .iter()
                .filter_map(|frame| match frame {
                    Frame::Op {
                        op: SECRET_MAC,
                        object,
                        args,
                        out,
                        ..
                    } => Some((*object, args, out)),
                    _ => None,
                })
                .collect();
            assert_eq!(mac_ops.len(), 1);
            let (mac_object, mac_args, mac_out) = mac_ops[0];
            assert_eq!(mac_object, 0);
            assert_eq!(mac_out.status, Status::Ok);
            assert_eq!(mac_out.payload.as_slice(), EXPECTED_MAC_TAG);
            assert_eq!(
                mac_args,
                &format::Args::of_parts(&[
                    &[0, DERIVED_ORIGIN_KIND, 0, 0, 0, 0, 2, 3, 5],
                    b"mac",
                    b"check",
                    b""
                ])
            );

            for absent in [
                &SHARED_INPUT[..],
                SHARED_HEX.as_bytes(),
                SHARED_B64.as_bytes(),
                &unhex(DERIVED_PRK_HEX),
                DERIVED_PRK_HEX.as_bytes(),
                b"U8hmMAjFdIUBc4RFGJnpjeg6enq1sGOpwKHo/abo108=",
                &unhex(DERIVED_OKM_HEX),
                DERIVED_OKM_HEX.as_bytes(),
                DERIVED_OKM_B64.as_bytes(),
            ] {
                assert_secret_absent(bytes, absent);
            }
        }
    }

    // A live delivery of the alternate vector must give a different tag.
    fixtures::guarded(check_live_alternate_vector);
}

fn check_live_alternate_vector() {
    let mut ctx = context::new(1 << 20);
    let mut files = host_file::Files::default();
    ctx.host_files = files.handle().into();
    causes::task_start(&mut ctx).unwrap();
    // SAFETY: context, host files, and buffers stay pinned through each call.
    unsafe {
        let dummy = [0xffu8; 32];
        let parent = framing_seal_private(&mut ctx, &dummy, 10);
        assert_eq!(parent.error, IoError::OK);
        let child = deliver_vector(
            &mut ctx,
            parent.value,
            Some((&dummy, "21006ca05f7c941f331de4786ebf806da87d06fb03e9aa2b")),
        );
        assert_eq!(child.error, IoError::OK);
        let mut dummy_tag = [0u8; 32];
        assert_eq!(
            hirsel_core_secret_hmac_sha256(
                &mut ctx,
                child.value,
                &view(b"check"),
                dummy_tag.as_mut_ptr(),
                12,
            )
            .error,
            IoError::OK
        );
        assert_ne!(dummy_tag, EXPECTED_MAC_TAG);
        hirsel_core_secret_drop(&mut ctx, child.value);
        hirsel_core_secret_drop(&mut ctx, parent.value);
        files.close_all(&mut ctx);
    }
}

#[test]
fn untaped_private_entropy_refuses_pre_draw_under_record_and_replay() {
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    let mut recorded_tag = [0u8; 32];

    for mode in [Mode::Record, Mode::Replay] {
        in_task(mode == Mode::Record, &mut |context| {
            // SAFETY: the root task pins providers, host files, and carriers.
            unsafe {
                let (provider, handle) = store.dir();
                let dir = Inner { provider, handle };
                let input = match mode {
                    Mode::Record => TapeInput::Record {
                        dir,
                        name: b"t",
                        header: &h,
                    },
                    Mode::Replay => TapeInput::Replay(ReplayInput::open(dir, b"t").unwrap()),
                };
                let (tape, _) = Tape::open_with_startup(REVISION, input, &expect()).unwrap();
                hirsel_rt_kernel::tasks::attach_tape(tape.group());
                let files = &mut *host_file::files(context);
                files.secret_mac_tape = Some(tape.secret_mac());

                let mut os = OsProvider::from_streams(None, None);
                let live_os_random = files.registry.grant(os.provider(), 0);
                let counted_os = Counted::new(Some(os.provider()));
                let (taped_provider, taped_handle) = tape
                    .on_tape(format::BareGrant::Random, (counted_os.provider(), 0))
                    .unwrap();
                let taped_random = files.registry.grant(taped_provider, taped_handle);
                let virtual_random = hirsel_core_provide_random(context, 42, 1).value;
                let control_random = hirsel_core_provide_random(context, 42, 2).value;

                let before = (*context).available();
                let obs_start = protected_observed();
                let mut bound = hirsel_rt_kernel::steps::Slot::new();
                assert!(hirsel_core_step_enter(context, bound.get(), 100));

                for random in [live_os_random, taped_random, virtual_random] {
                    let mut sentinel = [0x5au8; 32];
                    let mut out = Buffer {
                        data: sentinel.as_mut_ptr(),
                        len: 0,
                        capacity: sentinel.len(),
                    };
                    let refused = framing_draw(context, random, &mut out, 32, 3);
                    assert_eq!(
                        (
                            refused.status,
                            refused.error.tag,
                            refused.value,
                            refused.written
                        ),
                        (0, 1, 0, 0)
                    );
                    assert_eq!((out.len, sentinel), (0, [0x5au8; 32]));
                }
                let mut bad_buf = [0xa5u8; 10];
                let mut bad_out = Buffer {
                    data: bad_buf.as_mut_ptr(),
                    len: 1,
                    capacity: bad_buf.len(),
                };
                let refused_bad_shape = framing_draw(context, live_os_random, &mut bad_out, 32, 4);
                assert_eq!(
                    (
                        refused_bad_shape.status,
                        refused_bad_shape.error.tag,
                        refused_bad_shape.value,
                        refused_bad_shape.written,
                    ),
                    (0, 1, 0, 0)
                );
                assert_eq!((bad_out.len, bad_buf), (1, [0xa5u8; 10]));

                for (form, witness, result) in [(1, 32, 64), (2, 0, 32)] {
                    let entry = Entry {
                        form,
                        witness,
                        input_count: 1,
                        result,
                        record: 0,
                        ..fixtures::seal().1
                    };
                    let mut sentinel = [0xc3u8; 64];
                    let mut out = Buffer {
                        data: sentinel.as_mut_ptr(),
                        len: 0,
                        capacity: sentinel.len(),
                    };
                    let refused = hirsel_core_protected_invoke(
                        context,
                        &entry,
                        &0,
                        1,
                        live_os_random,
                        null(),
                        null(),
                        0,
                        null(),
                        null(),
                        &mut out,
                        4,
                    );
                    assert_eq!(
                        (
                            refused.status,
                            refused.error.tag,
                            refused.value,
                            refused.written
                        ),
                        (0, 1, 0, 0)
                    );
                    assert_eq!((out.len, sentinel), (0, [0xc3u8; 64]));
                }

                assert_eq!(observed_delta(obs_start), [0, 0, 0, 0]);
                assert_eq!(counted_os.calls.get(), 0);
                assert_eq!((*context).available(), before);
                assert_eq!(hirsel_rt_kernel::steps::remaining(&*context), Some(100));
                hirsel_core_step_leave(context);

                // Virtual Random cursor stayed untouched across the refused draws.
                let mut next = [0u8; 8];
                let mut control = [0u8; 8];
                let mut next_buf = Buffer {
                    data: next.as_mut_ptr(),
                    len: 0,
                    capacity: next.len(),
                };
                let mut control_buf = Buffer {
                    data: control.as_mut_ptr(),
                    len: 0,
                    capacity: control.len(),
                };
                assert_eq!(
                    hirsel_core_host_io(context, RANDOM, virtual_random, &mut next_buf, 0, 5).error,
                    IoError::OK
                );
                assert_eq!(
                    hirsel_core_host_io(context, RANDOM, control_random, &mut control_buf, 0, 6)
                        .error,
                    IoError::OK
                );
                assert_eq!(next, control);

                // Surrounding supported secret operations stay in lockstep and replay Sealed.
                let mut raw = [0x33u8; 16];
                let sealed = hirsel_core_secret_seal(
                    context,
                    &Buffer {
                        data: raw.as_mut_ptr(),
                        len: raw.len(),
                        capacity: raw.len(),
                    },
                    &view(b"mac"),
                    7,
                );
                assert_eq!(sealed.error, IoError::OK);
                let mut tag = [0u8; 32];
                assert_eq!(
                    hirsel_core_secret_hmac_sha256(
                        context,
                        sealed.value,
                        &view(b"surrounding"),
                        tag.as_mut_ptr(),
                        8,
                    )
                    .error,
                    IoError::OK
                );
                if mode == Mode::Record {
                    recorded_tag = tag;
                } else {
                    assert_eq!(tag, recorded_tag);
                }
                hirsel_core_secret_drop(context, sealed.value);
                assert_eq!((*context).available(), before);
                tape.end(&Ending::returned(&[])).unwrap();
            }
        });
    }

    let frames = tape_frames(store.file());
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, Frame::Op { op: RANDOM, .. } | Frame::Issue { .. }))
    );
    assert_eq!(
        frames
            .iter()
            .filter(|frame| matches!(frame, Frame::Op { op: SECRET_MAC, .. }))
            .count(),
        1
    );
}

#[test]
fn untaped_private_entropy_blocks_direct_tape_fixture_and_allows_unrecorded_os_draw() {
    fixtures::guarded(check_direct_tape_and_live_draw);
}

fn check_direct_tape_and_live_draw() {
    let mut ctx = context::new(1 << 20);
    let mut os = OsProvider::from_streams(None, None);
    let mut files = host_file::Files::default();
    ctx.host_files = files.handle().into();
    causes::task_start(&mut ctx).unwrap();
    let os_random = files.registry.grant(os.provider(), 0);
    let counted = Counted::new(Some(os.provider()));
    let counted_random = files.registry.grant(counted.provider(), 0);

    // SAFETY: context, files, providers, and buffers stay pinned through each call.
    unsafe {
        // Outside a scheduled unit task, installed `secret_mac_tape` triggers pre-draw refusal.
        files.secret_mac_tape = Some(MacTape::new(crate::tape::test_taped_provider(), 0));
        let before = ctx.available();
        let obs_start = protected_observed();
        let mut sentinel = [0x77u8; 64];
        let mut out = Buffer {
            data: sentinel.as_mut_ptr(),
            len: 0,
            capacity: sentinel.len(),
        };
        let refused = framing_draw(&mut ctx, os_random, &mut out, 64, 0);
        assert_eq!(
            (
                refused.status,
                refused.error.tag,
                refused.value,
                refused.written
            ),
            (0, 1, 0, 0)
        );
        assert_eq!((out.len, sentinel), (0, [0x77u8; 64]));
        assert_eq!(ctx.available(), before);
        assert_eq!(
            framing_draw(&mut ctx, counted_random, &mut out, 64, 1)
                .error
                .tag,
            1
        );
        assert_eq!(counted.calls.get(), 0);
        assert_eq!(observed_delta(obs_start), [0, 0, 0, 0]);

        files.secret_mac_tape = None;
        let drawn64 = framing_draw(&mut ctx, os_random, &mut out, 64, 2);
        assert_eq!(
            (drawn64.error, drawn64.value, out.len),
            (IoError::OK, 64, 64)
        );

        assert_eq!(observed_delta(obs_start), [0, 1, 1, 1]);
        let mut buf32 = [0u8; 32];
        let mut out32 = Buffer {
            data: buf32.as_mut_ptr(),
            len: 0,
            capacity: buf32.len(),
        };
        let drawn32 = framing_draw(&mut ctx, os_random, &mut out32, 32, 3);
        assert_eq!(
            (drawn32.error, drawn32.value, out32.len),
            (IoError::OK, 32, 32)
        );
        assert_eq!(observed_delta(obs_start), [0, 2, 2, 2]);

        let bad_start = protected_observed();
        let mut bad = [0u8; 16];
        let mut bad_out = Buffer {
            data: bad.as_mut_ptr(),
            len: 0,
            capacity: bad.len(),
        };
        assert_eq!(
            framing_draw(&mut ctx, os_random, &mut bad_out, 32, 4)
                .error
                .tag,
            2
        );
        assert_eq!(observed_delta(bad_start), [0, 0, 0, 0]);
        files.close_all(&mut ctx);
    }
}

#[path = "protected_contract_tests.rs"]
mod contracts;

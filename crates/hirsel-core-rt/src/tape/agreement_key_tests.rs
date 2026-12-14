//! Ecosystem Decision 7 through the host seam: a reusable agreement key's
//! borrowed agreements, the registry entries its ticket keeps, and the
//! record and replay refusals that keep it off tape.
use super::*;
use crate::provide::random::hirsel_core_provide_random_tape;
use hirsel_core_net::{
    SecretGrant, key_agreement::AGREEMENT_KEY_CHARGE, packet_epoch::SCHEDULE_CHARGE,
};
use hirsel_rt_host::{
    host_file,
    media::{
        agreement::hirsel_core_schedule_tls13,
        agreement_key::{hirsel_core_secret_agree_with, hirsel_core_secret_agreement_key},
        hirsel_core_media_drop,
    },
    secret::{
        MAC_PROVIDER, hirsel_core_secret_drop, hirsel_core_secret_hmac_sha256,
        key_share::hirsel_core_secret_key_share,
    },
};

const REGISTRY: u64 = 48;
const DENIED: u8 = 1;
const INVALID: u8 = 2;
const CAPACITY: u8 = 4;

// RFC 7748 §6.1.
const ALICE: &str = "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a";
const ALICE_PUBLIC: &str = "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a";
const BOB_PUBLIC: &str = "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f";
const SHARED: &str = "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742";

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn view(bytes: &[u8]) -> Buffer {
    Buffer {
        data: bytes.as_ptr().cast_mut(),
        len: bytes.len(),
        capacity: bytes.len(),
    }
}

fn secret_size() -> u64 {
    SecretGrant::logical_size(0, 32).unwrap()
}

/// # Safety
/// A running context with no tape attached.
unsafe fn available(context: *mut hirsel_rt_kernel::Context) -> u64 {
    unsafe { (*context).current.available() }
}

/// A host key share, which can still request every use until it ends.
unsafe fn host_share(context: *mut hirsel_rt_kernel::Context) -> u64 {
    unsafe {
        let random = (*host_file::files(context)).registry.grant(MAC_PROVIDER, 0);
        let mut point = [0; 32];
        let mut public = Buffer {
            data: point.as_mut_ptr(),
            len: 0,
            capacity: 32,
        };
        let share = hirsel_core_secret_key_share(context, random, 0, &mut public, 1);
        assert_eq!(share.error, IoError::OK);
        share.value
    }
}

/// A host reusable key; its public key is the returned bytes.
unsafe fn host_key(context: *mut hirsel_rt_kernel::Context) -> (u64, [u8; 32]) {
    unsafe {
        let random = (*host_file::files(context)).registry.grant(MAC_PROVIDER, 0);
        let mut point = [0; 32];
        let mut public = Buffer {
            data: point.as_mut_ptr(),
            len: 0,
            capacity: 32,
        };
        let key = hirsel_core_secret_agreement_key(context, random, 0, &mut public, 2);
        assert_eq!((key.error, public.len), (IoError::OK, 32));
        (key.value, point)
    }
}

// The key survives each borrow, so each completion releases its own entry
// when no earlier share is outstanding: the payer holds only the key and its
// results. Refusals after the borrow charge nothing and leave the key usable.
#[test]
fn borrowed_agreements_keep_the_key_and_release_their_entries_at_completion() {
    in_task(false, &mut |context| {
        // SAFETY: the root task pins every carrier through each call.
        unsafe {
            let scalar = hex(ALICE);
            let random = hirsel_core_provide_random_tape(context, &view(&scalar), 1);
            assert_eq!(random.error, IoError::OK);
            let start = available(context);

            let mut bytes = [0xa5; 34];
            let mut public = Buffer {
                data: bytes.as_mut_ptr(),
                len: 1,
                capacity: 32,
            };
            let short = hirsel_core_secret_agreement_key(context, random.value, 0, &mut public, 2);
            assert_eq!(
                (short.error.tag, short.value, short.written),
                (CAPACITY, 32, 31)
            );
            assert_eq!((public.len, available(context)), (1, start));
            public.capacity = 33;
            let key = hirsel_core_secret_agreement_key(context, random.value, 0, &mut public, 2);
            assert_eq!((key.error, public.len), (IoError::OK, 33));
            assert_eq!(
                (bytes[0], &bytes[1..33], bytes[33]),
                (0xa5, &hex(ALICE_PUBLIC)[..], 0xa5)
            );
            let keyed = start - AGREEMENT_KEY_CHARGE;
            assert_eq!(available(context), keyed);

            let peer = hex(BOB_PUBLIC);
            let mut expected = [0; 32];
            let tag = ring::hmac::sign(
                &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, &hex(SHARED)),
                b"m",
            );
            expected.copy_from_slice(tag.as_ref());
            let mut results = Vec::new();
            for borrow in 1..=2 {
                let agreed = hirsel_core_secret_agree_with(
                    context,
                    key.value,
                    &view(&peer),
                    &view(b"mac"),
                    3,
                );
                assert_eq!(agreed.error, IoError::OK);
                assert_eq!(available(context), keyed - borrow * secret_size());
                let mut out = [0; 32];
                let mac = hirsel_core_secret_hmac_sha256(
                    context,
                    agreed.value,
                    &view(b"m"),
                    out.as_mut_ptr(),
                    4,
                );
                assert_eq!(mac.error, IoError::OK);
                assert_eq!(out, expected);
                results.push(agreed.value);
            }
            let held = available(context);
            for (peer, uses) in [
                (&[0; 32][..], &b"mac"[..]),
                (&peer[..31], b"mac"),
                (&peer[..], b"tls_serve"),
            ] {
                let refused =
                    hirsel_core_secret_agree_with(context, key.value, &view(peer), &view(uses), 5);
                assert_eq!(refused.error.tag, INVALID);
                assert_eq!(available(context), held);
            }
            let again =
                hirsel_core_secret_agree_with(context, key.value, &view(&peer), &view(b"kdf"), 6);
            assert_eq!(again.error, IoError::OK);
            results.push(again.value);
            for result in results {
                hirsel_core_secret_drop(context, result);
            }
            assert_eq!(available(context), keyed);
            hirsel_core_media_drop(context, key.value);
            assert_eq!(available(context), start);
        }
    });
}

// Decision 7 in both directions. A share issued before a borrowed agreement
// can still request a schedule of its value, so the entry stays charged until
// that share ends. A key issued before a schedule can still request an
// ordinary agreement of its value, so the schedule's entry stays charged
// after the schedule itself is gone, until that key ends.
#[test]
fn earlier_tickets_keep_entries_until_they_end_and_then_refund_their_payer() {
    in_task(false, &mut |context| {
        // SAFETY: the root task pins every carrier through each call.
        unsafe {
            let peer = hex(BOB_PUBLIC);
            let start = available(context);
            let share = host_share(context);
            let (key, _) = host_key(context);
            let issued = start - 64 - AGREEMENT_KEY_CHARGE;
            assert_eq!(available(context), issued);
            let agreed =
                hirsel_core_secret_agree_with(context, key, &view(&peer), &view(b"kdf"), 3);
            assert_eq!(agreed.error, IoError::OK);
            assert_eq!(available(context), issued - secret_size() - REGISTRY);
            hirsel_core_secret_drop(context, agreed.value);
            assert_eq!(available(context), issued - REGISTRY);
            hirsel_core_media_drop(context, share);
            assert_eq!(available(context), start - AGREEMENT_KEY_CHARGE);
            hirsel_core_media_drop(context, key);
            assert_eq!(available(context), start);

            let (key, _) = host_key(context);
            let share = host_share(context);
            let hello = [0x5e; 32];
            let schedule =
                hirsel_core_schedule_tls13(context, 2, 0, 0, share, &view(&peer), &view(&hello), 4);
            assert_eq!(schedule.error, IoError::OK);
            let keyed = start - AGREEMENT_KEY_CHARGE;
            assert_eq!(available(context), keyed - SCHEDULE_CHARGE - REGISTRY);
            hirsel_core_media_drop(context, schedule.value);
            assert_eq!(available(context), keyed - REGISTRY);
            hirsel_core_media_drop(context, key);
            assert_eq!(available(context), start);
        }
    });
}

// A Unit's end hands the key's charge to its successor with the run's other
// key objects. No snapshot writes a key, so no crossing to a recorded Unit
// can carry one.
#[test]
fn a_key_is_handed_over_as_a_key_object_and_never_snapshotted() {
    in_task(false, &mut |context| {
        // SAFETY: the root task pins the key through the snapshot attempt.
        unsafe {
            let (key, _) = host_key(context);
            assert!(hirsel_rt_host::media::snapshot(key, None).is_err());
            let payer = (*context).current.payer();
            let handed = (*host_file::files(context))
                .registry
                .run_grants()
                .hand_over_for_test(payer);
            assert!(
                handed
                    .iter()
                    .any(|charge| charge.bytes() == AGREEMENT_KEY_CHARGE)
            );
            hirsel_core_media_drop(context, key);
        }
    });
}

// Recording and replay both refuse a reusable key before issue. No
// draw, charge, public byte or tape operation happens, a borrow refuses
// before it reads its handle, and the tape replays as recorded.
#[test]
fn recording_and_replay_refuse_reusable_keys_before_issue() {
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    for mode in [Mode::Record, Mode::Replay] {
        in_task(mode == Mode::Record, &mut |context| {
            // SAFETY: the root task and every public carrier remain pinned.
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
                let random = files.registry.grant(MAC_PROVIDER, 0);
                let before = (*context).current.available();
                let mut bytes = [0xa5; 33];
                let mut public = Buffer {
                    data: bytes.as_mut_ptr(),
                    len: 1,
                    capacity: 33,
                };
                let key = hirsel_core_secret_agreement_key(context, random, 0, &mut public, 5);
                assert_eq!((key.status, key.error.tag, key.value), (0, DENIED, 0));
                assert_eq!((public.len, bytes), (1, [0xa5; 33]));
                assert_eq!((*context).current.available(), before);
                let peer = hex(BOB_PUBLIC);
                let borrowed =
                    hirsel_core_secret_agree_with(context, 0, &view(&peer), &view(b"kdf"), 6);
                assert_eq!((borrowed.status, borrowed.error.tag), (0, DENIED));
                assert_eq!((*context).current.available(), before);
                tape.end(&Ending::returned(&[])).unwrap();
            }
        });
    }
    assert!(
        !tape_frames(store.file())
            .iter()
            .any(|frame| matches!(frame, Frame::Op { .. }))
    );
}

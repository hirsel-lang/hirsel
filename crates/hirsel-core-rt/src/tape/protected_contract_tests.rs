use super::*;
use hirsel_core_net::protected::Inventory;
use hirsel_rt_host::secret::designate;
use hirsel_rt_kernel::Context;
use zeroize::Zeroizing;

fn denied(o: Outcome, tag: u8) {
    assert_eq!(
        (o.status, o.error, o.value, o.written),
        (0, IoError { tag, code: 0 }, 0, 0)
    );
}

fn untaped_contracts(holders: usize, mut exercise: impl FnMut(*mut Context, bool)) {
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    for mode in [None, Some(Mode::Record), Some(Mode::Replay)] {
        in_task(mode == Some(Mode::Record), &mut |context| {
            // SAFETY: the task pins the store and host files until the tape ends.
            unsafe {
                let tape = mode.map(|mode| {
                    let (tape, _) =
                        Tape::open(REVISION, store.dir(), b"t", mode, &h, &expect()).unwrap();
                    (*host_file::files(context)).secret_mac_tape = Some(tape.secret_mac());
                    tape
                });
                let start = protected_observed();
                let before = (*context).available();
                let mut bound = hirsel_rt_kernel::steps::Slot::new();
                assert!(hirsel_core_step_enter(context, bound.get(), 100));
                exercise(context, tape.is_some());
                assert_eq!((*context).available(), before);
                if tape.is_some() {
                    assert_eq!(observed_delta(start), [0; 4]);
                    assert_eq!(hirsel_rt_kernel::steps::remaining(&*context), Some(100));
                }
                hirsel_core_step_leave(context);
                if let Some(tape) = tape {
                    tape.end(&Ending::returned(&[])).unwrap();
                }
            }
        });
    }
    let frames = tape_frames(store.file());
    assert_eq!(frames.len(), holders + 1);
    for (i, frame) in frames[..holders].iter().enumerate() {
        assert_eq!(
            frame,
            &Frame::Take {
                gap: 0,
                point: TakePoint::Operation,
                count: i as u64 + 1,
                body: TakeBody::encode(&Arrival::Refund(Credit {
                    counted: true,
                    limit: 0,
                    amount: 32
                })),
            }
        );
    }
    assert!(matches!(frames[holders], Frame::End { gap: 0, .. }));
}

unsafe fn install(
    context: *mut Context,
    table: &Inventory,
    entry: &Entry,
    right: &str,
    len: usize,
) -> u64 {
    let text = format!(
        "{}:{right}",
        hirsel_core_ids::hex::encode(&entry.contract_id)
    );
    let policy = SecretPolicy::Protected(table.parse_rights(&text).unwrap());
    let grant = Granted::embedded_material(policy, 0, Zeroizing::new(vec![0xa7; len])).unwrap();
    let key = unsafe { designate(context, grant.secret) };
    assert_eq!(key.error, IoError::OK);
    key.value
}

#[test]
fn two_authorized_operands_refuse_before_issue_on_both_tape_sides() {
    let (table, mut entry) = fixtures::fixture(
        "0 0 32 0 - exact_uses:3:32..32 2 left consume operator-provisioned 16 right mix operator-provisioned 24",
    );
    entry.steps = 3;
    untaped_contracts(2, |context, taped| {
        // SAFETY: designations and all buffers are pinned for the invocation.
        unsafe {
            let left = install(context, &table, &entry, "left:consume", 16);
            let right = install(context, &table, &entry, "right:mix", 24);
            let start = protected_observed();
            let child = invoke_fixture(
                &table,
                |views| {
                    assert!(!taped);
                    assert_eq!((views[0].len, views[1].len, views[6].len), (16, 24, 32));
                    views[6].data.write_bytes(0x5c, 32);
                    0
                },
                context,
                &entry,
                &[left, right],
                0,
                &view(b"salt"),
                &view(b"info"),
                32,
                &view(b"mac"),
                null(),
                null_mut(),
                1,
            );
            if taped {
                denied(child, 1);
            } else {
                assert_eq!(child.error, IoError::OK);
                assert_eq!(observed_delta(start), [2, 0, 1, 1]);
                assert_eq!(resolve(context, child.value).policy.text(), "mac");
                hirsel_core_secret_drop(context, child.value);
            }
            hirsel_core_secret_drop(context, left);
            hirsel_core_secret_drop(context, right);
        }
    });
}

#[test]
fn typed_creation_and_replacement_refuse_before_disclosure_in_a_tape_group() {
    let (table, combine, replace) = fixtures::pair();
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    for mode in [Mode::Record, Mode::Replay] {
        in_task(mode == Mode::Record, &mut |context| {
            // SAFETY: the task pins both synthetic components, the store and the carriers.
            unsafe {
                let initial = (*context).available();
                let left = install(context, &table, &combine, "left:mix", 1);
                let right = install(context, &table, &combine, "right:mix", 2);
                let mut public = [0x55; 4];
                let mut out = Buffer {
                    data: public.as_mut_ptr(),
                    len: 1,
                    capacity: public.len(),
                };
                let calls = std::cell::Cell::new(0);
                let invoke = |entry: &Entry, inputs: &[u64], out: &mut Buffer| {
                    invoke_fixture(
                        &table,
                        |views| {
                            calls.set(calls.get() + 1);
                            let result = views.last().unwrap();
                            assert_eq!(result.len, 4);
                            result.data.write_bytes(*views[0].data ^ 1, 3);
                            result.data.add(3).write(*views[inputs.len() + 1].data);
                            0
                        },
                        context,
                        entry,
                        inputs,
                        0,
                        &view(b"!"),
                        &view(b""),
                        0,
                        null(),
                        null(),
                        out,
                        7,
                    )
                };
                let child = invoke(&combine, &[left, right], &mut out);
                assert_eq!(child.error, IoError::OK);
                assert_eq!(
                    (calls.get(), out.len, public),
                    (1, 2, [0x55, b'!', 0x55, 0x55])
                );
                let (tape, _) =
                    Tape::open(REVISION, store.dir(), b"t", mode, &h, &expect()).unwrap();
                assert!((*host_file::files(context)).secret_mac_tape.is_none());
                let start = protected_observed();
                let before = (*context).available();
                denied(invoke(&combine, &[left, right], &mut out), 1);
                denied(invoke(&replace, &[child.value], &mut out), 1);
                assert_eq!(observed_delta(start), [0; 4]);
                assert_eq!((*context).available(), before);
                assert_eq!(
                    (calls.get(), out.len, public),
                    (1, 2, [0x55, b'!', 0x55, 0x55])
                );
                tape.end(&Ending::returned(&[])).unwrap();
                assert!(resolve(context, child.value).bytes.unwrap().as_slice() == [0xa6; 3]);
                let updated = invoke(&replace, &[child.value], &mut out);
                assert_eq!((updated.error, updated.value), (IoError::OK, 1));
                assert!(resolve(context, child.value).bytes.unwrap().as_slice() == [0xa7; 3]);
                assert_eq!(
                    (calls.get(), out.len, public),
                    (2, 3, [0x55, b'!', b'!', 0x55])
                );
                for key in [child.value, left, right] {
                    hirsel_core_secret_drop(context, key);
                }
                assert_eq!((*context).available(), initial);
            }
        });
    }
    assert!(matches!(
        tape_frames(store.file()).as_slice(),
        [Frame::End { gap: 0, .. }]
    ));
}

fn signer_contracts() -> (Inventory, Entry, Entry) {
    let sign_fields = "1 32 64 0 signature - 1 signer sign operator-provisioned 64";
    let (_, sign) = fixtures::fixture(sign_fields);
    let id = hirsel_core_ids::hex::encode(&sign.contract_id);
    let expand_fields = format!(
        "0 0 64 0 - exact:{id}:signer:sign:64..64 1 seed expand_seed operator-provisioned 32"
    );
    let meaning = "a".repeat(64);
    let fields = format!("{meaning} {expand_fields}");
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        format!("hirsel.protected-contract.v2\0{fields}").as_bytes(),
    );
    let expand = Entry {
        contract_id: digest.as_ref().try_into().unwrap(),
        form: 0,
        witness: 0,
        steps: 3,
        ..sign
    };
    let mut rows = [
        format!("{id} {meaning} {sign_fields}\n"),
        format!(
            "{} {fields}\n",
            hirsel_core_ids::hex::encode(&expand.contract_id)
        ),
    ];
    rows.sort();
    (
        Inventory::parse(rows.concat().leak()).unwrap(),
        expand,
        Entry { steps: 3, ..sign },
    )
}

#[test]
fn sr25519_result_contracts_refuse_before_issue_on_both_tape_sides() {
    let (table, expand, sign) = signer_contracts();
    let (read_table, mut read) =
        fixtures::fixture("2 0 32 0 public_key - 1 signer public_key operator-provisioned 64");
    read.steps = 3;
    untaped_contracts(3, |context, taped| {
        // SAFETY: the task owns the handles, entropy provider and output storage.
        unsafe {
            let seed = install(context, &table, &expand, "seed:expand_seed", 32);
            let signer = install(context, &table, &sign, "signer:sign", 64);
            let reader = install(context, &read_table, &read, "signer:public_key", 64);
            let mut os = OsProvider::from_streams(None, None);
            let random = (*host_file::files(context))
                .registry
                .grant(os.provider(), 0);
            let expand_seed = |out| {
                invoke_fixture(
                    &table,
                    |v| {
                        assert!(!taped);
                        assert_eq!((v[0].len, v[5].len), (32, 64));
                        v[5].data.write_bytes(0x59, 64);
                        0
                    },
                    context,
                    &expand,
                    &[seed],
                    0,
                    &view(b""),
                    &view(b""),
                    64,
                    &view(b""),
                    null(),
                    out,
                    1,
                )
            };
            let mut bytes = [0x77; 65];
            let mut out = Buffer {
                data: bytes.as_mut_ptr(),
                len: 1,
                capacity: bytes.len(),
            };
            let start = protected_observed();
            denied(expand_seed(&mut out), 1);
            assert_eq!((out.len, bytes), (1, [0x77; 65]));
            assert_eq!(observed_delta(start), [0; 4]);
            let expanded = expand_seed(null_mut());
            if taped {
                denied(expanded, 1);
            } else {
                assert_eq!(expanded.error, IoError::OK);
                let child = resolve(context, expanded.value);
                assert!(child.origin.opaque());
                assert_eq!(child.policy, resolve(context, signer).policy);
                assert_eq!(observed_delta(start), [1, 0, 1, 1]);
            }
            let public = |inventory: &Inventory, entry: &Entry, key, expected: &[u8], refusal| {
                let mut bytes = [0x77; 65];
                let mut out = Buffer {
                    data: bytes.as_mut_ptr(),
                    len: 1,
                    capacity: bytes.len(),
                };
                let start = protected_observed();
                let outcome = invoke_fixture(
                    inventory,
                    |v| {
                        assert!(!taped && refusal == 0);
                        assert_eq!(
                            (v[0].len, v[1].len, v[5].len),
                            (64, entry.witness as usize, expected.len())
                        );
                        std::ptr::copy_nonoverlapping(expected.as_ptr(), v[5].data, expected.len());
                        0
                    },
                    context,
                    entry,
                    &[key],
                    if entry.witness == 0 { 0 } else { random },
                    &view(b""),
                    &view(b""),
                    0,
                    null(),
                    null(),
                    &mut out,
                    2,
                );
                if taped || refusal != 0 {
                    denied(outcome, if taped { 1 } else { refusal });
                    assert_eq!((out.len, bytes), (1, [0x77; 65]));
                    assert_eq!(observed_delta(start), [0; 4]);
                } else {
                    assert_eq!(
                        (outcome.error, outcome.value, out.len),
                        (IoError::OK, expected.len() as u64, expected.len() + 1)
                    );
                    let mut want = [0x77; 65];
                    want[1..out.len].copy_from_slice(expected);
                    assert_eq!(bytes, want);
                    assert_eq!(
                        observed_delta(start),
                        [1, u64::from(entry.witness != 0), 1, 1]
                    );
                }
            };
            public(&table, &sign, seed, &[], 2);
            public(&table, &sign, reader, &[], 1);
            public(&read_table, &read, signer, &[], 1);
            public(&table, &sign, signer, &[0x61; 64], 0);
            public(&read_table, &read, reader, &[0x32; 32], 0);
            if !taped {
                public(&table, &sign, expanded.value, &[0x61; 64], 0);
                hirsel_core_secret_drop(context, expanded.value);
            }
            for key in [seed, signer, reader] {
                hirsel_core_secret_drop(context, key);
            }
        }
    });
}

#[test]
fn format_36_derivation_replay_checks_evidence_before_consuming_the_delivery() {
    assert_eq!(format::FORMAT, 36);
    let success = include_bytes!("testdata/derived-tape.bin").as_slice();
    let corrupt = include_bytes!("testdata/derived-error.bin").as_slice();
    let (table, entry) = derivation();
    let qualified = fixtures::Component(entry, [0x5a; 32]);
    let receipt = qualified.receipt(&table);
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    for (mode, bytes, expected) in [
        (Mode::Record, success, Ok(())),
        (Mode::Replay, success, Ok(())),
        (Mode::Replay, corrupt, Err(Fault::Corrupt)),
    ] {
        let record = mode == Mode::Record;
        let mut store = if record {
            Box::<Store>::default()
        } else {
            Store::with(bytes)
        };
        in_task(record, &mut |context| {
            // SAFETY: the task pins the component, header and store through delivery.
            unsafe {
                let (tape, _) =
                    Tape::open(REVISION, store.dir(), b"t", mode, &h, &expect()).unwrap();
                (*host_file::files(context)).secret_mac_tape = Some(tape.secret_mac());
                let parent = if record {
                    framing_seal_private(context, &SHARED_INPUT, 1)
                } else {
                    designate(
                        context,
                        Secret::new(
                            Origin::root(Made::KemShared(0)),
                            SecretPolicy::parse("kdf").unwrap(),
                            None,
                            None,
                        ),
                    )
                };
                assert_eq!(parent.error, IoError::OK);
                let before = (*context).available();
                let component = qualified;
                let call = |component: &fixtures::Component, evidence| {
                    hirsel_rt_host::secret::protected::invoke_fixture(
                        &table,
                        evidence,
                        |v| {
                            assert!(record, "private body executed on replay");
                            assert_eq!(v[5].len, 24);
                            std::slice::from_raw_parts_mut(v[5].data, 24)
                                .copy_from_slice(&unhex(DERIVED_OKM_HEX));
                            0
                        },
                        context,
                        std::ptr::from_ref(component).cast(),
                        &[parent.value],
                        0,
                        &view(b"byte salt"),
                        &view(b"info"),
                        24,
                        &view(b"mac"),
                        null(),
                        null_mut(),
                        5,
                    )
                };
                let start = protected_observed();
                denied(call(&component, ""), 1);
                let mut changed = component;
                changed.1[0] ^= 1;
                denied(call(&changed, &receipt), 1);
                assert_eq!(observed_delta(start), [0; 4]);
                assert_eq!((*context).available(), before);
                let child = call(&component, &receipt);
                if expected.is_ok() {
                    assert_eq!(child.error, IoError::OK);
                    assert_eq!(observed_delta(start), [u64::from(record), 0, 1, 1]);
                    let key = resolve(context, child.value);
                    assert_eq!(key.bytes.is_some(), record);
                    assert!(key.origin.opaque());
                    assert!(matches!(key.origin.made, Made::Derived { ordinal: 2, .. }));
                    assert_eq!(key.policy.text(), "mac");
                    drop(key);
                    hirsel_core_secret_drop(context, child.value);
                } else {
                    denied(child, 1);
                    assert_eq!(observed_delta(start), [0, 0, 0, 1]);
                }
                assert_eq!((*context).available(), before);
                assert_eq!(tape.end(&Ending::returned(&[])), expected);
                hirsel_core_secret_drop(context, parent.value);
            }
        });
        assert_eq!(store.file(), bytes);
    }
}

#[test]
fn recorded_restriction_requires_fresh_evidence_and_replays_without_a_loan() {
    let (original, root) = derivation();
    let meaning = "10a3ac31a43a006e88a836b64328cd875026331f53333b1706708c3b6fa5eda4";
    let fields = format!("{meaning} 0 0 32 1 - exact_uses:3:32..32 1 ikm kdf existing 0");
    let digest = ring::digest::digest(
        &ring::digest::SHA256,
        format!("hirsel.protected-contract.v2\0{fields}").as_bytes(),
    );
    let entry = Entry {
        contract_id: digest.as_ref().try_into().unwrap(),
        result: 32,
        ..root
    };
    let mut rows = [
        format!(
            "{} {meaning} 0 0 0 1 - inherit_narrowed 1 ikm kdf existing 0\n",
            hirsel_core_ids::hex::encode(&root.contract_id)
        ),
        format!(
            "{} {fields}\n",
            hirsel_core_ids::hex::encode(&entry.contract_id)
        ),
    ];
    rows.sort();
    let extended = Inventory::parse(rows.concat().leak()).unwrap();
    let component = fixtures::Component(entry, [0x51; 32]);
    let stale = component.receipt(&original);
    let current = component.receipt(&extended);
    let mut store = Store::default();
    let mut h = header(REVISION);
    h.kind = TapeKind::Run(Grants::default());
    for mode in [Mode::Record, Mode::Replay] {
        let live = mode == Mode::Record;
        in_task(live, &mut |context| {
            // SAFETY: the task pins the component, store and carriers until delivery.
            unsafe {
                let (tape, _) =
                    Tape::open(REVISION, store.dir(), b"t", mode, &h, &expect()).unwrap();
                (*host_file::files(context)).secret_mac_tape = Some(tape.secret_mac());
                // Designate the same parent on both sides so its refund matches.
                // Only the live designation has material to lend.
                let initial = (*context).available();
                let bytes = live.then(|| {
                    std::sync::Arc::new(hirsel_core_net::secret_aead::SecretBytes::new(
                        Zeroizing::new(SHARED_INPUT.to_vec()),
                    ))
                });
                let parent = designate(
                    context,
                    Secret::new(
                        Origin::root(Made::KemShared(0)),
                        SecretPolicy::parse("kdf").unwrap(),
                        bytes,
                        None,
                    ),
                );
                assert_eq!(parent.error, IoError::OK);
                let before = (*context).available();
                let start = protected_observed();
                let call = |receipt: &str, uses: &[u8], len| {
                    hirsel_rt_host::secret::protected::invoke_fixture(
                        &extended,
                        receipt,
                        |views| {
                            assert!(live, "replay entered the private body");
                            assert_eq!(views[5].len, 32);
                            views[5].data.write_bytes(0x5a, 32);
                            0
                        },
                        context,
                        std::ptr::from_ref(&component).cast(),
                        &[parent.value],
                        0,
                        &view(b"salt"),
                        &view(b"info"),
                        len,
                        &view(uses),
                        null(),
                        null_mut(),
                        5,
                    )
                };
                denied(call(&stale, b"mac", 32), 1);
                denied(call(&current, b"mac kdf", 32), 1);
                denied(call(&current, b"mac", 31), 1);
                assert_eq!(observed_delta(start), [0; 4]);
                assert_eq!((*context).available(), before);
                let child = call(&current, b"mac", 32);
                assert_eq!(child.error, IoError::OK);
                assert_eq!(observed_delta(start), [u64::from(live), 0, 1, 1]);
                let value = resolve(context, child.value);
                assert_eq!(value.policy.text(), "mac");
                assert!(value.origin.opaque());
                assert_eq!(value.bytes.is_some(), live);
                drop(value);
                hirsel_core_secret_drop(context, child.value);
                assert_eq!((*context).available(), before);
                hirsel_core_secret_drop(context, parent.value);
                assert_eq!((*context).available(), initial);
                tape.end(&Ending::returned(&[])).unwrap();
            }
        });
    }
}

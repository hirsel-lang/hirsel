mod parity;

use super::{
    AdmissionError, AdmissionLimits, AdmissionStore, ControlConnection, Limit, NativeSemantics,
    ObjectKey, ObjectKind, admit_local,
};
use crate::test_fixtures::admission::{Fixture, LARGE, identity, limits};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_compiler_id::IDENTITY as COMPILER;
use hirsel_core_ir::address::Binding;
use hirsel_core_ir::{FuncId, normal};
use std::collections::BTreeMap;
use std::os::unix::net::{UnixListener, UnixStream};
use std::thread;

fn from_modules(fields: &mut std::str::SplitTerminator<'_, char>) -> Fixture {
    use hirsel_core_ir::decode::DecodeBudget;
    let mut fixture = Fixture::new("entry");
    fixture.recipe.launch.root_limit = 4096;
    let mut addresses = BTreeMap::new();
    loop {
        let path = fields.next().unwrap();
        if path.is_empty() {
            break;
        }
        let name = path.strip_prefix("app@1/main/").unwrap();
        let module = hirsel_core_ir::text::parse(fields.next().unwrap()).unwrap_or_else(|e| {
            panic!("{path}: parse line {}: {}", e.line, e.message);
        });
        let row = fixture.module_body(name, module, vec![]);
        let bytes = &fixture.objects[&ObjectKey {
            kind: ObjectKind::Body,
            hash: row.body.hash,
        }];
        let decoded = normal::decode(bytes, &DecodeBudget::fixture().debit()).unwrap();
        let mut bindings = Vec::new();
        for i in 0..decoded.slots.len() {
            let id = decoded
                .slot_identity(i, &DecodeBudget::fixture().debit())
                .unwrap();
            bindings.push(Binding::External(addresses[&id]));
        }
        let address = fixture.group(&[(row, bindings)], 0);
        assert!(addresses.insert(identity(name), address).is_none());
    }
    fixture.recipe.exports[0].address = addresses[&identity("entry")];
    fixture
}

fn admit_socket(fixture: &Fixture, limits: &AdmissionLimits) -> Result<(), AdmissionError> {
    let dir = tempfile::tempdir().unwrap();
    let control = UnixListener::bind(dir.path().join("control")).unwrap();
    let store = AdmissionStore::open(&dir.path().join("code"), LARGE).unwrap();
    thread::scope(|scope| {
        let host = scope.spawn(|| {
            let mut conn = ControlConnection::accept(&control).unwrap();
            store
                .admit(COMPILER, &mut conn, limits, &NativeSemantics)
                .map(|_| ())
        });
        fixture.send(&mut UnixStream::connect(dir.path().join("control")).unwrap());
        host.join().unwrap()
    })
}

fn read_release(fixture: &Fixture, route: &str) -> Result<(), AdmissionError> {
    let mut limits = limits();
    if route == "socket" {
        return admit_socket(fixture, &limits);
    }
    let dir = tempfile::tempdir().unwrap();
    let store = CodeStore::new(dir.path());
    for (&key, bytes) in &fixture.objects {
        store.put(key.kind, bytes).unwrap();
    }
    let root = store
        .put(ObjectKind::Recipe, &fixture.recipe.encode())
        .unwrap()
        .hash;
    match route {
        "strict" => super::admit_local_with_verifier::<true>(
            &store,
            root,
            &limits,
            &NativeSemantics,
            super::HostInstallation::Current(COMPILER),
            super::VerifyCore::Strict,
        ),
        "local" | "budget" => {
            if route == "budget" {
                limits.decoded_bytes = 64;
            }
            admit_local(COMPILER, &store, root, &limits, &NativeSemantics)
        }
        _ => panic!("unknown release reader {route}"),
    }
    .map(|_| ())
}

fn check_release(fields: &mut std::str::SplitTerminator<'_, char>, replies: &mut Vec<u8>) -> bool {
    let route = fields.next().unwrap();
    let fixture = from_modules(fields);
    let verdict = read_release(&fixture, route);
    let observation = match &verdict {
        Ok(()) => "",
        Err(AdmissionError::Limit(Limit::DecodeBytes, _)) if route == "budget" => "DecodeBytes",
        Err(AdmissionError::InvalidCoreIr(why)) if route != "budget" => {
            assert!(!why.is_empty());
            why.as_str()
        }
        Err(other) => panic!("unexpected {route} error: {other:?}"),
    };
    replies.extend((observation.len() as u64).to_le_bytes());
    replies.extend(observation.as_bytes());
    verdict.is_err()
}

#[test]
fn admission_rejects_double_drop_before_codegen() {
    parity::releases("tests/drop_paths", (5, 3), (5, 3));
    parity::differential("tests/frame_obligations", 8, 6);
    parity::differential("tests/writer_modes", 38, 25);
    parity::differential("tests/counted_holders", 48, 25);
}

#[test]
fn admission_rejects_use_after_drop_before_codegen() {
    parity::releases("tests/dropped_read", (1, 1), (2, 2));
    parity::differential("tests/stale_words", 24, 13);
    parity::differential("tests/captures", 21, 8);
    parity::differential("tests/region_inputs", 12, 7);
}

#[test]
fn admission_rejects_escaping_borrow_and_dangling_view_before_codegen() {
    parity::releases("tests/borrow_escape", (3, 3), (3, 3));
    parity::differential("tests/allocation_frames", 60, 34);
    parity::differential("tests/bounds", 37, 24);
    parity::differential("tests/region_outputs", 37, 17);
}

#[test]
fn admission_wf_respects_decode_byte_budget() {
    parity::releases("tests/scratch_budget", (1, 0), (1, 1));
    parity::differential("tests/pointer_chains", 2, 1);
}

#[test]
fn admission_requires_a_charge_in_a_counted_guest_loop() {
    parity::releases("tests/charged_loop", (6, 4), (6, 3));
    parity::differential("tests/nested_drops", 5, 3);
    parity::differential("tests/host_calls", 35, 22);
    parity::host_catalogue();
    parity::differential("tests/carrier_rows", 44, 32);
    parity::differential("tests/runtime_arguments", 72, 64);
    parity::differential("tests/runtime_records", 56, 53);
    parity::differential("tests/runtime_operations", 30, 24);
}

#[test]
fn admission_checks_repeat_precharge_against_the_loop_bound() {
    parity::releases("tests/repeat_charge", (6, 4), (8, 6));
    parity::differential("tests/repeat_layout", 7, 4);
}

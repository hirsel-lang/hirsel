mod parity;

use super::{
    AdmissionError, AdmissionLimits, AdmissionStore, ControlConnection, Limit, NativeSemantics,
    ObjectKey, ObjectKind, admit_local,
};
use crate::code_store::CodeStore;
use hirsel_compiler_id::IDENTITY as COMPILER;
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::address::{Binding, Group, Member};
use hirsel_core_ir::normal;
use hirsel_core_ir::release_recipe::{Backend, BodyRef, Export, Launch, ObjectRef, Recipe};
use hirsel_core_ir::{FuncId, Identity};
use std::collections::BTreeMap;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};
use std::thread;
use std::time::Duration;

const TARGET: &str = "x86_64-unknown-linux-gnu";
const U8_ERROR_DESCRIPTION: &[u8] = &[0, 0, 0, 0, 1, 6];

fn identity(path: &str) -> Identity {
    Identity::plain(DefPath::from_full(path).unwrap())
}

fn limits() -> AdmissionLimits {
    AdmissionLimits {
        recipe_bytes: 1 << 20,
        closure_objects: 64,
        object_bytes: 1 << 20,
        decoded_bytes: 1 << 20,
        members: 64,
        edges: 64,
        nesting: 32,
        outstanding: 64,
        timeout: Some(Duration::from_secs(10)),
    }
}

struct ReleaseFixture {
    recipe: Recipe,
    objects: BTreeMap<ObjectKey, Vec<u8>>,
}

impl ReleaseFixture {
    fn from_modules(entry_path: &str, core_sources: &[(&str, &str)]) -> Self {
        let mut objects = BTreeMap::new();
        let mut put = |kind: ObjectKind, bytes: Vec<u8>| -> ObjectRef {
            let hash = kind.hash(&bytes);
            let len = bytes.len() as u64;
            objects.insert(ObjectKey { kind, hash }, bytes);
            ObjectRef { hash, len }
        };

        let mut bodies: Vec<BodyRef> = Vec::new();
        let mut slot_identities: Vec<Vec<Identity>> = Vec::new();
        let mut names: Vec<Identity> = Vec::new();
        let mut entry_signature = None;
        let sources = hirsel_core_ir::source::SourceMap::default();
        let positions = sources.positions();

        for &(def_path, text) in core_sources {
            let module = hirsel_core_ir::text::parse(text).unwrap_or_else(|e| {
                panic!("{def_path}: parse line {}: {}", e.line, e.message);
            });
            let (body, mut annex) = normal::encode_with_annex(&module, FuncId(0), &positions);
            if def_path == entry_path {
                entry_signature = Some(normal::signature(&module, FuncId(0)));
                annex.1 = Some(vec![]);
                annex.2 = Some(U8_ERROR_DESCRIPTION.to_vec());
            }
            let decoded = normal::decode(
                &body.bytes,
                &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
            )
            .unwrap();
            let mut ids = Vec::new();
            for i in 0..decoded.slots.len() {
                ids.push(
                    decoded
                        .slot_identity(i, &hirsel_core_ir::decode::DecodeBudget::fixture().debit())
                        .unwrap(),
                );
            }
            slot_identities.push(ids);
            names.push(identity(def_path));
            let body_ref = BodyRef::loose(
                put(ObjectKind::Body, body.bytes),
                put(ObjectKind::Annex, annex.encode()),
            );
            bodies.push(body_ref);
        }

        let mut groups = Vec::new();
        let mut member_addr: BTreeMap<Identity, ContentHash> = BTreeMap::new();
        for i in (1..bodies.len()).rev() {
            let bindings: Vec<Binding> = slot_identities[i]
                .iter()
                .map(|id| Binding::External(member_addr[id]))
                .collect();
            let group = Group {
                members: vec![Member {
                    body: bodies[i].body.hash,
                    slots: bindings,
                }],
            };
            let g_ref = put(ObjectKind::Group, group.encode());
            groups.push(g_ref);
            member_addr.insert(names[i].clone(), Group::member_address(g_ref.hash, 0));
        }
        let entry_bindings: Vec<Binding> = slot_identities[0]
            .iter()
            .map(|id| Binding::External(member_addr[id]))
            .collect();
        let entry_group = Group {
            members: vec![Member {
                body: bodies[0].body.hash,
                slots: entry_bindings,
            }],
        };
        let entry_group_ref = put(ObjectKind::Group, entry_group.encode());
        groups.push(entry_group_ref);
        groups.sort_by_key(|r| r.hash);

        let mut sorted_bodies = bodies.clone();
        sorted_bodies.sort_by_key(|r| r.body.hash);

        let recipe = Recipe {
            exports: vec![Export::serve(
                identity(entry_path),
                Group::member_address(entry_group_ref.hash, 0),
                entry_signature.unwrap(),
                hirsel_core_ir::release_recipe::Serve::Program,
            )],
            groups,
            inline_groups: vec![],
            packs: vec![],
            bodies: sorted_bodies,
            foreign_modules: vec![],
            foreign_archives: vec![],
            root_reaches_native: false,
            opaque_spawns: vec![],
            toolchain: vec![],
            prepared: vec![],
            sources: Vec::new(),
            values: vec![],
            launch: Launch {
                backend: Backend::Cranelift,
                target: TARGET.into(),
                root_limit: 4096,
                n_place: 0,
                unit: false,
                exit_status: false,
                accepts_place_links: false,
                sizing: None,
                grants: vec![],
            },
        };
        Self { recipe, objects }
    }

    fn admit_local(&self, limits: &AdmissionLimits) -> Result<(), AdmissionError> {
        self.admit_using(|store, root| admit_local(COMPILER, store, root, limits, &NativeSemantics))
    }

    fn admit_using(
        &self,
        verify: impl FnOnce(&CodeStore, ContentHash) -> Result<super::VerifiedRelease, AdmissionError>,
    ) -> Result<(), AdmissionError> {
        let dir = tempfile::tempdir().unwrap();
        let code = CodeStore::new(dir.path().to_path_buf());
        for (&key, bytes) in &self.objects {
            code.put(key.kind, bytes).unwrap();
        }
        let recipe_bytes = self.recipe.encode();
        let root = code.put(ObjectKind::Recipe, &recipe_bytes).unwrap().hash;
        verify(&code, root).map(|_| ())
    }

    fn admit_socket(&self, limits: &AdmissionLimits) -> Result<(), AdmissionError> {
        let dir = tempfile::tempdir().unwrap();
        let control = UnixListener::bind(dir.path().join("control")).unwrap();
        let store = AdmissionStore::open(&dir.path().join("code"), 1 << 20).unwrap();
        let recipe_bytes = self.recipe.encode();
        let root = Recipe::hash(&recipe_bytes);
        thread::scope(|scope| {
            let host = scope.spawn(|| {
                let mut conn = ControlConnection::accept(&control).unwrap();
                store
                    .admit(COMPILER, &mut conn, limits, &NativeSemantics)
                    .map(|_| ())
            });
            let mut peer = UnixStream::connect(dir.path().join("control")).unwrap();
            let mut frame = root.0.to_vec();
            frame.extend_from_slice(&(recipe_bytes.len() as u64).to_le_bytes());
            frame.extend_from_slice(&recipe_bytes);
            let _ = peer.write_all(&frame);
            if let Some(need) = read_need(&mut peer) {
                for key in need {
                    let bytes = &self.objects[&key];
                    let tag = match key.kind {
                        ObjectKind::Group => 1u8,
                        ObjectKind::Body => 2,
                        ObjectKind::Annex => 3,
                        ObjectKind::ForeignArchive => 4,
                        ObjectKind::Value => 5,
                        ObjectKind::Recipe => unreachable!(),
                    };
                    let mut header = vec![tag];
                    header.extend_from_slice(&key.hash.0);
                    header.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
                    let _ = peer.write_all(&header);
                    let _ = peer.write_all(bytes);
                }
                let _ = peer.write_all(&[0]);
            }
            host.join().unwrap()
        })
    }
}

fn read_need(peer: &mut UnixStream) -> Option<Vec<ObjectKey>> {
    use std::io::Read;
    let mut count = [0; 8];
    match peer.read(&mut count[..1]) {
        Ok(0) => return None,
        Err(_) => return None,
        Ok(_) => {}
    }
    peer.read_exact(&mut count[1..]).ok()?;
    let mut keys = Vec::new();
    for _ in 0..u64::from_le_bytes(count) {
        let mut tag = [0u8; 1];
        let mut hash = [0u8; 32];
        peer.read_exact(&mut tag).ok()?;
        peer.read_exact(&mut hash).ok()?;
        let kind = match tag[0] {
            1 => ObjectKind::Group,
            2 => ObjectKind::Body,
            3 => ObjectKind::Annex,
            4 => ObjectKind::ForeignArchive,
            5 => ObjectKind::Value,
            _ => return None,
        };
        keys.push(ObjectKey {
            kind,
            hash: ContentHash(hash),
        });
    }
    Some(keys)
}

fn admit_strict(fixture: &ReleaseFixture, limits: &AdmissionLimits) -> Result<(), AdmissionError> {
    fixture.admit_using(|store, root| {
        super::admit_local_with_verifier::<true>(
            store,
            root,
            limits,
            &NativeSemantics,
            super::HostInstallation::Current(COMPILER),
            super::VerifyCore::Strict,
        )
    })
}

fn check_release(fields: &mut std::str::SplitTerminator<'_, char>) -> bool {
    let route = fields.next().unwrap();
    let reason = fields.next().unwrap();
    let mut modules = Vec::new();
    loop {
        let path = fields.next().unwrap();
        if path.is_empty() {
            break;
        }
        modules.push((path, fields.next().unwrap()));
    }
    let fixture = ReleaseFixture::from_modules(modules[0].0, &modules);
    let result = match route {
        "local" => fixture.admit_local(&limits()),
        "socket" => fixture.admit_socket(&limits()),
        "strict" => admit_strict(&fixture, &limits()),
        "budget" => {
            assert_eq!(reason, "DecodeBytes");
            let mut tight = limits();
            tight.decoded_bytes = 64;
            assert!(matches!(
                fixture.admit_local(&tight),
                Err(AdmissionError::Limit(Limit::DecodeBytes, _))
            ));
            return true;
        }
        _ => panic!("unknown release reader {route}"),
    };
    match result {
        Ok(()) => assert!(reason.is_empty(), "{route} accepted {reason}"),
        Err(AdmissionError::InvalidCoreIr(why)) => {
            assert!(!reason.is_empty() && why.contains(reason), "{route}: {why}");
        }
        Err(other) => panic!("unexpected {route} error: {other:?}"),
    }
    !reason.is_empty()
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

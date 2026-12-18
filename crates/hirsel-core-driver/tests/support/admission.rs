use crate::{
    code_admission::{AdmissionLimits, ObjectKey},
    code_store::{CodeStore, ObjectKind},
};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::{
    FuncId, Identity,
    address::{Binding, Group, Member},
    normal,
    release_recipe::{BodyRef, Export, ObjectRef, Recipe},
};
use std::{
    collections::BTreeMap,
    io::{self, Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};
pub const TARGET: &str = "x86_64-unknown-linux-gnu";
pub const LARGE: u64 = 1 << 20;

pub fn limits() -> AdmissionLimits {
    AdmissionLimits {
        recipe_bytes: LARGE as usize,
        closure_objects: 64,
        object_bytes: LARGE,
        decoded_bytes: LARGE as usize,
        members: 64,
        edges: 64,
        nesting: 32,
        outstanding: 64,
        timeout: Some(Duration::from_secs(10)),
    }
}

pub(crate) fn checked_law(
    req: crate::CheckRequest,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> (hirsel_core_ir::Module, FuncId) {
    let product = crate::Driver::new(compiler)
        .check(req, &mut crate::Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    let entry = identity("check_inventory");
    // Libtest already runs several independent verifiers. Do not start a
    // machine-wide specialization pool for each one under the shared guard.
    let units = hirsel_guard::with_one_job(|| {
        product.units([entry.clone()], crate::InstanceLimit::fixed(65536))
    })
    .unwrap();
    drop(product);
    units.joined(&entry).unwrap()
}

pub(crate) fn run_law(
    module: &hirsel_core_ir::Module,
    entry: hirsel_core_ir::FuncId,
    law: &str,
    args: &[u64],
    input: &[u8],
) -> Vec<u8> {
    let report = hirsel_core_eval::run_stdio(module, entry, args, 32 << 20, input, None);
    assert!(
        matches!(&report.outcome, hirsel_core_eval::Outcome::Returned(v) if v.as_slice() == [0]),
        "{law}: {:?}",
        report.outcome
    );
    report.stdout
}

#[derive(Clone, Copy)]
enum Part {
    Recipe,
    Body,
    Factory,
    Constant,
    Caller,
    Frame,
    Header,
}

fn write_part(part: Part, kind: u8, input: &[u8]) -> Vec<u8> {
    use crate::{CheckRequest, PackageManifest, package};
    use hirsel_core_ids::CompilerIdentity;
    use hirsel_core_resolve::ModuleSource;
    static WRITER: std::sync::OnceLock<(hirsel_core_ir::Module, FuncId)> =
        std::sync::OnceLock::new();
    let (module, entry) = WRITER.get_or_init(|| {
        let source = include_bytes!("admission.hirsel");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("main.hirsel");
        std::fs::write(&path, source).unwrap();
        let mut req = CheckRequest::library_request(None, &dir.path().join("store")).unwrap();
        req.inputs.packages.push(PackageManifest {
            package: package("app"),
            sources: vec![ModuleSource::disk(path, vec!["main".into()], false)],
            dependencies: vec![package("core"), package("std")],
            comptime: Default::default(),
            namespace: None,
            toolchain: false,
        });
        checked_law(req, CompilerIdentity::new(ContentHash::of_bytes(source)))
    });
    let args = [part as u64, kind.into(), 0, 0];
    run_law(module, *entry, "admission fixture", &args, input)
}

fn fixture_module(part: Part, fields: &[&str]) -> hirsel_core_ir::Module {
    let source = write_part(part, 0, fields.join("\0").as_bytes());
    hirsel_core_ir::text::parse(std::str::from_utf8(&source).unwrap()).unwrap()
}

fn frame(kind: ObjectKind, hash: ContentHash, bytes: &[u8]) -> Vec<u8> {
    let input = [hash.0.as_slice(), bytes].concat();
    write_part(Part::Frame, kind.code(), &input)
}

pub struct Fixture {
    pub recipe: Recipe,
    pub objects: BTreeMap<ObjectKey, Vec<u8>>,
}

impl Fixture {
    pub fn new(entry: &str) -> Self {
        let bytes = write_part(Part::Recipe, 0, entry.as_bytes());
        let recipe = Recipe::decode(
            &bytes,
            &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
        )
        .unwrap();
        assert_eq!(recipe.exports[0].identity, identity(entry));
        Self {
            recipe,
            objects: BTreeMap::new(),
        }
    }

    pub fn leaf() -> Self {
        let mut fixture = Self::new("entry");
        let entry = fixture.body("entry", "()", "", "return");
        fixture.recipe.exports[0].address = fixture.group(&[(entry, vec![])], 0);
        fixture
    }

    pub fn object(&mut self, kind: ObjectKind, bytes: Vec<u8>) -> ObjectRef {
        let hash = kind.hash(&bytes);
        let len = bytes.len() as u64;
        self.objects.insert(ObjectKey { kind, hash }, bytes);
        ObjectRef { hash, len }
    }

    pub fn group(&mut self, rows: &[(BodyRef, Vec<Binding>)], ordinal: u32) -> ContentHash {
        let group = Group {
            members: rows
                .iter()
                .map(|(body, slots)| Member {
                    body: body.body.hash,
                    slots: slots.clone(),
                })
                .collect(),
        };
        let object = self.object(ObjectKind::Group, group.encode());
        self.recipe.groups.push(object);
        self.recipe.groups.sort_by_key(|row| row.hash);
        Group::member_address(object.hash, ordinal)
    }

    pub fn publish_object(&self, code: &CodeStore, kind: ObjectKind, object: ObjectRef) {
        let key = ObjectKey {
            kind,
            hash: object.hash,
        };
        assert_eq!(code.put(kind, &self.objects[&key]).unwrap(), object);
    }

    pub fn send(&self, peer: &mut UnixStream) {
        peer.write_all(&self.request().1).unwrap();
        if let Some(need) = read_need(peer) {
            self.send_objects(peer, &need);
        }
    }

    pub fn request(&self) -> (ContentHash, Vec<u8>) {
        let bytes = self.recipe.encode();
        let root = Recipe::hash(&bytes);
        (root, frame(ObjectKind::Recipe, root, &bytes))
    }

    pub fn objects(&self, need: &[ObjectKey]) -> Vec<u8> {
        let mut frames = Vec::new();
        for key in need {
            assert_ne!(key.kind, ObjectKind::Recipe);
            frames.extend(frame(key.kind, key.hash, &self.objects[key]));
        }
        frames.push(0);
        frames
    }

    pub fn send_objects(&self, peer: &mut UnixStream, need: &[ObjectKey]) {
        for key in need {
            send_object(peer, *key, &self.objects[key]);
        }
        peer.write_all(&[0]).unwrap();
    }
}

pub fn identity(name: &str) -> Identity {
    Identity::plain(DefPath::from_full(&format!("app@1/main/{name}")).unwrap())
}

pub fn request(peer: &mut UnixStream, root: ContentHash, recipe: &[u8]) {
    peer.write_all(&frame(ObjectKind::Recipe, root, recipe))
        .unwrap();
}

pub fn read_need(peer: &mut UnixStream) -> Option<Vec<ObjectKey>> {
    fn read<const N: usize>(peer: &mut UnixStream) -> [u8; N] {
        let mut bytes = [0; N];
        peer.read_exact(&mut bytes).unwrap();
        bytes
    }
    let mut count = [0; 8];
    match peer.read(&mut count[..1]) {
        Ok(0) => return None,
        Err(error) if error.kind() == io::ErrorKind::ConnectionReset => return None,
        result => {
            result.unwrap();
        }
    }
    peer.read_exact(&mut count[1..]).unwrap();
    Some(
        (0..u64::from_le_bytes(count))
            .map(|_| ObjectKey {
                kind: match read::<1>(peer)[0] {
                    1 => ObjectKind::Group,
                    2 => ObjectKind::Body,
                    3 => ObjectKind::Annex,
                    4 => ObjectKind::ForeignArchive,
                    5 => ObjectKind::Value,
                    tag => panic!("unexpected Need tag {tag}"),
                },
                hash: ContentHash(read(peer)),
            })
            .collect(),
    )
}

pub fn object_header(key: ObjectKey) -> Vec<u8> {
    assert_ne!(key.kind, ObjectKind::Recipe);
    write_part(Part::Header, key.kind.code(), &key.hash.0)
}

pub fn send_object(peer: &mut UnixStream, key: ObjectKey, bytes: &[u8]) {
    assert_ne!(key.kind, ObjectKind::Recipe);
    peer.write_all(&frame(key.kind, key.hash, bytes)).unwrap();
}

use hirsel_core_ir::normal::EntryParameter;

const U8_ERROR_DESCRIPTION: &[u8] = &[0, 0, 0, 0, 1, 6];

impl Fixture {
    pub fn body(&mut self, name: &str, params: &str, externs: &str, code: &str) -> BodyRef {
        self.body_with_entry_parameters(name, params, externs, code, vec![])
    }

    pub fn body_with_entry_parameters(
        &mut self,
        name: &str,
        params: &str,
        externs: &str,
        code: &str,
        entry_parameters: Vec<EntryParameter>,
    ) -> BodyRef {
        let module = fixture_module(Part::Body, &[name, params, externs, code]);
        self.module_body(name, module, entry_parameters)
    }

    pub fn module_body(
        &mut self,
        name: &str,
        module: hirsel_core_ir::Module,
        entry_parameters: Vec<EntryParameter>,
    ) -> BodyRef {
        let sources = hirsel_core_ir::source::SourceMap::default();
        let (body, mut annex) = normal::encode_with_annex(&module, FuncId(0), &sources.positions());
        if identity(name) == self.recipe.exports[0].identity {
            self.recipe.exports[0].signature = normal::signature(&module, FuncId(0));
            annex.1 = Some(entry_parameters);
            annex.2 = Some(U8_ERROR_DESCRIPTION.to_vec());
        }
        self.insert_pair(body.bytes, annex.encode())
    }

    fn insert_pair(&mut self, body: Vec<u8>, annex: Vec<u8>) -> BodyRef {
        let row = BodyRef::loose(
            self.object(ObjectKind::Body, body),
            self.object(ObjectKind::Annex, annex),
        );
        self.recipe.bodies.push(row);
        self.recipe.bodies.sort_by_key(|row| row.body.hash);
        row
    }

    pub fn add_factory(
        &mut self,
        role: hirsel_core_ir::release_recipe::Role,
        declaration: normal::ExportDeclaration,
        grants: bool,
    ) {
        let module = fixture_module(Part::Factory, &[]);
        let sources = hirsel_core_ir::source::SourceMap::default();
        let (body, mut annex) = normal::encode_with_annex(&module, FuncId(0), &sources.positions());
        let signature =
            Export::signature(normal::signature(&module, FuncId(0)), Some(&declaration));
        annex.3 = Some(declaration);
        annex.1 = grants.then(Vec::new);
        let row = self.insert_pair(body.bytes, annex.encode());
        let address = self.group(&[(row, vec![])], 0);
        self.recipe.exports.insert(
            0,
            Export {
                name: "factory".into(),
                role,
                identity: identity("factory"),
                address,
                signature,
            },
        );
        self.recipe.toolchain.push(crate::package("runner"));
    }
}

impl Fixture {
    pub fn foreign_entry(&mut self, interface: &str, externs: &str, code: &str) -> BodyRef {
        self.body_with_entry_parameters(
            "entry",
            "(u64)",
            externs,
            code,
            vec![EntryParameter {
                hub: None,
                ty: format!("core@1/core/Foreign[{interface}]"),
                name: "f".into(),
            }],
        )
    }
}

impl Fixture {
    pub(crate) fn packed_bytes(&self) -> Vec<u8> {
        let bytes = |kind, hash| &self.objects[&ObjectKey { kind, hash }];

        let mut builder = hirsel_core_ir::normal::PackedClosureBuilder::default();
        for pair in &self.recipe.bodies {
            builder
                .add_body(
                    pair.body.hash,
                    bytes(ObjectKind::Body, pair.body.hash),
                    bytes(ObjectKind::Annex, pair.annex.hash),
                )
                .unwrap();
        }
        crate::code_admission::packed::compress_pack(&builder.encode()).unwrap()
    }

    pub fn pack(&mut self) {
        let pack = self.object(ObjectKind::Body, self.packed_bytes());
        self.recipe.packs.push(pack);
        for pair in &mut self.recipe.bodies {
            pair.pack = Some(0);
        }
    }

    pub fn constant(bits: u64, claimed: Option<ContentHash>) -> (Self, ContentHash) {
        use hirsel_core_ir::{Static, StaticValue, static_data};
        let module = fixture_module(Part::Constant, &[]);
        let Static::Computed { ty, .. } = &module.statics[0] else {
            unreachable!()
        };
        let value = StaticValue::Bits(bits);
        let claim = claimed.unwrap_or_else(|| {
            static_data::value_hash(
                static_data::value_closure(&module, ty).unwrap(),
                ty,
                &value,
                &module.types,
                &hirsel_core_layout::compute(&module.types).unwrap(),
            )
        });
        let mut fixture = Fixture::new("entry");
        let body = fixture.module_body("entry", module, Vec::new());
        let object = fixture.object(
            ObjectKind::Value,
            static_data::encode_value_object(claim, &value),
        );
        fixture.recipe.values.push(object);
        fixture.recipe.exports[0].address =
            fixture.group(&[(body, vec![Binding::Value(claim)])], 0);
        (fixture, claim)
    }
}

impl Fixture {
    pub fn packed_foreign() -> Self {
        use hirsel_core_ids::launch::GrantKind;
        use hirsel_core_ir::release_recipe::GrantBinding;
        let mut a = Fixture::new("entry");
        let entry = a.foreign_entry("app@1/main/I", "", "return");
        a.recipe.exports[0].address = a.group(&[(entry, vec![])], 0);
        a.recipe.launch.grants.push(GrantBinding {
            ordinal: 0,
            kind: GrantKind::Foreign,
            values: vec!["app@1/main/I".into()],
            archive: None,
            policy: None,
        });
        a.pack();
        a
    }

    pub fn packed_call() -> Self {
        let mut fixture = Self::new("entry");
        let leaf = fixture.body("leaf", "()", "", "return");
        let target = fixture.group(&[(leaf, vec![])], 0);
        let entry = fixture.module_body("entry", fixture_module(Part::Caller, &[]), vec![]);
        fixture.recipe.exports[0].address =
            fixture.group(&[(entry, vec![Binding::External(target)])], 0);
        fixture.pack();
        fixture
    }
}

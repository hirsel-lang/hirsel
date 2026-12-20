use hirsel_code_admission::{
    AdmissionLimits, ObjectKey,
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
    io::{self, Read},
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

use hirsel_core_ids::CompilerIdentity;
use std::path::Path;

pub fn identity_for_test() -> CompilerIdentity {
    static ID: std::sync::OnceLock<CompilerIdentity> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let Some(dir) = std::env::var_os("HIRSEL_PLACE_TEST_INSTALL") else {
            return CompilerIdentity::new(ContentHash::of_bytes(b"launcher fixture"));
        };
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(dir);
        let kit = hirsel_code_admission::installation::Installed::at(&root)
            .unwrap()
            .unwrap();
        let selection = kit
            .registration()
            .prepared
            .values()
            .flatten()
            .next()
            .unwrap();
        let record = std::fs::read(hirsel_code_admission::prepared::path(
            &root,
            selection.record,
        ))
        .unwrap();
        CompilerIdentity::new(
            hirsel_core_ids::prepared::header(&record)
                .ok()
                .expect("prepared identity")
                .compiler,
        )
    })
}

pub fn assembly_record(
    recipe: ObjectRef,
    tools: ContentHash,
    link: ContentHash,
    decoded: u64,
    image: &[u8],
    record: bool,
) -> hirsel_code_admission::AssemblyRecord {
    hirsel_code_admission::AssemblyRecord::with_digest(
        recipe,
        tools,
        link,
        decoded,
        ContentHash(hirsel_pkg::package_content::archive_digest(image)),
        record,
    )
}
fn frame(kind: ObjectKind, hash: ContentHash, bytes: &[u8]) -> Vec<u8> {
    let mut out = match kind {
        ObjectKind::Recipe => vec![],
        ObjectKind::Group => vec![1],
        ObjectKind::Body => vec![2],
        ObjectKind::Annex => vec![3],
        ObjectKind::ForeignArchive => vec![4],
        ObjectKind::Value => vec![5],
    };
    out.extend(hash.0);
    out.extend((bytes.len() as u64).to_le_bytes());
    out.extend(bytes);
    out
}
pub struct Fixture {
    pub recipe: Recipe,
    pub objects: BTreeMap<ObjectKey, Vec<u8>>,
}
impl Fixture {
    fn new(entry: &str) -> Self {
        use hirsel_core_ir::release_recipe::{Backend, Launch, Serve};
        Self {
            objects: BTreeMap::new(),
            recipe: Recipe {
                exports: vec![Export::serve(
                    identity(entry),
                    ContentHash::default(),
                    ContentHash::default(),
                    Serve::Program,
                )],
                groups: vec![],
                inline_groups: vec![],
                packs: vec![],
                bodies: vec![],
                foreign_modules: vec![],
                foreign_archives: vec![],
                root_reaches_native: false,
                opaque_spawns: vec![],
                toolchain: vec![],
                prepared: vec![],
                sources: vec![],
                values: vec![],
                launch: Launch {
                    backend: Backend::Cranelift,
                    target: TARGET.into(),
                    root_limit: 1024,
                    n_place: 0,
                    unit: false,
                    exit_status: false,
                    accepts_place_links: false,
                    sizing: None,
                    grants: vec![],
                },
            },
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
}
pub fn identity(name: &str) -> Identity {
    Identity::plain(DefPath::from_full(&format!("app@1/main/{name}")).unwrap())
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
        let module = hirsel_core_ir::text::parse(&format!("core v1\nsig g0 = {params} -> ()\ninst n0 = app@1/main/{name} [] []\nfn f0 = n0 g0 {{\nb0{}:\n{code}\n}}\n{externs}",if params=="(u64)"{"(v0: u64)"}else{""})).unwrap();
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
        hirsel_zstd::encode(&builder.encode(), 3).unwrap()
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
        let module = hirsel_core_ir::text::parse("core v1\nstatic d0 = computed u64 app@1/main/limit\nsig g0 = () -> ()\ninst n0 = app@1/main/entry [] []\nfn f0 = n0 g0 {\nb0:\n v0: ptr(static d0) = static d0\n return\n}\n").unwrap();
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
        let entry = fixture.module_body("entry", hirsel_core_ir::text::parse("core v1\nsig g0 = () -> ()\ninst n0 = app@1/main/entry [] []\nfn f0 = n0 g0 {\nb0:\ncall f1 g0 ()\nreturn\n}\ninst n1 = app@1/main/leaf [] []\nfn f1 = n1 g0 extern\n\n").unwrap(), vec![]);
        fixture.recipe.exports[0].address =
            fixture.group(&[(entry, vec![Binding::External(target)])], 0);
        fixture.pack();
        fixture
    }
}
#[cfg(hirsel_fault_laws)]
pub fn check_static_pie(path: &Path, machine: object::elf::Machine, stripped: bool) {
    use object::read::elf::{Dyn, ElfFile64, FileHeader, ProgramHeader};
    use object::{Object, ObjectSymbol, RelocationFlags, SymbolKind, elf};

    let bytes = std::fs::read(path).unwrap();
    let image = ElfFile64::<object::LittleEndian>::parse(&*bytes).unwrap();
    let endian = image.endian();
    let header = image.elf_header();
    assert_eq!(header.e_type(endian), elf::ET_DYN);
    assert_eq!(header.e_machine(endian), machine);
    let segments = image.elf_program_headers();
    assert!(
        !segments
            .iter()
            .any(|ph| ph.p_type(endian) == elf::PT_INTERP),
        "Place requires an interpreter"
    );
    let exec: Vec<_> = segments
        .iter()
        .filter(|ph| {
            ph.p_type(endian) == elf::PT_LOAD && ph.p_flags(endian) & elf::PF_X == elf::PF_X
        })
        .collect();
    assert_eq!(exec.len(), 1);
    assert_eq!(exec[0].p_flags(endian), elf::PF_R | elf::PF_X);
    let tls = segments
        .iter()
        .find(|ph| ph.p_type(endian) == elf::PT_TLS)
        .unwrap();
    assert!(tls.p_filesz(endian) > 0 && tls.p_memsz(endian) > tls.p_filesz(endian));
    for ph in segments {
        if let Some(entries) = ph.dynamic(endian, &*bytes).unwrap() {
            for entry in entries {
                assert_ne!(entry.tag(endian), elf::DT_NEEDED);
                assert_ne!(entry.tag(endian), elf::DT_TEXTREL);
            }
        }
    }
    if stripped {
        assert!(image.section_by_name(".symtab").is_none());
        assert!(image.section_by_name(".strtab").is_none());
    } else {
        let mut tls_symbols = 0;
        for symbol in image
            .symbols()
            .filter(|s| s.kind() == SymbolKind::Tls && !s.is_undefined())
        {
            assert!(
                symbol.address().checked_add(symbol.size()).unwrap() <= tls.p_memsz(endian),
                "{:?}",
                symbol.name()
            );
            tls_symbols += 1;
        }
        assert!(tls_symbols > 0);
    }
    let allowed = match machine {
        elf::EM_X86_64 => [elf::R_X86_64_RELATIVE, elf::R_X86_64_IRELATIVE],
        elf::EM_AARCH64 => [elf::R_AARCH64_RELATIVE, elf::R_AARCH64_IRELATIVE],
        _ => unreachable!(),
    };
    for (_, relocation) in image.dynamic_relocations().into_iter().flatten() {
        assert!(
            matches!(relocation.flags(), RelocationFlags::Elf { r_type } if allowed.contains(&r_type)),
            "{relocation:?}"
        );
    }
}
pub fn pin_library(
    workspace: &Path,
    member: &str,
    store: &Path,
) -> hirsel_pkg::package_content::Root {
    // Reading and locking the workspace validates its settings; the process owns the engine.
    crate::install_settings_validator();
    use hirsel_pkg::{
        package_content::{Content, Id, Source},
        package_lock::Mode,
        package_workspace::Workspace,
    };
    use hirsel_pkg_registry::{
        package_lock::Lock, package_resolve::Resolution, package_sources::PackageSources,
    };

    let content = Content {
        id: Id {
            name: "fixture.test/colors".into(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
        min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 4, 4),
        files: [(
            "colors.hirsel".into(),
            Source {
                module: vec!["colors".into()],
                bytes: "pub fn red() -> u64 { 1u64 }\n".into(),
            },
        )]
        .into(),
        bindings: Default::default(),
        comptime: Default::default(),
        foreign: Default::default(),
        assets: Default::default(),
        extension: Default::default(),
    };
    let (root, bytes) = content.inventory().unwrap().encode().unwrap();
    let sources = PackageSources::new(Some(store.to_owned())).unwrap();
    sources.cache.install_entry(root, &bytes).unwrap();
    let path = workspace.join(member).join("hirsel.hcfg");
    let text = std::fs::read_to_string(&path).unwrap();
    let pin = format!(
        r#"dependencies: [("colors", Published(package: "fixture.test/colors", major: 1, root: "{root}", locator: Store, authority: []))]"#
    );
    assert!(text.contains("dependencies: []"));
    std::fs::write(path, text.replace("dependencies: []", &pin)).unwrap();
    let workspace = Workspace::discover_for(workspace, false).unwrap().unwrap();
    let resolved = Resolution::resolve(workspace, sources, true).unwrap();
    Lock::compare(&resolved, Mode::UPDATE)
        .unwrap()
        .commit(&resolved.workspace)
        .unwrap();
    root
}

use super::*;
use crate::native_kit_laws::edge;
use hirsel_rt_host::native_kit::{Engine, digest, operation_table};
use std::os::unix::fs::symlink;

const X86: Target = Target::X86_64Linux;
const ARM: Target = Target::Aarch64Linux;
const STANDALONE: Role = Role::DirectLayout { standalone: true };

struct Fixture {
    files: KitFiles,
    kit: Kit,
}

impl Fixture {
    fn new(role: Role, side: Side, target: Target, path: impl Fn(KitInput) -> PathBuf) -> Self {
        let files = KitFiles {
            target,
            inputs: role
                .consumes(side)
                .into_iter()
                .map(|input| (input, path(input)))
                .collect(),
        };
        let kit = files
            .inventory(
                side,
                digest(target.triple().as_bytes()),
                operation_table(&[role.operation()]),
                [(role, role.authority(side))].into(),
            )
            .unwrap();
        Self { files, kit }
    }

    fn source(&self) -> KitSource<'_> {
        KitSource {
            files: &self.files,
            kit: &self.kit,
        }
    }
}

fn prefix(root: &Path) {
    fs::create_dir(root).unwrap();
    publish(root, &empty_registration()).unwrap();
    let doc: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(REGISTRATION)).unwrap()).unwrap();
    assert_eq!(doc["version"], 12);
    assert!(doc.get("native_kits").is_none());
}

fn synthetic(dir: &Path, role: Role, side: Side, target: Target) -> Fixture {
    Fixture::new(role, side, target, |input| {
        let path = dir.join(name(side, input.inventory_tag()));
        fs::write(&path, format!("{side:?}/{target:?}/{input:?}")).unwrap();
        path
    })
}

#[test]
fn authorized_roles_require_every_file_on_its_own_side() {
    for role in Role::ALL.into_iter().filter(|role| *role != STANDALONE) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("prefix");
        let p = synthetic(tmp.path(), role, Side::Producer, X86);
        let t = synthetic(tmp.path(), role, Side::Target, ARM);
        let pins = edge(role, &p.kit, &t.kit);
        let request = KitRequest {
            role,
            host: X86,
            output: ARM,
            edge: &pins,
        };
        assert!(read(&root, request).is_err());
        prefix(&root);
        assert!(read(&root, request).is_err());
        let target = role.uses_target_kit().then_some(t.source());
        write(&root, request, p.source(), target).unwrap();
        let opened = read(&root, request).unwrap();
        assert_eq!(opened.producer.inputs, p.kit.inputs);
        assert_eq!(
            opened.target.map(|kit| kit.inputs),
            role.uses_target_kit().then_some(t.kit.inputs)
        );
        assert!(opened.shell.is_none());
        for entry in fs::read_dir(request.directory(&root)).unwrap() {
            let path = entry.unwrap().path();
            let original = fs::read(&path).unwrap();
            fs::remove_file(&path).unwrap();
            assert!(
                read(&root, request)
                    .unwrap_err()
                    .to_string()
                    .contains("NotFound")
            );
            fs::write(&path, b"unrelated archive").unwrap();
            assert_eq!(
                read(&root, request).unwrap_err().to_string(),
                "native kit input differs from registration"
            );
            fs::write(&path, original).unwrap();
        }
        read(&root, request).unwrap();
    }
}

#[test]
fn registration_and_files_cannot_authorize_each_other() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("prefix");
    prefix(&root);
    let role = Role::ModuleGen {
        engine: Engine::Llvm,
    };
    let mut p = synthetic(tmp.path(), role, Side::Producer, X86);
    let t = synthetic(tmp.path(), role, Side::Target, ARM);
    let pins = edge(role, &p.kit, &t.kit);
    let request = KitRequest {
        role,
        host: X86,
        output: ARM,
        edge: &pins,
    };
    let record = root.join(REGISTRATION);
    let empty = fs::read(&record).unwrap();
    let provider = KitInput::Provider;
    let original = p
        .files
        .inputs
        .insert(provider, t.files.inputs[&provider].clone())
        .unwrap();
    assert!(write(&root, request, p.source(), Some(t.source())).is_err());
    p.files.inputs.insert(provider, original);
    assert!(write(&root, request, p.source(), None).is_err());
    assert_eq!(fs::read(&record).unwrap(), empty);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    write(&root, request, p.source(), Some(t.source())).unwrap();
    assert!(write(&root, request, p.source(), Some(t.source())).is_err());
    assert!(
        read(
            &root,
            KitRequest {
                role: Role::DirectEmit,
                ..request
            }
        )
        .is_err()
    );
    assert!(
        read(
            &root,
            KitRequest {
                output: X86,
                ..request
            }
        )
        .is_err()
    );
    assert!(
        read(
            &root,
            KitRequest {
                host: ARM,
                ..request
            }
        )
        .is_err()
    );

    let pristine = fs::read(&record).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&pristine).unwrap();
    let row = &doc["native_kits"][0];
    let mut duplicate = doc.clone();
    duplicate["native_kits"]
        .as_array_mut()
        .unwrap()
        .push(row.clone());
    fs::write(&record, duplicate.to_string()).unwrap();
    assert_eq!(
        read(&root, request).unwrap_err().to_string(),
        "duplicate native kit role and targets"
    );
    for pointer in [
        "/role",
        "/producer/origin/0",
        "/target/abi/0",
        "/producer/operation_table/0",
        "/target/inventory/0",
        "/producer/grants/0",
        "/producer/approved/0/1/0",
        "/producer/inputs/0/0",
        "/target/inputs/0/1/0",
    ] {
        let mut changed = doc.clone();
        let byte = changed["native_kits"][0].pointer_mut(pointer).unwrap();
        *byte = (byte.as_u64().unwrap() ^ 1).into();
        fs::write(&record, changed.to_string()).unwrap();
        assert!(read(&root, request).is_err(), "{pointer}");
    }
    let mut swapped = doc.clone();
    swapped["native_kits"][0]["producer"] = row["target"].clone();
    swapped["native_kits"][0]["target"] = row["producer"].clone();
    fs::write(&record, swapped.to_string()).unwrap();
    assert!(read(&root, request).is_err());

    let engine = KitInput::Engine(Engine::Llvm);
    let path = request
        .directory(&root)
        .join(name(Side::Producer, engine.inventory_tag()));
    let mut forged = doc;
    let substitution = b"other engine";
    fs::write(&path, substitution).unwrap();
    let index = p.kit.inputs.keys().position(|k| *k == engine).unwrap();
    forged["native_kits"][0]["producer"]["inputs"][index][1] =
        serde_json::json!(digest(substitution));
    fs::write(&record, forged.to_string()).unwrap();
    assert!(
        read(&root, request)
            .unwrap_err()
            .to_string()
            .contains("Inventory { side: Producer }")
    );
    fs::write(&record, pristine).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&p.files.inputs[&engine], &path).unwrap();
    assert!(read(&root, request).is_err());
}

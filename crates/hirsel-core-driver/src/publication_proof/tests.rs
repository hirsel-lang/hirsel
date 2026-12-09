use super::*;
use hirsel_pkg::package_content::{Content, Source};
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_sources::PackageSources;
use std::fs;

fn field(body: &mut Vec<u8>, bytes: &[u8]) {
    body.extend((bytes.len() as u64).to_le_bytes());
    body.extend(bytes);
}

fn submission(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let mut body = Vec::new();
    field(&mut body, b".");
    body.extend(0u64.to_le_bytes());
    body.extend((files.len() as u64).to_le_bytes());
    for (path, content) in files {
        field(&mut body, path.as_bytes());
        field(&mut body, content);
    }
    body
}

#[test]
fn publication_library_evidence_uses_checked_bodies_and_submitted_source_on_cache_hits() {
    hirsel_core_eval::validate::install();
    let scratch = tempfile::tempdir().unwrap();
    let root_dir = scratch.path().join("source");
    fs::create_dir(&root_dir).unwrap();
    let store = PackageSources::new(Some(scratch.path().join("sealed"))).unwrap();
    let mut deps = Vec::new();
    let mut files = BTreeMap::<String, Vec<u8>>::new();
    let mut expected = BTreeMap::new();
    let mut unused_dependency = String::new();
    for (name, source, usage) in [
        ("coalesced", "pub const n: u8 = 2u8\n", PinUse::SuppliedPure),
        ("absent", "pub const n: u8 = 9u8\n", PinUse::NeedsApproval),
        ("foreign", "pub const n: u8 = 3u8\n", PinUse::NeedsApproval),
        ("allowed", "pub const n: u8 = 4u8\n", PinUse::NeedsApproval),
        (
            "data",
            "pub const answer: u64 = 7u64\n",
            PinUse::SuppliedPure,
        ),
        (
            "pure",
            "pub fn add(x: u64) -> u64 { x + 1u64 }\n",
            PinUse::SuppliedPure,
        ),
        (
            "host",
            "pub fn add(x: u64) -> u64 { x + 1u64 }\n",
            PinUse::NeedsApproval,
        ),
        (
            "lent",
            "pub fn call(f: fn(u64) -> u64, x: u64) -> u64 { f(x) }\n",
            PinUse::NeedsApproval,
        ),
        (
            "write",
            "pub fn replace(mut x: u64) -> () { x = 7u64 }\n",
            PinUse::NeedsApproval,
        ),
    ] {
        let id = Id {
            name: format!("guest.test/{name}"),
            major: 1,
        };
        let mut content = Content {
            id: id.clone(),
            version: hirsel_pkg::package_manifest::name::Version::parse("1.0.0").unwrap(),
            min_hirsel: hirsel_core_ids::hirsel_version::Core::minimum_base(),
            comptime: Default::default(),
            bindings: BTreeMap::new(),
            foreign: BTreeMap::new(),
            comptime: Default::default(),
            files: BTreeMap::from([(
                "api.hirsel".into(),
                Source {
                    module: vec!["api".into()],
                    bytes: source.into(),
                },
            )]),
        };
        if name == "foreign" {
            // Authority is empty: there is no callable foreign function in this header.
            // The archive nevertheless prevents the pin from claiming a source-only boundary.
            use hirsel_pkg::package_content::{ArchiveRow, ForeignCode, ForeignModule};
            let bytes = b"!<arch>\n";
            content.files.insert(
                "native.hirsel".into(),
                Source {
                    module: vec!["native".into()],
                    bytes: Default::default(),
                },
            );
            content.foreign.insert(
                vec!["native".into()],
                ForeignModule {
                    symbols: "guest_".into(),
                    code: ForeignCode::Native {
                        thread: hirsel_core_ids::ForeignThread::Own,
                        archives: BTreeMap::from([(
                            "x86_64-unknown-linux-gnu".into(),
                            ArchiveRow {
                                path: "libguest.a".into(),
                                pin: hirsel_core_ids::Sha256Digest(Sha256::digest(bytes).into()),
                                system: vec![],
                                bytes: bytes.as_slice().into(),
                            },
                        )]),
                    },
                },
            );
        }
        let (root, encoded) = content.inventory().unwrap().encode().unwrap();
        if name == "coalesced" {
            files.insert("coalesced/hirsel.hcfg".into(), br#"pkg_v1.Package(name:"guest.test/coalesced",version:"1.0.0",min_hirsel:"0.4.4",charge:ChargeV1,sources:[("api.hirsel","api")],dependencies:[])"#.to_vec());
            files.insert("coalesced/api.hirsel".into(), source.into());
        } else {
            store.cache.install_entry(root, &encoded).unwrap();
        }
        if name != "host" && name != "coalesced" {
            let hex = hirsel_core_ids::hex::encode(&root.0);
            files.insert(
                format!("vendor/packages/{}/{}", &hex[..2], &hex[2..]),
                encoded,
            );
        }
        let allowance = if name == "allowed" { "Clock" } else { "" };
        let edge = format!(
            r#"("{name}",Published(package:"{}",major:1,root:"{root}",locator:Store,authority:[{allowance}]))"#,
            id.name
        );
        if name == "absent" {
            unused_dependency = edge;
        } else {
            deps.push(edge);
        }
        expected.insert((id.to_string(), root), usage);
    }
    files.insert("unused/hirsel.hcfg".into(), format!(r#"pkg_v1.Package(name:"local/unused",version:"1.0.0",min_hirsel:"0.4.4",charge:ChargeV1,sources:[("api.hirsel","api")],dependencies:[{unused_dependency}])"#).into_bytes());
    files.insert(
        "unused/api.hirsel".into(),
        b"pub const n: u8 = 1u8\n".to_vec(),
    );
    let manifest = format!(
        r#"pkg_v1.Workspace(members:["coalesced","unused"],root_package:Some(Package(name:"local/app",version:"1.0.0",min_hirsel:"0.4.4",charge:ChargeV1,sources:[("main.hirsel","main")],dependencies:[{}])))"#,
        deps.join(",")
    );
    let source = "pub fn main() -> Result[(), ()] {\n    if pure.api.add(data.api.answer) + host.api.add(0u64) == 0u64 { Error(()) } else { Ok(()) }\n}\n";
    files.insert("hirsel.hcfg".into(), manifest.into_bytes());
    files.insert("main.hirsel".into(), source.into());
    for (path, bytes) in &files {
        let path = root_dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let resolve = || {
        Resolution::resolve(
            Workspace::discover_standalone(&root_dir).unwrap(),
            store.clone(),
            true,
        )
        .unwrap()
    };
    let resolved = resolve();
    let lock = package_lock::encode(&hirsel_pkg_registry::package_lock::make_rows(&resolved));
    files.insert("hirsel.lock".into(), lock.into_bytes());
    let body = submission(&files);
    let tree = Submission::parse(&body).unwrap();
    let id = resolved.workspace.selected().unwrap();
    let check = |tests| {
        Driver::new(hirsel_compiler_id::IDENTITY)
            .check_publication_variant(
                &tree,
                &resolved,
                id,
                tests,
                &scratch.path().join("bodies"),
                &mut Meter::new(false),
            )
            .unwrap()
    };
    let cold = check(false);
    assert_eq!(cold.pins, expected);
    assert!(!cold.product.rechecked.is_empty());
    let warm = check(true);
    assert_eq!(warm.pins, expected);
    assert_eq!(cold.graph.digest().unwrap(), warm.graph.digest().unwrap());
    assert!(warm.product.rechecked.is_empty());

    // Reusing the resolution cannot attest different submitted source, even when
    // every library record and the submitted lock still match.
    files
        .get_mut("main.hirsel")
        .unwrap()
        .extend(b"// changed\n");
    let changed = submission(&files);
    let rejected = Driver::new(hirsel_compiler_id::IDENTITY)
        .check_publication_variant(
            &Submission::parse(&changed).unwrap(),
            &resolved,
            id,
            false,
            &scratch.path().join("bodies"),
            &mut Meter::new(false),
        )
        .err()
        .expect("different staged source accepted");
    assert_eq!(
        rejected.to_string(),
        "staged member source differs from frozen capture"
    );
}

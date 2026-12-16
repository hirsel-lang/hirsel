use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static CEILINGS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub fn operator_test_root() -> tempfile::TempDir {
    let parent = std::env::var_os("HIRSEL_OPERATOR_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .canonicalize()
        .unwrap();
    let root = tempfile::tempdir_in(parent).unwrap();
    std::fs::set_permissions(root.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    CEILINGS.lock().unwrap().push(root.path().to_owned());
    root
}

pub(super) fn is_ceiling(dir: &Path) -> bool {
    CEILINGS.lock().unwrap().iter().any(|root| root == dir)
}

pub fn pin_library(
    workspace: &Path,
    member: &str,
    store: &Path,
) -> hirsel_pkg::package_content::Root {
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
                bytes: bytes::Bytes::from_static(b"pub fn red() -> u64 { 1u64 }\n"),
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

use super::*;
use crate::code_admission::{
    AdmissionError, NativeSemantics, ObjectKey, ObjectKind, admit_local_installed,
};
use crate::prelude::*;
use crate::test_fixtures::admission::{Fixture, TARGET, limits};
use crate::{Driver, tests::library_request};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_compiler_id::IDENTITY as COMPILER;
use hirsel_core_ids::PackageId;
use hirsel_pkg::package_content::{Binding, Content, Id, Library, PackageArchive, Source};
use hirsel_pkg::package_dir::PackageDir;
use std::collections::BTreeMap;

const CORE: &str = "pub fn marker() -> u64 { 1 }\n";

fn content(name: &str, source: &str, bindings: BTreeMap<String, (Id, Binding)>) -> Content {
    Content {
        assets: Default::default(),
        comptime: Default::default(),
        id: Id {
            name: name.to_owned(),
            major: 1,
        },
        version: hirsel_pkg::package_manifest::name::Version {
            major: 1,
            minor: 0,
            patch: 0,
            pre: String::new(),
        },
        min_hirsel: hirsel_core_ids::hirsel_version::Core::minimum_base(),
        bindings,
        files: BTreeMap::from([(
            "lib.hirsel".to_owned(),
            Source {
                module: vec!["lib".to_owned()],
                bytes: source.as_bytes().to_vec().into(),
            },
        )]),
        foreign: BTreeMap::new(),
        extension: Default::default(),
    }
}

fn library(content: Content) -> (hirsel_pkg::package_content::Root, Library) {
    let (root, encoded) = content.inventory().unwrap().encode().unwrap();
    let library = Library {
        content,
        encoded: encoded.into(),
    };
    (root, library)
}

fn archive(path: &Path, head: Content, dependencies: Vec<Content>) -> PackageArchive {
    let (root, head) = library(head);
    let mut entries: BTreeMap<_, _> = dependencies.into_iter().map(library).collect();
    entries.insert(root, head);
    std::fs::write(path, PackageArchive::encode(root, &entries, None).unwrap()).unwrap();
    PackageArchive::open(path, false).unwrap()
}

fn register(prefix: &Path, image: ContentHash, record: ContentHash) -> Installed {
    let mut registration = Registration::default();
    registration.select(
        TARGET,
        PreparedSelection {
            directory: "inputs".into(),
            image,
            record,
        },
    );
    registration.write(prefix).unwrap();
    Installed::at(prefix).unwrap().unwrap()
}

#[test]
fn a_registered_local_library_is_selected_only_for_its_exact_inputs() {
    let prefix = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let source = "pub fn answer() -> u64 { 42 }\n";
    let lib = |source: &str| content("fixture.test/lib", source, BTreeMap::new());
    let registered = archive(&scratch.path().join("lib.hpkg"), lib(source), Vec::new());
    let mut request = library_request(CORE, scratch.path());
    PackageDir::merge_library_inputs(
        &mut request.inputs.packages,
        PackageDir::library_archive(&registered, || Ok(None)).unwrap(),
    )
    .unwrap();
    let mut driver = Driver::new(COMPILER);
    let (_, image) = driver
        .produce_image(request, &mut Meter::new(false))
        .unwrap();
    let image = image.unwrap();
    let identity = image.identity;
    image
        .publish_prepared_inputs(&prefix.path().join("inputs"))
        .unwrap();
    drop((image, scratch));
    let install = register(prefix.path(), identity, ContentHash::of_bytes(b"prepared"));
    for (source, expected) in [
        (source, Some(identity)),
        ("pub fn answer() -> u64 { 43 }\n", None),
    ] {
        let consumer = tempfile::tempdir().unwrap();
        let dependency = lib(source);
        let (root, _) = library(dependency.clone());
        let bindings = BTreeMap::from([(
            "lib".to_owned(),
            (dependency.id.clone(), Binding::Exact(root)),
        )]);
        let app = content("fixture.test/app", "pub fn main() {}\n", bindings);
        let app = archive(&consumer.path().join("app.hpkg"), app, vec![dependency]);
        let resolved = PackageDir::from_archive(&app, || Ok(None)).unwrap();
        let mut request = library_request(CORE, consumer.path());
        request.inputs.packages.extend(resolved.dependencies);
        request.inputs.packages.push(resolved.package);
        request.capture_sources().unwrap();
        driver
            .select_prepared_library(&install, TARGET, &mut request)
            .unwrap();
        assert_eq!(driver.prepared_image.take(), expected);
    }
}

#[test]
fn a_prepared_provider_name_without_toolchain_supply_grants_no_authority() {
    for name in ["runner", "telemetry"] {
        for supplied in [false, true] {
            let prefix = tempfile::tempdir().unwrap();
            let scratch = tempfile::tempdir().unwrap();
            let file = scratch.path().join(format!("{name}.hirsel"));
            std::fs::write(&file, "pub fn ready() -> bool { true }\n").unwrap();
            let mut request = library_request(CORE, scratch.path());
            request
                .inputs
                .packages
                .push(hirsel_core_resolve::PackageManifest {
                    package: PackageId::v1(name),
                    comptime: Default::default(),
                    sources: vec![hirsel_core_resolve::ModuleSource::disk(
                        file,
                        vec![name.to_owned()],
                        false,
                    )],
                    dependencies: vec![PackageId::v1("core")],
                    namespace: None,
                    toolchain: supplied,
                });
            let (_, image) = Driver::new(COMPILER)
                .produce_image(request, &mut Meter::new(false))
                .unwrap();
            let image = image.unwrap();
            let identity = image.identity;
            let mut supply = prepared_suppliers(&image.directory().unwrap());
            supply.push(super::prepared_laws::app_supply(false));
            image
                .publish_prepared_inputs(&prefix.path().join("inputs"))
                .unwrap();
            drop(image);

            let mut fixture = Fixture::leaf();
            let code = CodeStore::new(prefix.path().join("code"));
            for (key, bytes) in &fixture.objects {
                code.put(key.kind, bytes).unwrap();
            }
            let pair = fixture.recipe.bodies[0];
            let mut record = PreparedLibrary::new(COMPILER.0, identity, TARGET, supply);
            super::prepared_laws::verify(
                &mut record,
                &fixture,
                &pair,
                super::prepared_laws::UNBOUND,
            );
            let digest = record.publish(prefix.path()).unwrap();
            let installed = register(prefix.path(), identity, digest);
            let admit = |recipe: &hirsel_core_ir::release_recipe::Recipe| {
                let root = code.put(ObjectKind::Recipe, &recipe.encode()).unwrap().hash;
                admit_local_installed(
                    COMPILER,
                    &code,
                    root,
                    &limits(),
                    &NativeSemantics,
                    &installed,
                )
                .map(drop)
            };
            fixture.recipe.prepared = vec![digest];
            admit(&fixture.recipe).unwrap();
            fixture.recipe.toolchain = vec![PackageId::v1(name)];
            let budget = crate::code_admission::limits::local_budget();
            let resolved = hirsel_code_admission::prepared::resolve_in(
                &installed.root,
                &installed.registration,
                COMPILER,
                &fixture.recipe,
                &budget.debit(),
            );
            assert_eq!(
                resolved.is_ok(),
                supplied,
                "{name}: out-of-process resolution"
            );
            let claimed = admit(&fixture.recipe);
            if supplied {
                claimed.unwrap();
            } else {
                assert!(
                    matches!(
                        claimed,
                        Err(AdmissionError::Binding("prepared library supplier"))
                    ),
                    "{name}: {:?}",
                    claimed.err()
                );
            }
        }
    }
}

#[test]
fn an_explicit_driver_archive_is_refused_like_a_named_driver_package() {
    use hirsel_pkg::package_content::DriverContent;
    use hirsel_pkg::package_manifest::DriverEntry;
    let prefix = tempfile::tempdir().unwrap();
    let mut registration = Registration::default();
    let runtime =
        hirsel_pkg::installed::registration::runtime_path(TARGET, ContentHash::of_bytes(b""));
    (registration.runtimes).insert((Flavour::PLAIN, TARGET.to_owned()), runtime.clone());
    registration.write(prefix.path()).unwrap();
    let runtime_file = prefix.path().join(&runtime);
    std::fs::create_dir_all(runtime_file.parent().unwrap()).unwrap();
    std::fs::write(&runtime_file, b"").unwrap();
    let libraries = tempfile::tempdir().unwrap();
    let std_dir = libraries.path().join("std");
    std::fs::create_dir_all(libraries.path().join("core")).unwrap();
    std::fs::create_dir_all(&std_dir).unwrap();
    std::fs::write(libraries.path().join("core/lib.hirsel"), CORE).unwrap();
    std::fs::write(
        std_dir.join("lib.hirsel"),
        "pub fn ready() -> bool { true }\n",
    )
    .unwrap();
    std::fs::write(
        std_dir.join("hirsel.hcfg"),
        r#"pkg_v1.Package(name: "std", version: "1.0.0", charge: ChargeV1, sources: [("lib.hirsel", "lib")], dependencies: [])"#,
    )
    .unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let prepare = |open: Option<&str>| {
        let mut lib = content(
            "fixture.test/lib",
            "pub fn answer() -> u64 { 42 }\n",
            BTreeMap::new(),
        );
        lib.extension.driver = open.map(|alias| DriverContent {
            open_alias: alias.to_owned(),
            entry: DriverEntry::Process,
            protocol: None,
            callables: BTreeMap::new(),
        });
        let path = scratch.path().join(format!("lib-{}.hpkg", open.is_some()));
        archive(&path, lib, Vec::new());
        Installed::prepare_libraries(
            COMPILER,
            prefix.path(),
            TARGET,
            Some(libraries.path()),
            &[path.to_str().unwrap().to_owned()],
        )
    };
    let inputs = prefix
        .path()
        .join(install_layout::PACKAGES)
        .join("library-inputs");
    let refused = prepare(Some("client")).unwrap_err().to_string();
    assert_eq!(
        refused,
        "fixture.test/lib@1 is a driver; it is prepared only bound to a client"
    );
    assert!(
        !inputs.exists(),
        "a refused driver archive writes no library inputs"
    );
    let control = prepare(None).map_err(|error| error.to_string());
    assert!(!control.is_err_and(|error| error.contains("is a driver")));
    assert!(
        inputs.is_dir(),
        "the closed control archive reaches image production"
    );
}

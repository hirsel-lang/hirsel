use super::*;
use crate::request::test_command::Schedule;
use hirsel_core_resolve::CorpusManifest;
use std::path::Path;

fn subject() -> PackageManifest {
    PackageManifest::mapped(
        Path::new("src"),
        PackageId::v1("demo"),
        Vec::new(),
        false,
        vec![PackageId::v1("std")],
    )
}

fn source(file: &str, module: &str, text: &'static str) -> ModuleSource {
    ModuleSource {
        captured: Some(CapturedSource {
            bytes: text.into(),
            name: Some(format!("src/{file}")),
            on_disk: false,
            test: false,
        }),
        ..ModuleSource::disk(file.into(), vec![module.into()], false)
    }
}

#[test]
fn doc_examples_schedule_installs_tests_with_original_locations() {
    let mut pkg = subject();
    let mut owner = Some(pkg.package.clone());
    let mut test = source("0", "math", "//! ```hirsel\n//! wrong()\n//! ```");
    test.captured.as_mut().unwrap().test = true;
    pkg.sources = vec![
        source("z", "math", "//! ```hirsel\n//! later()\n//! ```"),
        source("b", "broken", "//! ```hirsel\n//! missing()"),
        test,
        source(
            "a",
            "math",
            "//! Double\n//! ```hirsel\n//! assert(2 + 2 == 4)\n//! ```",
        ),
    ];
    let mut occupied = subject();
    occupied.package = PackageId::v1("local/hirsel_doc_examples");
    let mut request = CheckRequest {
        inputs: CorpusManifest {
            core: PackageId::v1("core"),
            packages: vec![pkg, occupied],
        },
        store: Default::default(),
        library: hirsel_core_driver::LibraryInput::Sources,
        entry: None,
        manifest: None,
    };
    let mut schedule = Schedule {
        doc: true,
        ..Schedule::default()
    };
    schedule
        .resolve(&mut request, &mut owner, None, vec![])
        .unwrap();
    let generated = &request.inputs.packages[2];
    assert_eq!(owner.as_ref(), Some(&generated.package));
    assert_eq!(
        generated.package,
        PackageId::v1("local/hirsel_doc_examples_")
    );
    let aliases = &generated.namespace.as_ref().unwrap().aliases;
    assert_eq!(aliases["package"], PackageId::v1("demo"));
    assert_eq!(aliases["std"], PackageId::v1("std"));
    assert_eq!(generated.sources.len(), 1);
    let src = &generated.sources[0];
    assert_eq!(src.modules, ["examples", "math"]);
    assert_eq!(src.file, Path::new("a"));
    let capture = src.captured.as_ref().unwrap();
    assert!(capture.test && !capture.on_disk);
    assert_eq!(capture.name.as_deref(), Some("doc example in src/a"));
    assert_eq!(
        &capture.bytes[..],
        b"\n@test fn example() -> Result[(), ()] waits {\nassert(2 + 2 == 4)\nOk(())\n}\n"
    );
    let locations = schedule.doc_locations.unwrap();
    let (path, site) = locations.first_key_value().unwrap();
    assert_eq!(
        path.to_string(),
        "local/hirsel_doc_examples_@1/examples/math/example"
    );
    assert_eq!(site, "src/a:3:1");
}

#[test]
fn doc_examples_publication_only_reads_the_first_source_of_each_module() {
    let mut pkg = subject();
    let mut earlier = source("z", "demo", "//! no example");
    earlier.package_path = Some("a".into());
    let mut later = ModuleSource::disk("missing".into(), vec!["demo".into()], false);
    later.package_path = Some("b".into());
    pkg.sources = vec![later, earlier];
    assert!(examples(&pkg).unwrap().is_empty());
    pkg.sources.pop();
    assert_eq!(
        examples(&pkg).err().unwrap().kind(),
        io::ErrorKind::NotFound
    );
}

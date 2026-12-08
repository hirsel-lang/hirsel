//! LANG-20 and PROG-10 laws the corpus cannot state: a library image carries its
//! computed values, and assertions are numbered across a module's files.
use super::*;
use crate::tests::{library_request, request};
use crate::{CoreImage, Driver, LibraryInput, Meter, PackageManifest, package};

thread_local! { static REFUSE_HOST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
pub(super) fn fail_host_once(path: &DefPath) -> bool {
    path.0.name == "HOST_RETRY" && REFUSE_HOST.replace(false)
}

#[test]
fn host_stop_is_not_admission_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let input = || {
        library_request(
            "fn f() -> u64 { 41 }\npub const HOST_RETRY: u64 = f()\n",
            dir.path(),
        )
    };
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    REFUSE_HOST.set(true);
    let (p, image) = driver
        .produce_package(
            crate::image::ImageInput::prepare(input(), false).unwrap(),
            &mut Meter::new(false),
            false,
            ContentHash::default(),
        )
        .unwrap();
    assert!(image.is_none() && p.diagnostics.is_empty() && p.comptime_resource_stop);
    assert!(
        p.resources
            .iter()
            .any(|r| r.message.contains("host memory"))
    );
    assert!(
        crate::request_record::Value::of(crate::request_record::Answer {
            product: &p,
            diagnostics: &[],
            incomplete: &[],
            resources: &[],
            reach: None,
            native: None,
        })
        .is_none(),
        "a host stop must not become a recorded reply"
    );
    let (p, image) = driver
        .produce_image(input(), &mut Meter::new(false))
        .unwrap();
    assert!(image.is_some() && p.accepted());
}

fn path(full: &str) -> DefPath {
    DefPath::from_full(full).unwrap()
}

/// A program reading a library's computed constant through its image takes the
/// image's value and runs no initialiser; the library's passing assertion does
/// not refuse the import. 12 * 12 = 144, by hand.
#[test]
fn image_values_answer_library_constants_without_a_run() {
    let lib = tempfile::tempdir().unwrap();
    let source = "fn square(n: u64) -> u64 { n * n }\npub const AREA: u64 = square(12)\nfn holds() {}\nconst _: () = holds()\n";
    let (_, image) = Driver::new(hirsel_compiler_id::IDENTITY)
        .produce_image(library_request(source, lib.path()), &mut Meter::new(false))
        .unwrap();
    assert!(image.is_some());
    let image = CoreImage::open(hirsel_compiler_id::IDENTITY, &lib.path().join("store"))
        .unwrap()
        .unwrap();
    for (knob, small) in [
        ("steps", 1),
        ("bytes", 0),
        ("activations", 1),
        ("package_steps", 1),
    ] {
        let mut different = library_request(source, lib.path());
        let policy = &mut different.inputs.packages[0].comptime;
        match knob {
            "steps" => policy.steps = small,
            "bytes" => policy.bytes = small,
            "activations" => policy.activations = small as u32,
            _ => policy.package_steps = small,
        }
        assert!(!different.use_image(image.clone()).unwrap(), "{knob}");
        assert!(!different.inputs.packages[0].sources.is_empty());
        different.inputs.packages[0].sources.clear();
        different.library = LibraryInput::Image(image.clone());
        let incompatible =
            Driver::new(hirsel_compiler_id::IDENTITY).check(different, &mut Meter::new(false));
        assert!(
            incompatible
                .err()
                .is_some_and(|e| e.to_string().contains("incompatible")),
            "{knob}"
        );
    }
    // Both initializers return. The source-product shortcut must still check
    // their aggregate before returning an image; an exact repeat may import it.
    let cache = tempfile::tempdir().unwrap();
    for limit in [1, 2, 1, 2] {
        let mut req = library_request(source, lib.path());
        req.inputs.packages[0].comptime.package_steps = limit;
        match crate::product::PackageProduct::sources(
            hirsel_compiler_id::IDENTITY,
            req.inputs,
            cache.path(),
            &mut Meter::new(false),
        ) {
            Ok(_) => assert_eq!(limit, 2),
            Err(e) => {
                assert_eq!(limit, 1, "{e}");
                let rejection = e
                    .get_ref()
                    .unwrap()
                    .downcast_ref::<crate::checked::RejectedCheck>()
                    .unwrap();
                assert!(
                    rejection
                        .product
                        .diagnostics
                        .iter()
                        .any(|d| d.rule == "LANG-20" && d.message.contains("package_steps=1")),
                    "{e}"
                );
            }
        }
    }
    std::fs::remove_file(lib.path().join("main.hirsel")).unwrap();
    let app = tempfile::tempdir().unwrap();
    let mut req = request("fn area() -> u64 { lib.AREA }\n", app.path());
    req.library = LibraryInput::Image(image);
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    assert!(
        product.accepted(),
        "{:?} {:?}",
        product.diagnostics,
        product.incomplete
    );
    for target in Target::ALL {
        let value = product
            .computed(&path("core@1/lib/AREA"), target)
            .value
            .unwrap();
        assert_eq!(value.value, StaticValue::Bits(144));
    }
    assert!(
        product.constant_values.published().is_empty(),
        "the app ran an initialiser"
    );
}

#[test]
fn derived_assertions_do_not_grant_image_bounds_or_mask_producer_edits() {
    let lib = tempfile::tempdir().unwrap();
    let app = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut meter = Meter::new(false);
    let words = ": plain + inert + noalloc_drop + packed + streamable";
    let source =
        format!("type Hidden {{ n: u64 }}\npub opaque type Tagged{words} {{ hidden: Hidden }}\n");
    let mut summary = None;
    for text in [source.replace(words, ""), source.clone()] {
        let (product, image) = driver
            .produce_image(library_request(&text, lib.path()), &mut meter)
            .unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);
        assert!(image.is_some());
        let image = CoreImage::open(hirsel_compiler_id::IDENTITY, &lib.path().join("store"))
            .unwrap()
            .unwrap();
        let rows = image.declarations().unwrap();
        let hirsel_core_front::Def::Type(d) = rows.paths.get(&path("core@1/lib/Tagged")).unwrap()
        else {
            panic!()
        };
        let tagged = &rows.decls[d.index()];
        assert_eq!(tagged.declared, 0);
        let facts = (
            tagged.summary.kind_fixed,
            tagged.summary.holds,
            tagged.summary.holds_params.clone(),
            tagged.summary.drop_admits,
            tagged.summary.bound_params.clone(),
            tagged.summary.encoding,
            tagged.summary.encoding_params.clone(),
            tagged.summary.recipe.clone(),
        );
        if let Some(first) = &summary {
            assert_eq!(first, &facts);
        }
        summary = Some(facts);
        let mut req = request(
            "fn use_all[T: plain + inert + noalloc_drop + packed + streamable](t: T) -> T { t }\nfn use_tag(t: lib.Tagged) -> lib.Tagged { use_all(t) }\n",
            app.path(),
        );
        req.library = LibraryInput::Image(image);
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(req, &mut meter)
            .unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);
    }
    let bad = source.replace("n: u64", "n: own fn()");
    for product in [
        driver
            .check(library_request(&bad, lib.path()), &mut meter)
            .unwrap(),
        {
            let fresh = tempfile::tempdir().unwrap();
            let (p, image) = Driver::new(hirsel_compiler_id::IDENTITY)
                .produce_image(library_request(&bad, fresh.path()), &mut meter)
                .unwrap();
            assert!(image.is_none());
            p
        },
    ] {
        assert!(
            product
                .diagnostics
                .iter()
                .any(|r| r.rule == "OWN-4" && r.message.contains("cannot assert `inert`")),
            "{:?}",
            product.diagnostics
        );
    }
}

/// The k-th assertion of a module, its files in index order and each file's items
/// in order, is `_$k` (PROG-10): the failing one here is the third, `_$2`.
#[test]
fn assertions_are_numbered_across_a_module_files_in_index_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("fn holds() {}\nconst _: () = holds()\n", dir.path());
    let second = dir.path().join("second.hirsel");
    std::fs::write(
        &second,
        "fn zero() -> u8 { 0 }\nfn bad() { let _ = 1u8 / zero() }\nconst _: () = holds()\nconst _: () = bad()\n",
    )
    .unwrap();
    let mut source = req.inputs.packages[0].sources[0].clone();
    source.file = second;
    req.inputs.packages[0].sources.push(source);
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    let messages: Vec<&str> = product
        .diagnostics
        .iter()
        .filter(|d| d.rule == "LANG-20")
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "constant app@1/main/_$2 is refused: it fails with Division, in app@1/main/bad from app@1/main/_$2"
        ]
    );
}

#[test]
fn run_identity_is_not_value_or_code_identity() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut previous = None;
    for (steps, bytes, activations, package_steps) in [
        (4, 0, 2, 5),
        (5, 0, 2, 5),
        (6, 32, 3, 10),
        (4, 32, 3, 10),
        (6, 0, 2, 5),
        (6, 32, 2, 5),
        (6, 32, 3, 5),
        (6, 32, 3, 10),
    ] {
        let mut req = request(
            "fn count(n: u64) -> u64 { let mut i: u64 = 0; while i < n { i += 1 }; i }\nconst X: u64 = count(3)\n",
            dir.path(),
        );
        req.inputs.packages[0].comptime = ComptimeEnvelope {
            steps,
            bytes,
            activations,
            package_steps,
        };
        let product = driver.check(req, &mut Meter::new(false)).unwrap();
        let evaluation = product.computed(&path("app@1/main/X"), Target::ALL[0]);
        if steps == 4 {
            assert!(!product.accepted());
            assert!(matches!(
                evaluation.value,
                Err(Failure::Budget {
                    kind: "steps",
                    limit: 4,
                    ..
                })
            ));
        } else {
            assert!(product.accepted(), "{:?}", product.diagnostics);
            let v = evaluation.value.unwrap();
            assert_eq!((&v.value, v.steps), (&StaticValue::Bits(3), 5));
            let evidence = (evaluation.address.unwrap(), v.hash);
            if let Some(other) = previous.replace(evidence) {
                assert_eq!(other, evidence);
            }
        }
    }
}

/// Entry + call + three back edges: five steps per declaration even on a hit.
#[test]
fn package_budget_refuses_the_constant_past_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    for (first, second) in [("Z", "A"), ("A", "Z")] {
        let source = format!(
            "fn count(n: u64) -> u64 {{ let mut i: u64 = 0; while i < n {{ i += 1 }}; i }}\nconst {first}: u64 = count(3)\nconst {second}: u64 = count(3)\n"
        );
        for limit in [9, 10, 9] {
            let mut req = request(&source, dir.path());
            req.inputs.packages[0].comptime.package_steps = limit;
            let product = driver.check(req, &mut Meter::new(false)).unwrap();
            if limit == 10 {
                assert!(product.accepted(), "{:?}", product.diagnostics);
                let value = product
                    .computed(&path("app@1/main/A"), Target::ALL[0])
                    .value
                    .unwrap();
                assert_eq!((value.steps, &value.value), (5, &StaticValue::Bits(3)));
            } else {
                let [d] = &product.diagnostics[..] else {
                    panic!("{:?}", product.diagnostics)
                };
                assert_eq!(d.rule, "LANG-20");
                assert!(
                    d.message.contains(&format!("main/{second} is refused")),
                    "{}",
                    d.message
                );
                assert!(d.message.contains("package_steps=9"), "{}", d.message);
            }
        }
    }
    assert!(!super::spend(&mut (u64::MAX - 1), 2, u64::MAX));
}

/// Linux crosses in the first module; the other targets first cross in the
/// second. A package fold shared across targets attributes this incorrectly.
#[test]
fn target_costs_choose_the_first_crossing_across_modules() {
    let dir = tempfile::tempdir().unwrap();
    let core = tempfile::tempdir().unwrap();
    let mut target = library_request(
        "pub type Os: key = Linux | Macos | Ios | Freestanding\npub const os: Os\n",
        core.path(),
    )
    .inputs
    .packages
    .remove(0);
    target.sources[0].modules = vec!["target".into()];
    let source = "pub fn count(n: u64) -> u64 { let mut i: u64 = 0; while i < n { i += 1 }; i }\nfn per_os() -> u64 { match target.os { Linux => count(3), Macos => 0, Ios => 0, Freestanding => 0 } }\nconst Z: u64 = per_os()\n";
    let mut req = request(source, dir.path());
    let mut second = req.inputs.packages[0].sources[0].clone();
    second.modules = vec!["second".into()];
    second.file = dir.path().join("second.hirsel");
    std::fs::write(&second.file, "const A: u64 = main.count(3)\n").unwrap();
    req.inputs.packages[0].sources.push(second);
    req.inputs.packages[0].dependencies.push(package("core"));
    req.inputs.packages.push(target);
    req.inputs.packages[0].comptime.package_steps = 5;
    let p = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    let [d] = &p.diagnostics[..] else {
        panic!("{:?}", p.diagnostics)
    };
    assert_eq!(d.rule, "LANG-20");
    assert!(
        d.message.contains("main/Z") && d.message.ends_with("for target x86_64-unknown-linux-gnu"),
        "{}",
        d.message
    );
}

/// A closed-list function without a body, called through a function value, still
/// stops the run that reaches it (LANG-20): its value adapter carries the mark.
#[test]
fn closed_kernel_called_through_a_value_refuses_the_constant() {
    let dir = tempfile::tempdir().unwrap();
    let source =
        "fn via() -> u64 { let f = unique.new\n let _ = f()\n 1 }\nconst VIA: u64 = via()\n";
    let mut req = request(source, dir.path());
    let core = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/core");
    req.inputs.packages[0].dependencies.push(package("core"));
    req.inputs
        .packages
        .push(PackageManifest::directory(&core, package("core"), true).unwrap());
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(req, &mut Meter::new(false))
        .unwrap();
    let messages: Vec<&str> = product
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert!(
        messages.len() == 1
            && messages[0].starts_with(
                "constant app@1/main/VIA is refused: it reaches unique.new, on the closed list"
            ),
        "{messages:?}"
    );
}

/// A diamond read does not charge its producer again, nor transfer the
/// producer's admission to the consumer. Unused assertions still spend once.
#[test]
fn package_folds_cover_all_files_and_only_charge_their_owner() {
    let app = tempfile::tempdir().unwrap();
    let lib = tempfile::tempdir().unwrap();
    let src = "fn leaf() -> u64 { 3 }\npub const Z: u64 = leaf()\n";
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    for (producer, consumer, refused) in [
        (2, 4, Some("vendor@1/lib/_$0")),
        (4, 3, None),
        (4, 2, Some("app@1/main/ANSWER")),
        (2, 99, Some("vendor@1/lib/_$0")),
    ] {
        let mut dependency = library_request(src, lib.path()).inputs.packages.remove(0);
        dependency.package = package("vendor");
        let mut second = dependency.sources[0].clone();
        second.file = lib.path().join("z.hirsel");
        std::fs::write(&second.file, "fn holds() {}\nconst _: () = holds()\n").unwrap();
        dependency.sources.push(second);
        dependency.comptime.package_steps = producer;
        let mut req = request(
            "const L: u64 = vendor.lib.Z\nconst R: u64 = vendor.lib.Z\nconst ANSWER: u64 = L + R\n",
            app.path(),
        );
        req.inputs.packages[0].dependencies.push(package("vendor"));
        req.inputs.packages[0].comptime.package_steps = consumer;
        req.inputs.packages.push(dependency);
        let checked = driver.check(req, &mut Meter::new(false)).unwrap();
        match refused {
            None => {
                assert!(checked.accepted(), "{:?}", checked.diagnostics);
                let value = checked
                    .computed(&path("app@1/main/ANSWER"), Target::ALL[0])
                    .value
                    .unwrap();
                assert_eq!((&value.value, value.steps), (&StaticValue::Bits(6), 1));
            }
            Some(site) => {
                let [d] = &checked.diagnostics[..] else {
                    panic!("{:?}", checked.diagnostics)
                };
                assert_eq!(d.rule, "LANG-20");
                assert!(
                    d.message.contains(site) && d.message.contains("package_steps="),
                    "{}",
                    d.message
                );
            }
        }
    }
}

//! A link needs the contained runtime archive exactly when one of its
//! reached foreign leaves is a contained module. Native foreign code alone,
//! however much of it, links against the base archive.
use super::{Engine, foreign};
use hirsel_core_ids::{ContentHash, DefPath, ForeignThread};
use hirsel_core_ir::release_recipe::{ContainedImports, ForeignCode, ForeignLeaf, ObjectRef};

fn leaf(name: &str, code: ForeignCode) -> ForeignLeaf {
    ForeignLeaf {
        module: DefPath::from_full(&format!("fixture@1/{name}/m")).unwrap(),
        symbols: format!("{name}$"),
        code,
        functions: vec![],
    }
}

fn engine(leaves: &[ForeignLeaf]) -> Engine {
    let (_, _, modules) = foreign::Function::collect(leaves, None);
    let planned = foreign::engine(&modules);
    // A release recipe's foreign checks select before the plan exists.
    assert_eq!(foreign::reached_engine(leaves), planned);
    planned
}

#[test]
fn foreign_handle_constructor_requires_a_reached_release() {
    use cranelift_module::Module as _;
    use hirsel_core_ir::{Identity, release_recipe::ForeignFunction};

    let mut native = leaf(
        "native",
        ForeignCode::Native {
            thread: ForeignThread::Any,
            targets: vec![],
        },
    );
    native.functions.push(ForeignFunction {
        identity: Identity::plain(DefPath::from_full("fixture@1/native/m/make").unwrap()),
        header: "(core@1/core/Foreign[fixture@1/api/I])->core@1/core/Option[core@1/foreign/Ptr[fixture@1/api/Obj]]".into(),
    });
    let (functions, _, modules) = foreign::Function::collect([&native], None);
    let target = crate::host::HOST_TARGET;
    let mut object = super::object(target).unwrap();
    let mut unwind = super::Unwind::new(object.isa()).unwrap();
    assert_eq!(
        foreign::emit(
            &mut object,
            &mut unwind,
            target.c_abi(),
            &functions,
            &modules
        )
        .unwrap_err(),
        "FFI-5: no reached release for fixture@1/api/Obj"
    );
}

#[test]
fn only_a_reached_contained_module_selects_the_contained_archive() {
    let native = |name| {
        leaf(
            name,
            ForeignCode::Native {
                thread: ForeignThread::Own,
                targets: vec![],
            },
        )
    };
    let wasm = leaf(
        "wasm",
        ForeignCode::Wasm {
            module: ObjectRef {
                hash: ContentHash([7; 32]),
                len: 8,
            },
            imports: ContainedImports::default(),
        },
    );
    assert_eq!(engine(&[]), Engine::Base);
    assert_eq!(engine(&[native("a"), native("b")]), Engine::Base);
    assert_eq!(engine(&[native("a"), wasm.clone()]), Engine::Contained);
    assert_eq!(engine(&[wasm]), Engine::Contained);
}

/// A GNU archive whose symbol table names `symbols`: all the selection
/// reads of a runtime archive.
fn archive(symbols: &[&str]) -> Vec<u8> {
    let mut table = u32::try_from(symbols.len()).unwrap().to_be_bytes().to_vec();
    table.extend(std::iter::repeat_n(0u8, 4 * symbols.len()));
    for symbol in symbols {
        table.extend(symbol.as_bytes());
        table.push(0);
    }
    let mut bytes = b"!<arch>\n".to_vec();
    let header = format!(
        "{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n",
        "/",
        0,
        0,
        0,
        0,
        table.len()
    );
    bytes.extend(header.as_bytes());
    bytes.extend(table);
    bytes
}

#[test]
fn a_link_takes_the_archive_its_reach_selects_or_stops() {
    use crate::native::{Link, NativeOptions, RuntimeArchive};
    use hirsel_core_ids::CompilerIdentity;
    use hirsel_core_layout::Target;
    use std::path::{Path, PathBuf};

    let dir = tempfile::tempdir().unwrap();
    let call = hirsel_core_layout::abi_layout::contained_v4::CALL_SYMBOL;
    let write = |name: &str, symbols: &[&str]| {
        let path = dir.path().join(name);
        std::fs::write(&path, archive(symbols)).unwrap();
        path
    };
    let base = write("base.a", &["hirsel_core_rt_entry"]);
    let contained = write("contained.a", &["hirsel_core_rt_entry", call]);
    let options = |target: Target, runtime: &Path, twin: Option<&Path>| {
        let mut options = NativeOptions::development(
            CompilerIdentity::new(ContentHash([0; 32])),
            target.triple().to_owned(),
            runtime.to_owned(),
            Link::Driver(PathBuf::new()),
            dir.path().join("out"),
            dir.path().join("cas"),
        );
        options.bind_runtime_pair(
            RuntimeArchive::explicit(runtime.to_owned()),
            twin.map(|path| RuntimeArchive::explicit(path.to_owned())),
        );
        options
    };
    let linked = |options: &NativeOptions, engine: Engine| -> Result<PathBuf, String> {
        match options.for_engine(engine) {
            Ok(selected) => Ok(selected.linked_runtime().unwrap().to_owned()),
            Err(stop) => Err(stop.to_string()),
        }
    };
    let linux = Target::X86_64Linux;
    let pair = options(linux, &base, Some(&contained));

    // Nothing links before the build's reach selects an archive.
    assert!(pair.linked_runtime().is_err());
    assert_eq!(linked(&pair, Engine::Base), Ok(base.clone()));
    assert_eq!(linked(&pair, Engine::Contained), Ok(contained.clone()));
    let chosen = pair.for_engine(Engine::Base).ok().unwrap();
    assert!(chosen.for_engine(Engine::Contained).is_err());

    // A contained reach never falls back to the base archive.
    let missing = linked(&options(linux, &base, None), Engine::Contained).unwrap_err();
    assert!(
        missing.contains("has no contained runtime archive"),
        "{missing}"
    );
    let mut rebound = pair.clone();
    rebound.bind_runtime_pair(RuntimeArchive::explicit(base.clone()), None);
    assert!(
        linked(&rebound, Engine::Contained)
            .unwrap_err()
            .contains("has no contained runtime archive")
    );
    let ios = Target::Aarch64Ios;
    let unsupported =
        linked(&options(ios, &base, Some(&contained)), Engine::Contained).unwrap_err();
    assert!(unsupported.contains(&format!(
        "contained modules are unsupported on {}",
        ios.triple()
    )));
    assert_eq!(
        linked(&options(ios, &base, None), Engine::Base),
        Ok(base.clone())
    );

    let stale = write(
        "stale.a",
        &["hirsel_core_rt_entry", "hirsel_core_contained_call_v3"],
    );
    for (engine, pair) in [
        (Engine::Base, options(linux, &stale, Some(&contained))),
        (Engine::Contained, options(linux, &base, Some(&stale))),
    ] {
        let error = linked(&pair, engine).unwrap_err();
        assert!(error.contains(call) && error.contains("stale.a"), "{error}");
    }

    // An archive given for the other engine's slot is refused, both ways.
    let swapped = options(linux, &contained, Some(&base));
    for engine in [Engine::Base, Engine::Contained] {
        let error = linked(&swapped, engine).unwrap_err();
        assert!(
            error.contains("this slot requires a runtime archive"),
            "{error}"
        );
    }
}

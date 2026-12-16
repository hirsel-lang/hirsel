use super::*;
use crate::native::Link;
use object::write::{Object, Relocation, Symbol, SymbolSection};
use object::{
    Architecture, BinaryFormat, Endianness, SectionKind, SymbolFlags, SymbolKind, SymbolScope,
};
use std::cell::RefCell;

#[derive(Default)]
pub struct Trace {
    pub parts: Vec<(ContentHash, ContentHash, Option<ContentHash>)>,
    pub installed_reads: u64,
    pub matched: BTreeMap<Identity, ContentHash>,
    pub packed_roots: BTreeSet<Identity>,
    pub residual_roots: BTreeSet<Identity>,
    /// Each residual unit the Place neither enters nor calls from another
    /// residual unit.
    pub uncalled: BTreeSet<Identity>,
    pub mismatch: Option<Identity>,
    pub blocked: Vec<(Identity, String)>,
    change_site: Option<Identity>,
    require_installed: bool,
    std_only: bool,
}

thread_local! {
    static TRACE: RefCell<Option<Trace>> = const { RefCell::new(None) };
}

pub fn capture<R>(run: impl FnOnce() -> R) -> (R, Trace) {
    collect(Trace::default(), run)
}

pub fn capture_installed<R>(change_site: Option<Identity>, run: impl FnOnce() -> R) -> (R, Trace) {
    collect(
        Trace {
            change_site,
            require_installed: true,
            ..Trace::default()
        },
        run,
    )
}

pub fn capture_std_only<R>(run: impl FnOnce() -> R) -> (R, Trace) {
    collect(
        Trace {
            std_only: true,
            require_installed: true,
            ..Trace::default()
        },
        run,
    )
}

pub(super) fn std_only() -> bool {
    TRACE.with_borrow(|trace| trace.as_ref().is_some_and(|trace| trace.std_only))
}

fn collect<R>(trace: Trace, run: impl FnOnce() -> R) -> (R, Trace) {
    TRACE.set(Some(trace));
    let result = run();
    (result, TRACE.take().expect("active std selection trace"))
}

pub const INSTALLED_REFUSED: &str = "the installed std side did not match the selected recipe";

pub(super) fn before_fallback() -> Result<(), NativeStop> {
    if TRACE.with_borrow(|trace| trace.as_ref().is_some_and(|trace| trace.require_installed)) {
        return Err(NativeStop::Entry(INSTALLED_REFUSED.into()));
    }
    Ok(())
}

pub(super) fn observe_owner(
    identity: &Identity,
    unit: &Unit,
    installed: ContentHash,
) -> io::Result<ContentHash> {
    TRACE.with_borrow_mut(|trace| {
        let Some(trace) = trace.as_mut() else {
            return unit.owner();
        };
        let candidate = if trace.change_site.as_ref() == Some(identity) {
            let mut annex = unit.annex().clone();
            let site = annex
                .0
                .iter_mut()
                .flatten()
                .flat_map(|f| {
                    f.instructions
                        .iter_mut()
                        .chain(&mut f.terminators)
                        .flatten()
                })
                .next()
                .expect("the selected std caller has a source site");
            site.line += 1;
            let mut changed = unit.clone();
            changed.code.annex.hash = annex.hash();
            changed.owner()?
        } else {
            unit.owner()?
        };
        if candidate == installed {
            trace.matched.insert(identity.clone(), installed);
        } else {
            trace.mismatch = Some(identity.clone());
        }
        Ok(candidate)
    })
}

pub(super) fn selected(objects: &[ObjectProduct], installed_reads: u64) {
    TRACE.with_borrow_mut(|trace| {
        if let Some(trace) = trace {
            trace.installed_reads += installed_reads;
            trace.parts.extend(objects.iter().map(|object| {
                let bytes = object.read();
                let debug = object
                    .staged_debug
                    .as_ref()
                    .map(|range| ContentHash::of_bytes(&encode(&range.debug().unwrap()).unwrap()));
                (object.key, ContentHash::of_bytes(&bytes), debug)
            }));
        }
    });
}

pub(super) fn packed_roots<'a>(roots: impl Iterator<Item = &'a Identity>) {
    TRACE.with_borrow_mut(|trace| {
        if let Some(trace) = trace {
            trace.packed_roots.extend(roots.cloned());
        }
    });
}

pub(super) fn blocked<'a>(rows: impl Iterator<Item = &'a (Identity, selection::Witness)>) {
    TRACE.with_borrow_mut(|trace| {
        if let Some(trace) = trace {
            (trace.blocked).extend(rows.map(|(id, witness)| (id.clone(), witness.to_string())));
        }
    });
}

pub(in crate::native) fn residual_roots(units: &BTreeMap<Identity, Unit>, entered: &[Identity]) {
    TRACE.with_borrow_mut(|trace| {
        let Some(trace) = trace else { return };
        let mut called: BTreeSet<Identity> = entered.iter().cloned().collect();
        for (identity, unit) in units {
            let module = unit.unbound();
            called.extend(
                (module.functions.iter())
                    .filter(|function| function.body.is_none())
                    .map(|function| module.identity(function.instance))
                    .filter(|callee| callee != identity),
            );
        }
        trace.residual_roots.extend(units.keys().cloned());
        trace
            .uncalled
            .extend(units.keys().filter(|id| !called.contains(*id)).cloned());
    });
}

#[cfg(test)]
fn elf(name: &str, callee: Option<&str>) -> Vec<u8> {
    let mut object = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
    let section = object.add_section(
        vec![],
        format!(".text.{name}").into_bytes(),
        SectionKind::Text,
    );
    let code: &[u8] = if callee.is_some() {
        &[0xe8, 0, 0, 0, 0, 0xc3]
    } else {
        &[0xc3]
    };
    object.append_section_data(section, code, 1);
    object.add_symbol(Symbol {
        name: name.into(),
        value: 0,
        size: code.len() as u64,
        kind: SymbolKind::Text,
        scope: SymbolScope::Linkage,
        weak: false,
        section: SymbolSection::Section(section),
        flags: SymbolFlags::None,
    });
    if let Some(callee) = callee {
        let symbol = object.add_symbol(Symbol {
            name: callee.into(),
            value: 0,
            size: 0,
            kind: SymbolKind::Unknown,
            scope: SymbolScope::Unknown,
            weak: false,
            section: SymbolSection::Undefined,
            flags: SymbolFlags::None,
        });
        object
            .add_relocation(
                section,
                Relocation {
                    offset: 1,
                    symbol,
                    addend: -4,
                    flags: object::RelocationFlags::Elf {
                        r_type: object::elf::R_X86_64_PLT32,
                    },
                },
            )
            .unwrap();
    }
    object.write().unwrap()
}

#[cfg(test)]
fn fixture() -> (tempfile::TempDir, NativeOptions, Store) {
    let dir = tempfile::tempdir().unwrap();
    let options = NativeOptions::development(
        hirsel_compiler_id::IDENTITY,
        "x86_64-unknown-linux-gnu".to_owned(),
        Default::default(),
        Link::Driver(Default::default()),
        dir.path().join("out"),
        dir.path().join("cas"),
    );
    let store = Store::cas(&options.cas).unwrap();
    (dir, options, store)
}

#[cfg(test)]
fn module(namespace: &str, exports: &[&str], lends: bool) -> StdModule {
    StdModule {
        namespace: namespace.into(),
        exports: exports.iter().map(|name| (*name).into()).collect(),
        lends,
        lent: Bare::default(),
        members: Vec::new(),
    }
}

#[cfg(test)]
fn parts(
    store: &Store,
    prebuilt: bool,
    instance: &Identity,
    (modules, shared): (Vec<StdModule>, &[&str]),
    names: &[(&str, usize)],
) -> StdParts {
    StdParts {
        prebuilt,
        packed_library: prebuilt,
        instance: Some(instance.clone()),
        store: Some(store.clone()),
        modules,
        shared: shared.iter().map(|name| (*name).into()).collect(),
        parts: (names.iter())
            .map(|&(name, module)| StdPart {
                key: ContentHash::of_parts(
                    "adjacency-part",
                    [name.as_bytes(), &[u8::from(prebuilt)]],
                ),
                def: Part {
                    name: name.into(),
                    strong: true,
                    module,
                },
                unit: None,
                edges: Vec::new(),
                object: None,
            })
            .collect(),
    }
}

#[cfg(test)]
fn open_side(key: ContentHash, root: &Identity, parts: Vec<StdParts>) -> StdSide {
    StdSide {
        key,
        roots: BTreeSet::from([root.clone()]),
        summaries: Default::default(),
        points: Default::default(),
        parts,
        lent: Vec::new(),
        blocked: BTreeMap::new(),
        lowered: 0,
    }
}

#[cfg(test)]
fn write_part(side: &mut StdSide, source: usize, i: usize, callee: Option<&str>) {
    let parts = &side.parts[source];
    let part = &parts.parts[i];
    let module = &parts.modules[part.def.module];
    let private = private_names(&parts.parts, &parts.modules, &parts.shared);
    let empty = BTreeSet::new();
    let shared: BTreeSet<&[u8]> = parts.shared.iter().map(String::as_bytes).collect();
    let module_shared = if module.lends { &empty } else { &shared };
    let (object, names) = finish(
        part.key,
        &part.def,
        &elf(&part.def.name, callee),
        module,
        &private[part.def.module],
        module_shared,
    )
    .unwrap();
    let rewritten = |name: &str| {
        let is_shared = !module.lends && module_shared.contains(name.as_bytes());
        let is_private = private[part.def.module].contains(name.as_bytes());
        let suffix = symbol_suffix(
            name.as_bytes(),
            &module.namespace,
            module.lends,
            is_shared,
            is_private,
        );
        format!("{name}{}", suffix.unwrap_or_default()).into_bytes()
    };
    assert!(names.defined.contains(&rewritten(&part.def.name)));
    assert_eq!(
        names.referenced,
        callee.into_iter().map(rewritten).collect::<Vec<_>>()
    );
    let store = parts.store.clone().unwrap();
    let key = part.key;
    if parts.prebuilt {
        let spool = crate::native::object_product::Spool::new(&store);
        let staged = stored::StagedObject::new(&spool, &object, names).unwrap();
        stored::put_objects(&store, vec![(&mut side.parts[source].parts[i], staged)]).unwrap();
    } else {
        native_object::publish_std(&store, key, &object, &names).unwrap();
    }
}

#[cfg(test)]
fn program(store: &Store, root: &Identity, calls: &[(&str, &str)]) -> Vec<ObjectProduct> {
    (calls.iter())
        .map(|(name, callee)| {
            let bytes = elf(name, Some(callee));
            let bare = Bare::of(&bytes);
            ObjectProduct::shared(
                (root.clone(), bare.address),
                store,
                (bare, bytes.into()),
                None,
                false,
            )
        })
        .collect()
}

#[cfg(test)]
#[test]
fn std_adjacency_follows_a_provider_change_in_installed_and_lowered_parts() {
    let (_dir, options, store) = fixture();
    let spool = crate::native::object_product::Spool::new(&store);
    let root = Identity::plain(DefPath::core("adjacency"));
    let program = program(&store, &root, &[("program", "entry")]);
    for prebuilt in [false, true] {
        let key = ContentHash::of_bytes(if prebuilt { b"installed" } else { b"source" });
        let names = ["leaf", "entry", "relay", "replacement"].map(|name| (name, 0));
        let module = module("$mfixture$std", &["entry"], true);
        let mut side = open_side(
            key,
            &root,
            vec![parts(
                &store.side(key),
                prebuilt,
                &root,
                (vec![module], &[]),
                &names,
            )],
        );
        for (i, reference) in [(0, None), (1, Some("relay")), (3, None)] {
            write_part(&mut side, 0, i, reference);
        }
        for (callee, expected) in [("leaf", [0, 1, 2]), ("replacement", [1, 2, 3])] {
            write_part(&mut side, 0, 2, Some(callee));
            let (taken, trace) =
                capture(|| side.objects(&program, &options, (&store, &spool)).unwrap());
            assert_eq!(
                taken.iter().map(|part| part.key).collect::<Vec<_>>(),
                expected.map(|i| side.parts[0].parts[i].key),
            );
            assert_eq!(trace.installed_reads, if prebuilt { 3 } else { 0 });
        }
        let missing: &str = &format!("missing{STD_NAMESPACE}");
        write_part(&mut side, 0, 2, Some(missing));
        let error = side
            .objects(&program, &options, (&store, &spool))
            .err()
            .unwrap();
        assert!(matches!(error, NativeStop::Emit { message, .. }
            if message == format!("no part of the release std defines {missing}")));
    }
}

#[cfg(test)]
#[test]
fn installed_parts_refuse_a_frame_of_another_length() {
    let (_dir, options, store) = fixture();
    let spool = crate::native::object_product::Spool::new(&store);
    let root = Identity::plain(DefPath::core("frame"));
    let program = program(&store, &root, &[("program", "entry")]);
    let key = ContentHash::of_bytes(b"frame");
    let module = module("$mframe$std", &["entry"], true);
    let names = [("entry", 0)];
    let mut side = open_side(
        key,
        &root,
        vec![parts(
            &store.side(key),
            true,
            &root,
            (vec![module], &[]),
            &names,
        )],
    );
    write_part(&mut side, 0, 0, None);
    side.parts[0].parts[0].object.as_mut().unwrap().length += 1;
    let error = side.objects(&program, &options, (&store, &spool)).err();
    assert!(
        matches!(error, Some(NativeStop::Input(error)) if error.kind() == io::ErrorKind::InvalidData)
    );
}

#[cfg(test)]
#[test]
fn deferred_modules_share_one_internal_helper_definition() {
    let (_dir, options, store) = fixture();
    let spool = crate::native::object_product::Spool::new(&store);
    let root = Identity::plain(DefPath::core("shared_adjacency"));
    let program = program(
        &store,
        &root,
        &[("caller_a", "entry_a"), ("caller_b", "entry_b")],
    );
    let key = ContentHash::of_bytes(b"shared-deferred-helper");
    let modules = vec![
        module("$ma$std", &["entry_a"], false),
        module("$mb$std", &["entry_b"], false),
        module("$mc$std", &[], false),
    ];
    let names = [("entry_a", 0), ("entry_b", 1), ("shared_helper", 2)];
    let mut side = open_side(
        key,
        &root,
        vec![parts(
            &store.side(key),
            true,
            &root,
            (modules, &["shared_helper"]),
            &names,
        )],
    );
    write_part(&mut side, 0, 0, Some("shared_helper"));
    write_part(&mut side, 0, 1, Some("shared_helper"));
    write_part(&mut side, 0, 2, None);

    let (taken, _) = capture(|| side.objects(&program, &options, (&store, &spool)).unwrap());
    assert_eq!(
        taken.iter().map(|part| part.key).collect::<Vec<_>>(),
        [0, 1, 2].map(|i| side.parts[0].parts[i].key),
    );
    let helper_defs: Vec<_> = taken
        .iter()
        .flat_map(|part| {
            hirsel_llvm_lazy::core::native_names(&part.read())
                .unwrap()
                .defined
        })
        .filter(|name| name.starts_with(b"shared_helper"))
        .collect();
    assert_eq!(
        helper_defs,
        vec![format!("shared_helper{SHARED_NAMESPACE}").into_bytes()]
    );
}

#[cfg(test)]
#[test]
fn two_records_defining_one_name_differently_are_refused() {
    let (_dir, options, store) = fixture();
    let spool = crate::native::object_product::Spool::new(&store);
    let root = Identity::plain(DefPath::core("records"));
    let program = program(&store, &root, &[("program", "entry")]);
    let key = ContentHash::of_bytes(b"records");
    let record = |tag: &[u8]| {
        let module = module("$mrecords$std", &["entry"], true);
        let mut parts = parts(
            &store.side(key),
            true,
            &root,
            (vec![module], &[]),
            &[("entry", 0)],
        );
        parts.parts[0].key = ContentHash::of_bytes(tag);
        parts
    };
    let mut side = open_side(key, &root, vec![record(b"one"), record(b"one")]);
    write_part(&mut side, 0, 0, None);
    write_part(&mut side, 1, 0, None);
    let (taken, _) = capture(|| side.objects(&program, &options, (&store, &spool)).unwrap());
    assert_eq!(taken.len(), 1);
    side.parts[1].parts[0].key = ContentHash::of_bytes(b"two");
    let error = side.objects(&program, &options, (&store, &spool)).err();
    assert!(matches!(error, Some(NativeStop::Emit { message, .. })
        if message == "installed std records define entry differently"));
}

#[cfg(test)]
#[test]
fn deferred_content_named_glue_and_bodies_share_namespace_while_words_stay_private() {
    let body = format!("h{}.body", "a".repeat(64));
    let words = format!("h{}.body.words", "a".repeat(64));
    let glue = "hirsel.g.555da6f817b9a5549e16cb3a1bc34618";
    let empty = BTreeSet::new();
    for (name, expected_suffix) in [
        (body.as_str(), SHARED_NAMESPACE),
        (glue, SHARED_NAMESPACE),
        (words.as_str(), "$mthree$std"),
    ] {
        let part = Part {
            name: name.into(),
            strong: true,
            module: 0,
        };
        assert_eq!(
            part_final_name(&part, &module("$mthree$std", &[], false), &empty),
            format!("{name}{expected_suffix}").into_bytes()
        );
        assert_eq!(
            part_final_name(&part, &module("$mthree$std", &[], true), &empty),
            format!("{name}$mthree$std").into_bytes()
        );
    }
}

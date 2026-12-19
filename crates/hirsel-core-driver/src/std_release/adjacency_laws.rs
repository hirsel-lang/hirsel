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

pub(super) fn blocked<'a>(rows: impl Iterator<Item = &'a (Identity, String)>) {
    TRACE.with_borrow_mut(|trace| {
        if let Some(trace) = trace {
            (trace.blocked).extend(rows.map(|(id, witness)| (id.clone(), witness.clone())));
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

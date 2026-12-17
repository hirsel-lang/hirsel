//! The units a release program lowers.
use super::*;

/// The units `roots` reach through the callees each unit declares. A callee
/// outside `units` is defined elsewhere, so the walk stops there: a std
/// side's part holds the whole closure of the member it defines, and a
/// unit only such a member calls is no unit of the program's.
pub(super) fn retain_called<'a>(
    units: &mut BTreeMap<Identity, Unit>,
    roots: impl Iterator<Item = &'a Identity>,
) {
    retain_called_with_deps(units, roots, None);
}

pub(super) fn retain_called_verified<'a>(
    units: &mut BTreeMap<Identity, Unit>,
    roots: impl Iterator<Item = &'a Identity>,
    verified_deps: &BTreeMap<Identity, Arc<[ContentHash]>>,
    revisions: &[(Identity, ContentHash)],
) {
    let addr_to_id: BTreeMap<ContentHash, Identity> = revisions
        .iter()
        .filter(|(id, _)| verified_deps.contains_key(id))
        .map(|(id, addr)| (*addr, id.clone()))
        .collect();
    retain_called_with_deps(units, roots, Some((verified_deps, &addr_to_id)));
}

fn retain_called_with_deps<'a>(
    units: &mut BTreeMap<Identity, Unit>,
    roots: impl Iterator<Item = &'a Identity>,
    verified_deps: Option<(
        &BTreeMap<Identity, Arc<[ContentHash]>>,
        &BTreeMap<ContentHash, Identity>,
    )>,
) {
    let mut called = BTreeSet::new();
    let mut work: Vec<Identity> = roots.cloned().collect();
    while let Some(identity) = work.pop() {
        let Some(unit) = units.get(&identity) else {
            continue;
        };
        if !called.insert(identity.clone()) {
            continue;
        }
        if let Some((deps, addr_to_id)) = verified_deps
            && matches!(unit.module, UnitModule::Admitted(_))
            && let Some(edges) = deps.get(&identity)
        {
            work.extend(
                edges
                    .iter()
                    .filter_map(|addr| addr_to_id.get(addr))
                    .filter(|callee| !called.contains(*callee))
                    .cloned(),
            );
            continue;
        }
        let module = unit.unbound();
        work.extend(
            (module.functions.iter())
                .filter(|function| function.body.is_none())
                .map(|function| module.identity(function.instance))
                .filter(|callee| !called.contains(callee)),
        );
    }
    let before = units.len();
    units.retain(|identity, _| called.contains(identity));
    crate::meter::trace::count(
        "release units behind library calls",
        (before - units.len()) as u64,
    );
}

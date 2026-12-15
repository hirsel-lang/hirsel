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
    let mut called = BTreeSet::new();
    let mut work: Vec<Identity> = roots.cloned().collect();
    while let Some(identity) = work.pop() {
        let Some(unit) = units.get(&identity) else {
            continue;
        };
        if !called.insert(identity) {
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

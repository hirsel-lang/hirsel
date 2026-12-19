//! A recipe's Foreign launch approvals and the FFI-8 recording refusal.
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::release_recipe::{GrantBinding, ObjectRef, Recipe};
use std::collections::BTreeSet;

/// The recipe's `Foreign` bindings that carry FFI-1's launch rules: a
/// binding whose pin is a contained module's gives no process authority, so
/// it needs no `--grant` approval and writes no `foreign:` line (FFI-14).
pub fn native_bindings(recipe: &Recipe) -> impl Iterator<Item = &GrantBinding> {
    let contained =
        |pin: ObjectRef| (recipe.foreign_modules.iter()).any(|leaf| leaf.wasm() == Some(pin));
    recipe.launch.grants.iter().filter(move |grant| {
        grant.kind == GrantKind::Foreign && !grant.archive.is_some_and(contained)
    })
}

pub fn foreign_grant_refusal(recipe: &Recipe, approved: &BTreeSet<String>) -> Option<String> {
    let interface = unapproved_foreign(recipe, approved)?;
    Some(format!(
        "the recipe grants Foreign={interface}; pass --grant Foreign={interface}"
    ))
}

/// The first Foreign interface `recipe` binds that `approved` lacks.
pub fn unapproved_foreign<'a>(recipe: &'a Recipe, approved: &BTreeSet<String>) -> Option<&'a str> {
    native_bindings(recipe)
        .filter_map(|grant| grant.values.first())
        .find(|interface| !approved.contains(*interface))
        .map(String::as_str)
}

/// FFI-8 for a recipe: refused iff its root unit reaches native foreign code.
pub fn foreign_recording_refusal(recipe: &Recipe) -> Option<String> {
    if !recipe.root_reaches_native {
        return None;
    }
    let native = recipe
        .foreign_modules
        .iter()
        .filter(|leaf| leaf.wasm().is_none());
    let functions = native.flat_map(|leaf| &leaf.functions);
    let function = functions
        .map(|f| &f.identity.definition)
        .min_by_key(|path| path.definition_identity())?;
    Some(recording_refusal(
        &recipe.serve()?.identity.definition,
        function,
    ))
}

pub fn recording_refusal(entry: &DefPath, function: impl std::fmt::Display) -> String {
    let entry = entry.to_string();
    format!("FFI-8: a recording build cannot reach foreign code: {entry} reaches {function}")
}

/// One `foreign:` line per approved native Foreign binding: its interface,
/// target, archive and the leaf that links it.
pub fn foreign_grant_lines(
    recipe: &Recipe,
    root: ContentHash,
) -> impl Iterator<Item = String> + '_ {
    native_bindings(recipe).filter_map(move |grant| {
        let interface = grant.values.first()?;
        let target = &recipe.launch.target;
        let Some(archive) = grant.archive else {
            return Some(format!(
                "foreign: {interface}: target {target}, no archive, not linked, recipe {root}"
            ));
        };
        let definition = DefPath::from_full(interface)?.definition_identity();
        let linked = recipe.foreign_modules.iter().find_map(|leaf| {
            let row = leaf
                .targets()
                .iter()
                .find(|row| row.target == *target && row.archive == archive)?;
            let abi =
                crate::foreign_header::Abi::parse(&leaf.functions.first()?.header, false, None)?;
            (abi.interface == definition).then_some((leaf.thread(), &row.system))
        });
        let linked = match linked {
            Some((thread, system)) => {
                let system = if system.is_empty() {
                    "none".into()
                } else {
                    system.join(" ")
                };
                format!("thread {}, system {system}", thread.as_str())
            }
            None => "not linked".into(),
        };
        Some(format!(
            "foreign: {interface}: target {target}, archive sha256 {}, {linked}, recipe {root}",
            archive.hash,
        ))
    })
}

use super::{Graph, declared::Exports, reached};
use hirsel_core_front::{DeclBody, Program, TyId, TyKind};
use hirsel_core_ids::authority::ReachedKinds;
pub use hirsel_core_ids::authority::{AuthorityVerdict as Verdict, names};
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_resolve::{CorpusManifest, SourceId};
use hirsel_pkg::grant::GRANT_NAMES;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Cards = BTreeMap<PackageId, Card>;

#[derive(Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub exports: BTreeMap<String, Export>,
    pub reached: Reached,
}

#[derive(Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Export {
    pub carried: Carried,
    pub reached: Reached,
    /// The invocation-allocation promise of a public callable, when there is one.
    pub noalloc: Option<bool>,
}

#[derive(Clone, Copy, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Carried {
    pub takes: u32,
    pub returns: u32,
}

const SERVING_ENTRY: u32 = hirsel_core_ir::normal::ExportDeclaration::SERVING_ENTRY;
const FUNCTION: u32 = 1 << 31;

#[derive(Clone, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reached {
    pub kinds: u32,
    pub operations: BTreeSet<String>,
    pub provided: u32,
    pub contained: BTreeSet<String>,
    pub unresolved: Option<String>,
    /// For each reached kind, by grant ordinal, the least path from a root to an operation
    /// of that kind. For a package this is the map the `authority exceeded` refusal prints.
    pub witnesses: BTreeMap<u8, String>,
}

pub fn carried_names(mask: u32) -> Vec<&'static str> {
    let mut result = names(mask);
    if mask & SERVING_ENTRY != 0 {
        result.push("ServingEntry");
    }
    if mask & FUNCTION != 0 {
        result.push("function");
    }
    result
}

fn export_name(path: &DefPath) -> String {
    let path = &path.0;
    path.modules
        .iter()
        .map(String::as_str)
        .chain([path.name.as_str()])
        .collect::<Vec<_>>()
        .join("/")
}

impl Card {
    pub(super) fn set_reach(
        &mut self,
        graph: &Graph,
        exports: &Exports,
        facts: &Result<BTreeMap<u8, String>, String>,
    ) {
        for (path, roots) in exports {
            let mut detail = Reached::default();
            match reached(graph, roots, Some(&mut detail)) {
                Ok(witnesses) => detail.witnesses = witnesses,
                Err(cause) => detail.unresolved = Some(cause),
            }
            self.reached.merge(&detail);
            self.exports.entry(export_name(path)).or_default().reached = detail;
        }
        match facts {
            Ok(witnesses) => {
                self.reached.unresolved = None;
                self.reached.witnesses.clone_from(witnesses);
            }
            Err(cause) => self.reached.unresolved = Some(cause.clone()),
        }
    }

    pub fn verdict(&self) -> Verdict {
        if self.reached.unresolved.is_some() {
            Verdict::Unknown
        } else if self.reached.kinds != 0 {
            ReachedKinds::from_mask(self.reached.kinds).map_or(Verdict::Unknown, Verdict::Kinds)
        } else if self
            .exports
            .values()
            .any(|e| e.carried.takes | e.carried.returns != 0)
        {
            Verdict::Conditional
        } else {
            Verdict::Pure
        }
    }

    pub fn merge(&mut self, other: &Self) {
        self.reached.merge(&other.reached);
        for (name, export) in &other.exports {
            let here = self.exports.entry(name.clone()).or_default();
            here.carried.takes |= export.carried.takes;
            here.carried.returns |= export.carried.returns;
            here.reached.merge(&export.reached);
            if let Some(noalloc) = export.noalloc {
                here.noalloc = Some(noalloc);
            }
        }
    }
}

impl Reached {
    /// Each reached kind's name with its witness path, in grant order.
    pub fn witnesses(&self) -> impl Iterator<Item = (&'static str, &str)> {
        self.witnesses
            .iter()
            .map(|(kind, path)| (GRANT_NAMES[usize::from(*kind)], path.as_str()))
    }

    /// Whether two reaches state the same authority, whatever paths witness it.
    pub fn same_authority(&self, other: &Self) -> bool {
        self.kinds == other.kinds
            && self.operations == other.operations
            && self.provided == other.provided
            && self.contained == other.contained
            && self.unresolved == other.unresolved
    }

    fn merge(&mut self, other: &Self) {
        for (kind, path) in &other.witnesses {
            self.witnesses.entry(*kind).or_insert_with(|| path.clone());
        }
        self.operations.extend(other.operations.iter().cloned());
        self.kinds |= other.kinds;
        self.provided |= other.provided;
        self.contained.extend(other.contained.iter().cloned());
        if self.unresolved.is_none() {
            self.unresolved.clone_from(&other.unresolved);
        }
    }
}

pub fn carried(
    program: &Program<'_>,
    inputs: &CorpusManifest,
    test_sources: &BTreeSet<SourceId>,
    report: crate::checked::AuthorityReport,
) -> Cards {
    use crate::checked::AuthorityReport;
    let mut cards: Cards = inputs
        .packages
        .iter()
        .filter(|p| {
            report == AuthorityReport::LibraryDocs
                || (p.namespace.is_some()
                    && !p.toolchain
                    && (report != AuthorityReport::Workspace || !p.sources.is_empty()))
        })
        .map(|p| (p.package.clone(), Card::default()))
        .collect();
    let selected = crate::analysis::in_packages(program.index, cards.keys());
    let public: BTreeSet<_> = program
        .index
        .definitions()
        .filter(move |(_, def)| {
            def.visibility.is_public()
                && selected(def.site.module)
                && !def.site.source.is_some_and(|s| test_sources.contains(&s))
        })
        .map(|(key, _)| program.index.definition_path(key))
        .collect();
    for fun in program.fns.iter() {
        let Some(card) = cards.get_mut(&fun.path.0.package) else {
            continue;
        };
        if !public.contains(&fun.path) || fun.is_test || fun.drop_of.is_some() {
            continue;
        }
        let export = card.exports.entry(export_name(&fun.path)).or_default();
        export.noalloc = Some(fun.noalloc);
        export.carried = Carried {
            takes: fun.params.iter().fold(0, |kinds, p| {
                kinds | held(program, p.ty, &mut BTreeSet::new())
            }),
            returns: held(program, fun.result, &mut BTreeSet::new()),
        };
    }
    cards
}

fn core_kind(path: &DefPath) -> u32 {
    if !path.package_is("core", "1") {
        return 0;
    }
    let name = match path.0.name.as_str() {
        "HostFile" | "HostEntries" => "Dir",
        "Socket" | "ReadHalf" | "WriteHalf" | "Listener" | "UnixListener" | "UnixDatagram"
        | "UdpSocket" | "SharedReceive" => "Net",
        "ClockHand" => "Clock",
        "StopTrigger" => "Process",
        "Task" => "Tasks",
        "Proc" => "Exec",
        "StaticFn" => return FUNCTION,
        "ServingEntry" if path.is_core("places.ServingEntry") => return SERVING_ENTRY,
        name => name,
    };
    GRANT_NAMES
        .iter()
        .position(|kind| *kind == name)
        .map_or(0, |ordinal| 1 << ordinal)
}

// Each root unions the masks of all reachable types. A shared subtree
// contributes its bits once even when many fields reach it.
fn held(program: &Program<'_>, ty: TyId, seen: &mut BTreeSet<TyId>) -> u32 {
    if !seen.insert(ty) {
        return 0;
    }
    match program.types.kind(ty) {
        TyKind::Fn(..) => FUNCTION,
        TyKind::Tuple(items) => items
            .iter()
            .fold(0, |mask, t| mask | held(program, *t, seen)),
        TyKind::Array(t, _) | TyKind::View(t) | TyKind::Anchored(t, _) => held(program, *t, seen),
        TyKind::Adt(id, args) => {
            let decl = &program.decls[id.0 as usize];
            let arguments = args
                .iter()
                .enumerate()
                .filter(|(i, _)| decl.opaque || decl.summary.holds_params.contains(*i))
                .fold(0, |mask, (_, t)| mask | held(program, *t, seen));
            core_kind(&decl.path)
                | arguments
                | match decl.body {
                    DeclBody::Alias(t) => held(program, t, seen),
                    _ => decl
                        .all_fields()
                        .fold(0, |mask, field| mask | held(program, field.ty, seen)),
                }
        }
        _ => 0,
    }
}

pub fn holds_function(program: &Program<'_>, ty: TyId) -> bool {
    held(program, ty, &mut BTreeSet::new()) & FUNCTION != 0
}

pub fn held_capabilities(program: &Program<'_>, ty: TyId) -> u32 {
    held(program, ty, &mut BTreeSet::new()) & !FUNCTION
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CarriedProjection {
    pub takes: Vec<&'static str>,
    pub returns: Vec<&'static str>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ReachedProjection<'a> {
    pub operations: &'a BTreeSet<String>,
    pub kinds: Vec<&'static str>,
    pub provided: Vec<&'static str>,
    pub contained: &'a BTreeSet<String>,
    pub unresolved: Option<&'a str>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CardProjection<'a> {
    pub carried: BTreeMap<&'a str, CarriedProjection>,
    pub reached: BTreeMap<&'a str, ReachedProjection<'a>>,
    pub verdict: Verdict,
}

pub fn project_card(card: &Card) -> CardProjection<'_> {
    let carried = card
        .exports
        .iter()
        .filter_map(|(export, info)| {
            let carried = info.carried;
            (carried.takes | carried.returns != 0).then(|| {
                (
                    export.as_str(),
                    CarriedProjection {
                        takes: carried_names(carried.takes),
                        returns: carried_names(carried.returns),
                    },
                )
            })
        })
        .collect::<BTreeMap<_, _>>();
    let reached = card
        .exports
        .iter()
        .map(|(export, info)| {
            (
                export.as_str(),
                ReachedProjection {
                    kinds: names(info.reached.kinds),
                    operations: &info.reached.operations,
                    provided: names(info.reached.provided),
                    contained: &info.reached.contained,
                    unresolved: info.reached.unresolved.as_deref(),
                },
            )
        })
        .collect::<BTreeMap<_, _>>();
    CardProjection {
        carried,
        reached,
        verdict: card.verdict(),
    }
}

#[cfg(test)]
#[path = "card_tests.rs"]
mod tests;

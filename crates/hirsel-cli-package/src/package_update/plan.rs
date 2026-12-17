use hirsel_core_driver::reachability::authority::card::{
    Card, Cards, Verdict, carried_names, names,
};
use hirsel_core_resolve::DefinitionKind;
use hirsel_core_syntax::{NodeKind, ParseMode, Symbols, parse_bytes};
use hirsel_pkg::package_content::{
    Content, Id, Root, archive_digest, check_identity, toolchain_bindings,
};
use hirsel_pkg::package_files::Captured;
use hirsel_pkg::package_lock::{Row, RowKind, Rows};
use hirsel_pkg::package_manifest::{Dependency, Manifest, Selections};
use hirsel_pkg::package_store::Entry as StoreEntry;
use hirsel_pkg::package_workspace::{Edge, Workspace};
use hirsel_pkg_registry::package_lock::{Lock, make_rows};
use hirsel_pkg_registry::package_resolve::Resolution;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use super::Rebound;

#[derive(Serialize)]
pub(crate) struct Plan {
    workspace: PathBuf,
    workspace_identity: (String, String),
    member: Option<String>,
    pub(crate) files: Vec<FileChange>,
    bindings: Vec<BindingChange>,
    selections: Vec<Change<Selection>>,
    locks: Vec<Change<LockRow>>,
    graph_delta: Option<GraphDelta>,
    exports: BTreeMap<String, BTreeMap<String, ExportChange>>,
    authority: BTreeMap<String, Diff>,
    pub(crate) registry: Vec<serde_json::Value>,
    pub(crate) held: Vec<hirsel_pkg_registry::registry_select::HeldRelease>,
    #[serde(skip)]
    pub(crate) checks_authority: bool,
}

#[derive(Serialize)]
pub(crate) struct FileChange {
    pub(crate) path: PathBuf,
    pub(crate) before: Option<String>,
    pub(crate) after: String,
}

#[derive(Serialize)]
struct BindingChange {
    manifest: PathBuf,
    table: &'static str,
    alias: String,
    before: Option<Binding>,
    after: Option<Binding>,
}

#[derive(Eq, PartialEq, Serialize)]
struct Binding {
    kind: &'static str,
    id: Option<String>,
    root: Option<String>,
    source: Option<String>,
    authority: Option<Vec<&'static str>>,
}

impl From<&Dependency> for Binding {
    fn from(dependency: &Dependency) -> Self {
        let (kind, id, root, source, authority) = match dependency {
            Dependency::Published(id, root, source, ceiling) => (
                "published",
                Some(id),
                Some(root.to_string()),
                source.as_ref().map(ToString::to_string),
                Some(*ceiling),
            ),
            Dependency::Member(id, path, ceiling) => {
                ("path", Some(id), None, Some(path.clone()), Some(*ceiling))
            }
            Dependency::Toolchain(id) => ("toolchain", Some(id), None, None, Some(0)),
            Dependency::Inherited => ("inherit", None, None, None, None),
        };
        Self {
            kind,
            id: id.map(ToString::to_string),
            root,
            source,
            authority: authority.map(|mask| names(mask)),
        }
    }
}

#[derive(Serialize)]
struct Change<T> {
    id: String,
    before: Option<T>,
    after: Option<T>,
}

#[derive(Serialize)]
struct Selection {
    root: Option<String>,
    version: Option<String>,
    source: Option<String>,
}

#[derive(Serialize)]
struct LockRow {
    #[serde(flatten)]
    selection: Selection,
    edges: Vec<String>,
    tested: Vec<String>,
}

impl From<&Row> for LockRow {
    fn from(row: &Row) -> Self {
        Self {
            selection: Selection {
                root: row.root().map(|root| root.to_string()),
                version: row.version().map(ToString::to_string),
                source: Some(row.source_display()),
            },
            edges: row.edges.iter().map(ToString::to_string).collect(),
            tested: row.tested().iter().map(ToString::to_string).collect(),
        }
    }
}

#[derive(Serialize)]
struct ExportChange {
    change: &'static str,
    before: Option<String>,
    after: Option<String>,
}

pub(crate) fn digest(bytes: &[u8]) -> String {
    Root(archive_digest(bytes)).to_string()
}

fn file(path: PathBuf, before: Option<&[u8]>, after: &[u8]) -> FileChange {
    FileChange {
        path,
        before: before.map(digest),
        after: digest(after),
    }
}

impl Plan {
    pub(crate) fn new<'a>(
        before: &Workspace,
        trial: &Resolution,
        edits: impl IntoIterator<Item = (PathBuf, &'a Captured, &'a Captured)>,
        prior_lock: Option<(&Captured, &Rows)>,
        lock: &Lock,
        baseline: Option<&Resolution>,
    ) -> Result<Self, String> {
        let mut files = Vec::new();
        let mut bindings = Vec::new();
        for (path, old, new) in edits {
            if old.bytes == new.bytes {
                continue;
            }
            let at = before.directory.join(&path);
            let old_config = if before.incomplete {
                Manifest::parse_tolerant(&old.bytes, &at)?
            } else {
                Manifest::parse(&old.bytes, &at)?
            };
            let new_config = if trial.workspace.incomplete {
                Manifest::parse_tolerant(&new.bytes, &at)?
            } else {
                Manifest::parse(&new.bytes, &at)?
            };
            let empty = BTreeMap::new();
            for (table, old, new) in [
                (
                    "tests.dependencies",
                    old_config.package.as_ref().map(|p| &p.test_dependencies),
                    new_config.package.as_ref().map(|p| &p.test_dependencies),
                ),
                (
                    "dependencies",
                    old_config.package.as_ref().map(|p| &p.dependencies),
                    new_config.package.as_ref().map(|p| &p.dependencies),
                ),
                (
                    "workspace.dependencies",
                    old_config.workspace.as_ref().map(|w| &w.dependencies),
                    new_config.workspace.as_ref().map(|w| &w.dependencies),
                ),
            ] {
                let old = old.unwrap_or(&empty);
                let new = new.unwrap_or(&empty);
                for alias in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
                    let left = old.get(alias).map(Binding::from);
                    let right = new.get(alias).map(Binding::from);
                    if left != right {
                        bindings.push(BindingChange {
                            manifest: path.clone(),
                            table,
                            alias: alias.clone(),
                            before: left,
                            after: right,
                        });
                    }
                }
            }
            files.push(file(path, Some(&old.bytes), &new.bytes));
        }
        let empty = Rows::new();
        let old_rows = prior_lock.map_or(&empty, |(_, rows)| rows);
        let new_rows = make_rows(trial);
        let graph_delta = before
            .member
            .as_ref()
            .map(|member| GraphDelta::new(member, before, baseline, trial, old_rows, &new_rows))
            .transpose()?;
        let locks = old_rows
            .keys()
            .chain(new_rows.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let old = old_rows.get(id);
                let new = new_rows.get(id);
                (old != new).then(|| Change {
                    id: id.to_string(),
                    before: old.map(LockRow::from),
                    after: new.map(LockRow::from),
                })
            })
            .collect();
        if let Some((bytes, _)) = lock.pending() {
            files.push(file(
                lock.name().into(),
                prior_lock.map(|(lock, _)| lock.bytes.as_ref()),
                bytes.as_bytes(),
            ));
        }

        let proposed = &trial.workspace.selections;
        let selections = before
            .selections
            .keys()
            .chain(proposed.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let old = before.selections.get(id);
                let new = proposed.get(id);
                let selected =
                    |(root, source): &(
                        Root,
                        Option<hirsel_pkg::package_manifest::SourceLocation>,
                    ),
                     resolution: Option<&Resolution>| Selection {
                        root: Some(root.to_string()),
                        version: resolution
                            .and_then(|res| res.libraries.get(root))
                            .map(|lib| lib.content.version.to_string()),
                        source: source.as_ref().map(ToString::to_string),
                    };
                (old != new).then(|| Change {
                    id: id.to_string(),
                    before: old.map(|row| selected(row, baseline)),
                    after: new.map(|row| selected(row, Some(trial))),
                })
            })
            .collect();

        let previous = |id: &Id| {
            old_rows
                .get(id)
                .and_then(Row::root)
                .or_else(|| baseline.and_then(|res| res.published.get(id).copied()))
        };
        let mut checks_authority = false;
        let exports = old_rows
            .keys()
            .chain(trial.published.keys())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                let old = previous(id);
                let new = trial.published.get(id).copied();
                if old == new {
                    return None;
                }
                let old_interface = old.and_then(|root| {
                    baseline
                        .and_then(|res| res.libraries.get(&root))
                        .or_else(|| trial.libraries.get(&root))
                        .map(|library| interface(&library.content))
                        .or_else(|| match trial.store.cache.read(root).ok()? {
                            hirsel_pkg::package_store::Entry::Present(library)
                                if library.content.id == *id =>
                            {
                                Some(interface(&library.content))
                            }
                            _ => None,
                        })
                });
                let new_interface =
                    new.and_then(|root| trial.libraries.get(&root))
                        .map(|library| {
                            checks_authority |= library
                                .content
                                .files
                                .values()
                                .any(|file| !file.bytes.iter().all(u8::is_ascii_whitespace));
                            interface(&library.content)
                        });
                let unavailable = old.is_some() && old_interface.is_none();
                let delta = export_changes(
                    old_interface.unwrap_or_default(),
                    new_interface.unwrap_or_default(),
                    unavailable,
                );
                Some((id.to_string(), delta))
            })
            .collect();

        use std::os::unix::fs::MetadataExt;
        let meta = before.root.metadata().map_err(|error| error.to_string())?;
        Ok(Self {
            workspace: before.directory.clone(),
            workspace_identity: (meta.dev().to_string(), meta.ino().to_string()),
            member: before.member.as_ref().map(ToString::to_string),
            files,
            bindings,
            selections,
            locks,
            graph_delta,
            exports,
            authority: BTreeMap::new(),
            registry: Vec::new(),
            held: Vec::new(),
            checks_authority,
        })
    }

    pub(crate) fn authority(&mut self, prior: Option<&Cards>, checked: &Cards) -> bool {
        let mut expanded = false;
        for (id, after) in checked {
            let name = format!("{}@{}", id.name, id.version);
            if !self.exports.contains_key(&name) {
                continue;
            }
            let before = prior.and_then(|cards| cards.get(id));
            let diff = Diff::between(before, after);
            expanded |= after.reached.kinds & !before.map_or(0, |card| card.reached.kinds) != 0;
            self.authority.insert(name, diff);
        }
        expanded
    }

    pub(crate) fn terminal(&self) -> Result<String, String> {
        let graph = self
            .member
            .as_ref()
            .zip(self.graph_delta.as_ref())
            .map(|(member, delta)| (member, delta.report_fields()));
        let held = self
            .held
            .iter()
            .map(|h| h.report_fields())
            .collect::<Vec<_>>();
        crate::receipt::render("plan", (graph, held))
    }
}

fn interface(content: &Content) -> BTreeMap<String, String> {
    let mut exports = BTreeMap::new();
    let mut symbols = Symbols::default();
    for source in content.files.values() {
        if source.bytes.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let parsed = parse_bytes(&source.bytes, ParseMode::Signatures, &mut symbols);
        for item in parsed.syntax.items().filter(|item| !item.range.has_errors) {
            let root = item.tree.node(item.root);
            let kind = match root.kind {
                NodeKind::Function => DefinitionKind::Function,
                NodeKind::Constant => DefinitionKind::Constant,
                NodeKind::TypeDecl | NodeKind::ResourceType | NodeKind::ScopedType => {
                    DefinitionKind::Type
                }
                _ => continue,
            };
            let mut modifiers = item
                .tree
                .children(item.root)
                .iter()
                .map(|&id| item.tree.node(id).kind);
            if !modifiers.clone().any(|kind| kind == NodeKind::Public) {
                continue;
            }
            if let Some(token) = root.token {
                let name = symbols.text(item.symbol(token));
                let path = source
                    .module
                    .iter()
                    .map(String::as_str)
                    .chain([name])
                    .collect::<Vec<_>>()
                    .join("/");
                let opaque = modifiers.any(|kind| kind == NodeKind::Opaque);
                exports.insert(
                    path,
                    hirsel_core_driver::diagnostics::interface::signature(item, kind, opaque)
                        .to_owned(),
                );
            }
        }
    }
    exports
}

fn export_changes(
    old: BTreeMap<String, String>,
    new: BTreeMap<String, String>,
    unavailable: bool,
) -> BTreeMap<String, ExportChange> {
    old.keys()
        .chain(new.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|name| {
            let before = old.get(name);
            let after = new.get(name);
            let change = match (before, after) {
                _ if unavailable => "previous_unavailable",
                (None, Some(_)) => "added",
                (Some(_), None) => "removed",
                _ if before != after => "changed",
                _ => return None,
            };
            Some((
                name.clone(),
                ExportChange {
                    change,
                    before: before.cloned(),
                    after: after.cloned(),
                },
            ))
        })
        .collect()
}

pub(crate) fn registry_heads(
    registry: &hirsel_pkg_registry::registry_select::Registry,
) -> Vec<serde_json::Value> {
    let head = |head: &hirsel_pkg_registry::registry_verify::notes::Checkpoint| {
        serde_json::json!({
            "root": hirsel_core_ids::hex::encode(&head.root()), "size": head.size().to_string(),
            "evidence": Root(head.evidence_digest()).to_string(),
            "policy": if head.is_preview() {"preview"} else {"witnessed"},
        })
    };
    registry
        .heads()
        .map(|(origin, release, status)| {
            serde_json::json!({
                "origin": origin.to_string(), "release": head(release),
                "status": status.map(head),
            })
        })
        .collect()
}

#[derive(Serialize)]
struct RootVersion {
    version: String,
    root: String,
}

#[derive(Serialize)]
struct PackageChange {
    id: String,
    before: Option<RootVersion>,
    after: RootVersion,
    #[serde(skip_serializing_if = "Option::is_none")]
    assets: Option<String>,
    diff: Diff,
}

#[derive(Default, Serialize)]
pub(crate) struct Diff {
    before: Option<Verdict>,
    after: Option<Verdict>,
    exports: BTreeMap<String, ExportDiff>,
}

#[derive(Default, Serialize)]
struct ExportDiff {
    change: Option<&'static str>,
    reached: Delta,
    witness: BTreeMap<&'static str, String>,
    takes: Delta,
    returns: Delta,
    provided: Delta,
    contained: Delta<String>,
    unresolved: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    noalloc: Option<NoallocChange>,
}

#[derive(Serialize)]
struct NoallocChange {
    before: bool,
    after: bool,
    breaking: bool,
}

#[derive(Default, Serialize)]
struct Delta<T = &'static str> {
    added: Vec<T>,
    removed: Vec<T>,
}

impl Delta {
    fn carried(before: u32, after: u32) -> Self {
        Self {
            added: carried_names(after & !before),
            removed: carried_names(before & !after),
        }
    }

    fn of(before: u32, after: u32) -> Self {
        Self {
            added: names(after & !before),
            removed: names(before & !after),
        }
    }
}

impl Diff {
    pub(crate) fn between(before: Option<&Card>, after: &Card) -> Self {
        let mut diff = Self {
            before: before.map(Card::verdict),
            after: Some(after.verdict()),
            exports: BTreeMap::new(),
        };
        let empty = Card::default();
        let old = &before.unwrap_or(&empty).exports;
        let new = &after.exports;
        for name in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
            let left = old.get(name);
            let right = new.get(name);
            if let (Some(left), Some(right)) = (left, right)
                && left.carried == right.carried
                && left.reached.same_authority(&right.reached)
                && left.noalloc == right.noalloc
            {
                continue;
            }
            let change = match (left, right) {
                (None, Some(_)) => Some("added"),
                (Some(_), None) => Some("removed"),
                _ => None,
            };
            let empty = Default::default();
            let left = left.unwrap_or(&empty);
            let right = right.unwrap_or(&empty);
            let noalloc = left.noalloc.zip(right.noalloc).and_then(|(before, after)| {
                (before != after).then_some(NoallocChange {
                    before,
                    after,
                    breaking: before,
                })
            });
            let reached = Delta::of(left.reached.kinds, right.reached.kinds);
            let witness = right
                .reached
                .witnesses()
                .filter(|(kind, _)| reached.added.contains(kind))
                .map(|(kind, path)| (kind, path.to_owned()))
                .collect();
            diff.exports.insert(
                name.to_owned(),
                ExportDiff {
                    change,
                    reached,
                    witness,
                    takes: Delta::carried(left.carried.takes, right.carried.takes),
                    returns: Delta::carried(left.carried.returns, right.carried.returns),
                    provided: Delta::of(left.reached.provided, right.reached.provided),
                    contained: Delta {
                        added: right
                            .reached
                            .contained
                            .difference(&left.reached.contained)
                            .cloned()
                            .collect(),
                        removed: left
                            .reached
                            .contained
                            .difference(&right.reached.contained)
                            .cloned()
                            .collect(),
                    },
                    unresolved: right.reached.unresolved.clone(),
                    noalloc,
                },
            );
        }
        diff
    }

    pub(crate) fn widens(&self) -> bool {
        self.exports
            .values()
            .any(|delta| !delta.reached.added.is_empty())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.exports.is_empty() && self.before == self.after
    }

    pub(crate) fn removes_noalloc(&self) -> bool {
        self.exports
            .values()
            .any(|delta| delta.noalloc.as_ref().is_some_and(|change| change.breaking))
    }

    pub(crate) fn fields(&self) -> impl Serialize + '_ {
        let verdict = (self.before != self.after).then(|| {
            (
                self.before.as_ref().unwrap_or(&Verdict::Unknown).label(),
                self.after.as_ref().unwrap_or(&Verdict::Unknown).label(),
            )
        });
        let exports = self
            .exports
            .iter()
            .map(|(name, d)| {
                (
                    name,
                    d.change,
                    d.noalloc.as_ref().map(|n| n.breaking),
                    &d.reached,
                    &d.takes,
                    &d.returns,
                    &d.provided,
                    &d.contained,
                    &d.unresolved,
                    &d.witness,
                )
            })
            .collect::<Vec<_>>();
        (exports, verdict)
    }
}

pub(super) struct UpdateEvidence {
    pub(super) registry: BTreeMap<String, hirsel_pkg_registry::registry_select::Finding>,
    pub(super) blocked: Vec<String>,
    changes: BTreeMap<Id, PackageChange>,
    written: BTreeMap<String, String>,
    removed: Vec<String>,
    rebound: Vec<Rebound>,
    tested: Vec<String>,
    fetched: BTreeSet<String>,
}

impl UpdateEvidence {
    pub(super) fn new(
        trial: &Resolution,
        before: &Selections,
        before_rows: Option<&Rows>,
        baseline: Option<&Resolution>,
        rebound: Vec<Rebound>,
        fetched: BTreeSet<String>,
    ) -> Self {
        let old = before_rows.map_or_else(
            || Cow::Owned(baseline.map(make_rows).unwrap_or_default()),
            Cow::Borrowed,
        );
        let next = make_rows(trial);
        let changes = trial
            .published
            .keys()
            .filter_map(|id| {
                let new = &next[id];
                let root = new.root()?;
                let prior = old.get(id);
                if prior.is_some_and(|row| row.root() == Some(root)) {
                    return None;
                }
                Some((
                    id.clone(),
                    PackageChange {
                        id: id.to_string(),
                        before: prior.and_then(|row| {
                            Some(RootVersion {
                                version: row.version()?.to_string(),
                                root: row.root()?.to_string(),
                            })
                        }),
                        after: RootVersion {
                            version: new.version()?.to_string(),
                            root: root.to_string(),
                        },
                        assets: crate::assets::note(trial, id),
                        diff: Diff::default(),
                    },
                ))
            })
            .collect();
        let after = &trial.workspace.selections;
        let written = after
            .iter()
            .filter(|(id, value)| before.get(*id) != Some(*value))
            .map(|(id, (root, _))| (id.to_string(), root.to_string()))
            .collect();
        let removed = before
            .keys()
            .filter(|id| !after.contains_key(*id))
            .map(ToString::to_string)
            .collect();
        let mut tested = Vec::new();
        for (id, root) in &trial.published {
            let Some(library) = trial.libraries.get(root) else {
                continue;
            };
            for (child, edge) in library.content.bindings.values() {
                let Some(recorded) = edge.root() else {
                    continue;
                };
                if trial.published.get(child) == Some(&recorded) {
                    continue;
                }
                let version = match edge {
                    hirsel_pkg::package_content::Binding::Floor { minor, patch, .. } => {
                        Some(format!("{}.{minor}.{patch}", child.major))
                    }
                    _ => trial
                        .libraries
                        .get(&recorded)
                        .map(|lib| lib.content.version.to_string()),
                };
                let before = version.unwrap_or_else(|| recorded.to_string());
                let after = next
                    .get(child)
                    .and_then(|row| row.version().map(ToString::to_string))
                    .unwrap_or_else(|| "unknown".into());
                tested.push(format!(
                    "{id}: published against {child} {before}, built with {after}"
                ));
            }
        }
        tested.sort();
        tested.dedup();
        Self {
            registry: Default::default(),
            blocked: Vec::new(),
            changes,
            written,
            removed,
            rebound,
            tested,
            fetched,
        }
    }

    pub(super) fn matches_previous(&self, resolved: &Resolution) -> bool {
        self.changes.iter().all(|(id, change)| {
            change.before.as_ref().is_none_or(|before| {
                resolved
                    .published
                    .get(id)
                    .is_some_and(|root| root.to_string() == before.root)
            })
        })
    }

    pub(super) fn set_diffs(&mut self, before: &Cards, after: &Cards) {
        for (id, change) in &mut self.changes {
            let key = id.compiler_id();
            if let Some(card) = after.get(&key) {
                change.diff = Diff::between(before.get(&key), card);
            }
        }
    }

    pub(super) fn evidence(&self) -> serde_json::Value {
        serde_json::json!({
            "rebound": self.rebound,
            "selections": {"written": self.written, "removed": self.removed},
            "registry": self.registry,
            "changed": self.changes.values().collect::<Vec<_>>(),
            "tested": self.tested, "fetched": self.fetched,
            "blocked": self.blocked,
        })
    }

    pub(super) fn terminal(&self, result: &str) -> Result<String, String> {
        let findings = self
            .registry
            .iter()
            .map(|(id, f)| (id, crate::package_audit::registry::fields(f)))
            .collect::<Vec<_>>();
        let changes = self
            .changes
            .values()
            .map(|c| (&c.id, &c.before, &c.after, &c.assets, c.diff.fields()))
            .collect::<Vec<_>>();
        crate::receipt::render(
            "update",
            (
                &self.blocked,
                findings,
                changes,
                &self.written,
                &self.removed,
                &self.rebound,
                &self.tested,
                &self.fetched,
                result,
            ),
        )
    }
}

#[derive(Serialize, Deserialize)]
struct GraphDelta {
    added: ByDistance<Addition>,
    removed: ByDistance<String>,
    outside: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ByDistance<T> {
    direct: Vec<T>,
    transitive: Vec<T>,
}

#[derive(Serialize, Deserialize)]
struct Addition {
    id: String,
    path: Vec<String>,
    introduced_by: Vec<String>,
}

fn prior_dependencies(
    member: &Id,
    before: &Workspace,
    baseline: Option<&Resolution>,
    trial: &Resolution,
    locked: &Rows,
) -> Result<BTreeSet<Id>, String> {
    let mut pending = vec![(member.clone(), None)];
    let mut visited = BTreeSet::new();
    while let Some((id, recorded)) = pending.pop() {
        let local = before.members.get(&id);
        let root = recorded
            .filter(|_| local.is_none())
            .map(|r| before.selections.get(&id).map_or(r, |(s, _)| *s));
        if !visited.insert((id.clone(), root)) {
            continue;
        }
        if let Some(local) = local {
            pending.extend(local.edges.iter().map(|(c, e)| {
                let r = match e {
                    Edge::Published(r, _) => Some(*r),
                    Edge::Toolchain | Edge::Member => None,
                };
                (c.clone(), r)
            }));
        } else if let Some(root) = root {
            let cached = baseline
                .and_then(|o| o.libraries.get(&root))
                .or_else(|| trial.libraries.get(&root));
            let stored = cached.is_none().then(|| trial.store.cache.read(root));
            let owned;
            let found = if let Some(lib) = cached {
                Some(lib)
            } else if let Some(Ok(StoreEntry::Present(lib))) = &stored {
                Some(lib)
            } else if let Some(lib) = hirsel_pkg::package_content::vendored(root) {
                owned = lib?;
                Some(&owned)
            } else {
                None
            };
            if let Some(lib) = found {
                check_identity(&id, root, &lib.content.id)?;
                pending.extend(lib.content.edges());
            } else if let Some(row) = locked.get(&id)
                && let RowKind::Published {
                    root: p, tested, ..
                } = &row.kind
                && *p == root
                && let Some(edges) = row
                    .edges
                    .iter()
                    .map(|c| {
                        let eff = locked.get(c)?.root();
                        let rec = tested
                            .iter()
                            .find(|e| e.edge == *c)
                            .map_or(eff, |e| Some(e.root));
                        Some((c.clone(), rec))
                    })
                    .collect::<Option<Vec<_>>>()
            {
                pending.extend(edges);
            } else if let Some(Err(error)) = stored {
                return Err(format!("{id} {root}: {error}"));
            } else {
                return Err(format!(
                    "cannot determine the prior dependency graph: {id} {root} is unavailable"
                ));
            }
        } else {
            pending.extend(
                toolchain_bindings(&id).ok_or_else(|| format!("unknown toolchain package {id}"))?,
            );
        }
    }
    Ok(visited.into_iter().map(|(id, _)| id).collect())
}

impl GraphDelta {
    fn new(
        member: &Id,
        before: &Workspace,
        baseline: Option<&Resolution>,
        trial: &Resolution,
        locked: &Rows,
        rows: &BTreeMap<Id, Row>,
    ) -> Result<Self, String> {
        fn id_pair(id: &Id) -> (&str, u32) {
            (id.name.as_str(), id.major)
        }
        let old = prior_dependencies(member, before, baseline, trial, locked)?;
        let entries: Vec<_> = rows
            .iter()
            .map(|(k, r)| {
                (
                    id_pair(k),
                    trial.workspace.members.contains_key(k),
                    r.is_toolchain(),
                    r.edges.iter().map(id_pair).collect::<Vec<_>>(),
                )
            })
            .collect();
        let input = hirsel_core_ids::encoding::encode_fixed(&(
            id_pair(member),
            old.iter().map(id_pair).collect::<Vec<_>>(),
            before.members[member]
                .edges
                .keys()
                .map(id_pair)
                .collect::<Vec<_>>(),
            entries,
        ))
        .map_err(|e| e.to_string())?;
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.graph-delta.v1",
            include_bytes!(concat!("../../graph-delta.", "ir")),
            include_bytes!(concat!("../../graph-delta.", "digest")),
            input,
        )?;
        match bytes.split_first() {
            Some((0, payload)) => {
                hirsel_core_ids::encoding::read_fixed(payload).map_err(|e| e.to_string())
            }
            Some((1, msg)) => Err(String::from_utf8_lossy(msg).into_owned()),
            _ => Err("invalid graph delta result".into()),
        }
    }

    fn report_fields(&self) -> impl Serialize + '_ {
        fn paths(rows: &[Addition]) -> Vec<&[String]> {
            rows.iter().map(|r| r.path.as_slice()).collect()
        }
        (
            self.outside.len(),
            paths(&self.added.direct),
            &self.removed.direct,
            paths(&self.added.transitive),
            &self.removed.transitive,
            &self.outside,
        )
    }
}

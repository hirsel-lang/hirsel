use crate::package_add::{consent, edit};
use crate::package_audit::{self, PackageCheckError};
use crate::package_update::plan::{Plan, registry_heads};
use hirsel_compiler::{Limit, Refusal, grant::Reply};
use hirsel_core_ids::CompilerIdentity;
use hirsel_pkg::package_content::Root;
use hirsel_pkg::package_dir::MANIFEST;
use hirsel_pkg::package_lock::{NAME, TEST_NAME, encode_named, parse_rows};
use hirsel_pkg::package_manifest::{Dependency, SourceLocation, name};
use hirsel_pkg::package_workspace::Workspace;
use hirsel_pkg_registry::package_lock::{Lock, make_rows};
use hirsel_pkg_registry::package_resolve::{Resolution, select};
use hirsel_pkg_registry::package_sources::PackageSources;
use hirsel_pkg_registry::registry_select::{Registry, require_active};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

mod input;

type Files = BTreeMap<PathBuf, Arc<[u8]>>;
type Failure = Box<dyn std::error::Error>;

struct Edit {
    alias: String,
    root: Root,
    binding: Option<(Option<SourceLocation>, u32)>,
    tests: bool,
}

struct Request {
    member: PathBuf,
    files: Files,
    registry: Registry,
    edits: Vec<Edit>,
    packages: usize,
}

struct Proposal {
    path: &'static str,
    lock: String,
    plan: Plan,
    expanded: bool,
}

impl Request {
    fn workspace(&self, files: &Files) -> Result<Workspace, Failure> {
        Workspace::from_files(files, &self.member, self.packages)
    }

    fn apply(&mut self) -> Result<Files, Failure> {
        let before = self.workspace(&self.files)?;
        let member = &before.members[before.selected()?];
        let path = &member.manifest_path;
        let mut files = self.files.clone();
        let store = self.registry.store().clone();
        let libraries = store.content().unwrap();
        for change in &self.edits {
            let table = if change.tests {
                edit::Table::Tests
            } else {
                edit::Table::Package
            };
            let alias = &change.alias;
            let root = change.root;
            let library = libraries
                .get(&root)
                .ok_or_else(|| format!("missing requested root {root}"))?;
            let id = &library.content.id;
            if name::local(&id.name) {
                return Err(
                    format!("{id} has a local name; only a workspace member can have one").into(),
                );
            }
            let previous = table.dependencies(&member.package).get(alias);
            let (source, ceiling) = match (&change.binding, previous) {
                (Some((source, allow)), None) => {
                    if let Some(source) = source {
                        edit::check_source(&before, source, root, id)?;
                    }
                    (source.as_ref(), Some(*allow))
                }
                (Some((source, allow)), Some(Dependency::Published(old, pin, locator, mask)))
                    if old == id && source == locator && *pin == root && *mask == *allow =>
                {
                    continue;
                }
                (None, Some(Dependency::Published(old, pin, locator, _))) if old == id => {
                    if *pin == root {
                        continue;
                    }
                    if matches!(locator, Some(SourceLocation::Registry(_))) {
                        let previous = &libraries
                            .get(pin)
                            .ok_or_else(|| format!("missing previous root {pin}"))?
                            .content
                            .version;
                        let version = &library.content.version;
                        if version < previous
                            || (previous.major == 0 && previous.minor != version.minor)
                        {
                            return Err(
                                format!("{id}: cannot update {previous} to {version}").into()
                            );
                        }
                    }
                    (locator.as_ref(), None)
                }
                (Some(_), _) => return Err(format!(
                    "{alias} is already bound; use an update for an existing published dependency"
                )
                .into()),
                _ => return Err(format!("{alias} is not a published binding of {id}").into()),
            };
            let text = edit::binding(
                &files[path],
                table,
                alias,
                id,
                &edit::Form::Published(root, source),
                ceiling,
                false,
            )?;
            files.insert(path.clone(), text.into_bytes().into());
        }
        if self
            .edits
            .iter()
            .any(|change| change.binding.is_none() && !change.tests)
        {
            let rebound = self.workspace(&files)?;
            let (selected, _, _) = select(
                &rebound,
                &store,
                Default::default(),
                None,
                &mut BTreeSet::new(),
                &mut self.registry,
                |_| false,
            )?;
            let path = Path::new(MANIFEST);
            let text = edit::selections(&files[path], &before.selections, &selected)?;
            files.insert(path.to_owned(), text.into_bytes().into());
        }
        Ok(files)
    }

    fn effective_lock(
        &mut self,
        tests: bool,
    ) -> Result<(&'static str, &[u8], Vec<String>), Failure> {
        if !self.edits.is_empty() {
            return Err("effective lock requires an unedited workspace".into());
        }
        let workspace = self.workspace(&self.files)?;
        let name = Lock::workspace_name(&workspace, tests);
        let store = self.registry.store().clone();
        let resolved = if tests {
            Resolution::resolve_tests(workspace, store, true)?
        } else {
            Resolution::resolve(workspace, store, true)?
        };
        let supplied = self.files.get(Path::new(name)).map(AsRef::as_ref);
        Lock::require_frozen(&resolved, supplied)?;
        require_active(&self.registry.graph(&resolved, None)?)?;
        let roots = resolved
            .published
            .iter()
            .filter(|(id, _)| !resolved.workspace.members.contains_key(*id))
            .map(|(_, root)| hirsel_core_ids::hex::encode(&root.0))
            .collect();
        Ok((name, supplied.unwrap(), roots))
    }

    fn propose(
        &mut self,
        compiler: CompilerIdentity,
        files: &Files,
        tests: bool,
    ) -> Result<Proposal, Failure> {
        let path = if tests { TEST_NAME } else { NAME };
        let store = self.registry.store().clone();
        let resolve = |workspace| {
            if tests {
                Resolution::resolve_tests(workspace, store.clone(), true)
            } else {
                Resolution::resolve(workspace, store.clone(), true)
            }
        };
        let baseline = resolve(self.workspace(&self.files)?)?;
        self.registry.graph(&baseline, None)?;
        let trial = resolve(self.workspace(files)?)?;
        let findings = self.registry.graph(&trial, None)?;
        require_active(&findings)?;
        let prior = self.files.get(Path::new(path)).map(AsRef::as_ref);
        let rows = prior.map(parse_rows).transpose()?;
        if let Some(rows) = &rows {
            for (id, row) in rows {
                if let hirsel_pkg::package_lock::RowKind::Published { root, version, .. } =
                    &row.kind
                {
                    let library = store
                        .content()
                        .unwrap()
                        .get(root)
                        .ok_or_else(|| format!("{path}: missing prior root {root}"))?;
                    if &library.content.id != id || &library.content.version != version {
                        return Err(format!("{path}: {root} is not {id} {version}").into());
                    }
                }
            }
        }
        let lock = encode_named(&make_rows(&trial), path);
        let mut plan = Plan::from_bytes(
            &baseline.workspace,
            &trial,
            files
                .iter()
                .filter(|(p, _)| p.ends_with(MANIFEST))
                .map(|(p, bytes)| (p.clone(), self.files[p].as_ref(), bytes.as_ref())),
            prior.zip(rows.as_ref()),
            (prior != Some(lock.as_bytes())).then_some((path, lock.as_str())),
            Some(&baseline),
        )?;
        plan.registry = registry_heads(&self.registry);
        let include_tests = tests || !trial.workspace.declares_test_dependencies();
        let check = |resolution| {
            package_audit::check_with_libraries(compiler, resolution, None, None, include_tests)
        };
        let checked = check(&trial)?;
        if !checked.authority.is_empty() {
            for change in &self.edits {
                if change.tests && !tests {
                    continue;
                }
                let Some((_, allow)) = &change.binding else {
                    continue;
                };
                let id = &store.content().unwrap()[&change.root].content.id;
                if let Some(card) = checked.cards.get(&id.compiler_id())
                    && card.reached.unresolved.is_none()
                    && let Some(mut error) = consent::needs_allow(id, card.reached.kinds, *allow)
                {
                    error.diagnostics.extend(
                        checked
                            .authority_violations
                            .iter()
                            .map(|v| v.to_diagnostic()),
                    );
                    return Err(error.into());
                }
            }
            return Err(hirsel_cli_output::Failure::with_diagnostics(
                hirsel_envelope::Refusal::new(
                    hirsel_envelope::RefusalCode::AuthorityDenied,
                    hirsel_envelope::ExitClass::Negative,
                    checked.authority.join("\n"),
                    hirsel_envelope::RetryPolicy::None,
                    None,
                ),
                checked
                    .authority_violations
                    .iter()
                    .map(|v| v.to_diagnostic())
                    .collect(),
            )
            .into());
        }
        let old = match check(&baseline) {
            Ok(checked) => Some(checked),
            Err(error) if error.is::<PackageCheckError>() => None,
            Err(error) => return Err(error),
        };
        let expanded = plan.authority(old.as_ref().map(|audit| &audit.cards), &checked.cards);
        Ok(Proposal {
            path,
            lock,
            plan,
            expanded,
        })
    }

    fn proposals(&mut self, compiler: CompilerIdentity) -> Result<(Files, Vec<Proposal>), Failure> {
        let mut files = self.apply()?;
        let mut locks = vec![self.propose(compiler, &files, false)?];
        if self.workspace(&files)?.declares_test_dependencies() {
            locks.push(self.propose(compiler, &files, true)?);
        }
        files.retain(|p, bytes| self.files[p] != *bytes);
        Ok((files, locks))
    }
}

fn json(value: &impl serde::Serialize) -> Result<String, Refusal> {
    serde_json::to_string(value).map_err(|e| Refusal::Internal(e.to_string()))
}

pub fn plan(
    compiler: CompilerIdentity,
    raw: u64,
    packages: u64,
    limit: usize,
    input: &[u8],
) -> Result<Vec<u8>, Refusal> {
    let [mode @ 0..=2, input @ ..] = input else {
        return Err(Refusal::Rejected("invalid dependency request".into()));
    };
    let mut request = input::read(input, raw, packages)?;
    let mut out = Reply {
        bytes: Vec::new(),
        limit,
    };
    if *mode != 0 {
        let (path, content, roots) = request
            .effective_lock(*mode == 2)
            .map_err(|error| Refusal::Rejected(error.to_string()))?;
        out.text(path)?;
        out.count(content.len())?;
        out.write(content)?;
        out.strings(roots.iter())?;
        return Ok(out.bytes);
    }
    match request.proposals(compiler) {
        Ok((manifests, locks)) => {
            out.write(&[0])?;
            out.count(manifests.len())?;
            for (path, bytes) in manifests {
                out.text(path.to_str().unwrap())?;
                out.count(bytes.len())?;
                out.write(&bytes)?;
            }
            out.count(locks.len())?;
            for item in locks {
                out.text(item.path)?;
                out.text(&item.lock)?;
                item.plan.write_changes(&mut out)?;
                out.write(&[u8::from(item.expanded)])?;
                out.text(&json(&item.plan)?)?;
            }
        }
        Err(error) => {
            let (code, diagnostics) =
                if let Some(failure) = error.downcast_ref::<hirsel_cli_output::Failure>() {
                    (failure.refusal.code.as_str(), &failure.diagnostics)
                } else if let Some(failure) = error.downcast_ref::<PackageCheckError>() {
                    ("package_check_failed", &failure.diagnostics)
                } else {
                    return Err(Refusal::Rejected(error.to_string()));
                };
            out.write(&[1])?;
            out.text(code)?;
            out.text(&error.to_string())?;
            let kinds = diagnostics
                .iter()
                .find_map(|d| match &d.repair {
                    Some(hirsel_envelope::RepairFact::NeedsConsentFlag { values, .. }) => {
                        Some(values.as_slice())
                    }
                    _ => None,
                })
                .unwrap_or_default();
            out.strings(kinds.iter())?;
            out.text(&json(diagnostics)?)?;
        }
    }
    Ok(out.bytes)
}

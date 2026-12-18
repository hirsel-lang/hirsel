use super::*;

impl Plan {
    pub(crate) fn from_bytes<'a>(
        before: &Workspace,
        trial: &Resolution,
        edits: impl IntoIterator<Item = (PathBuf, &'a [u8], &'a [u8])>,
        prior_lock: Option<(&[u8], &Rows)>,
        pending: Option<(&str, &str)>,
        baseline: Option<&Resolution>,
    ) -> Result<Self, String> {
        let mut files = Vec::new();
        let mut bindings = Vec::new();
        for (path, old, new) in edits {
            if old == new {
                continue;
            }
            let at = before.directory.join(&path);
            let old_config = if before.incomplete {
                Manifest::parse_tolerant(old, &at)?
            } else {
                Manifest::parse(old, &at)?
            };
            let new_config = if trial.workspace.incomplete {
                Manifest::parse_tolerant(new, &at)?
            } else {
                Manifest::parse(new, &at)?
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
            files.push(file(path, Some(old), new));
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
        if let Some((name, bytes)) = pending {
            files.push(file(
                name.into(),
                prior_lock.map(|(lock, _)| lock),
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
                        .or_else(|| match trial.store.read(root).ok()? {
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
        let meta = before
            .root
            .as_ref()
            .map(std::fs::File::metadata)
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(Self {
            workspace: before.directory.clone(),
            workspace_identity: meta.map(|meta| (meta.dev().to_string(), meta.ino().to_string())),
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

    pub(crate) fn write_changes(
        &self,
        out: &mut hirsel_compiler::grant::Reply,
    ) -> Result<(), hirsel_compiler::Refusal> {
        out.count(self.locks.len())?;
        for change in &self.locks {
            out.text(&change.id)?;
            for row in [&change.before, &change.after] {
                let selection = row.as_ref().map(|row| &row.selection);
                out.text(
                    selection
                        .and_then(|s| s.version.as_deref())
                        .unwrap_or_default(),
                )?;
                out.text(
                    selection
                        .and_then(|s| s.root.as_deref())
                        .and_then(|r| r.strip_prefix("sha256:"))
                        .unwrap_or_default(),
                )?;
            }
        }
        out.count(self.authority.values().map(|diff| diff.exports.len()).sum())?;
        for (id, diff) in &self.authority {
            for (name, change) in &diff.exports {
                out.text(id)?;
                out.text(name)?;
                out.strings(change.reached.added.iter())?;
                out.strings(change.reached.removed.iter())?;
            }
        }
        Ok(())
    }
}

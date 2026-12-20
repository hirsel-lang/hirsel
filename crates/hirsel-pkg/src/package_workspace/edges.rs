use super::*;

pub(super) struct EdgeInputs<'a> {
    pub(super) root: &'a File,
    pub(super) opened: &'a BTreeMap<FileId, Id>,
    pub(super) root_manifest: &'a Path,
    pub(super) inherited: Option<&'a BTreeMap<String, Dependency>>,
}

pub(super) fn is_removed_toolchain(id: &Id) -> bool {
    crate::package_content::toolchain_major(&id.name) != Some(id.major)
}

fn resolve_dependency<'a>(
    dependency: &'a Dependency,
    inherited: Option<&'a BTreeMap<String, Dependency>>,
    name: &str,
    relative: &'a Path,
    manifest: &Path,
    field: &str,
) -> Result<(&'a Dependency, &'a Path), String> {
    match dependency {
        Dependency::Inherited => inherited
            .and_then(|rows| rows.get(name))
            .map(|dep| (dep, Path::new("")))
            .ok_or_else(|| {
                format!(
                    "{}: {field}.{name}: the workspace declares no {name}",
                    manifest.display()
                )
            }),
        other => Ok((other, relative)),
    }
}

pub(super) fn check_charge(
    package: &Package,
    workspace: Option<&crate::package_manifest::Workspace>,
    manifest: &Path,
) -> Result<(), String> {
    if package.inherit_charge
        && workspace
            .and_then(|config| config.charge.as_ref())
            .is_none()
    {
        return Err(format!(
            "{}: package.charge: the workspace declares no charge",
            manifest.display()
        ));
    }
    Ok(())
}

impl EdgeInputs<'_> {
    pub(super) fn add(
        &self,
        dependencies: &BTreeMap<String, Dependency>,
        relative: &Path,
        manifest: &Path,
        edges: &mut BTreeMap<Id, Edge>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let field = "dependencies";
        for (name, dependency) in dependencies {
            let (dependency, from) =
                resolve_dependency(dependency, self.inherited, name, relative, manifest, field)?;
            let (expected, edge) = match dependency {
                Dependency::Inherited => unreachable!(),
                Dependency::Toolchain(id) if is_removed_toolchain(id) => {
                    return Err(format!(
                        "{}: {field}.{name}: {id} is not supplied by this toolchain",
                        manifest.display()
                    )
                    .into());
                }
                Dependency::Toolchain(id) => (id, Edge::Toolchain),
                Dependency::Member(id, path) => {
                    let found = if Path::new(path).is_absolute() {
                        None
                    } else {
                        walk(self.root, &from.join(path)).ok().and_then(|entry| {
                            let id = identity(&entry.directory().ok()?).ok()?;
                            self.opened.get(&id)
                        })
                    };
                    let found = found.ok_or_else(|| {
                        format!(
                            "{}: {field}.{name}: {path} is not a member of the workspace at {}",
                            manifest.display(),
                            self.root_manifest.display()
                        )
                    })?;
                    if id != found {
                        return Err(format!(
                            "{}: {field}.{name}: {path} is {found}, not {id}",
                            manifest.display()
                        )
                        .into());
                    }
                    (id, Edge::Member)
                }
                Dependency::Published(id, root, source) => {
                    let source = match source {
                        Some(SourceLocation::Archive(path)) => {
                            let path = archive_path(from, path).ok_or_else(|| format!(
                                "{}: {field}.{name}: archive {path:?} is not inside the workspace root. \
                                 To distribute the archive with the workspace, use a relative path inside the workspace root. \
                                 Otherwise, remove the invalid binding and run `hirsel add <external.hpkg> --as {name} --root {root}` from the owning package. \
                                 Preserve the approved authority ceiling with `--allow` and make the package store available on build hosts.",
                                manifest.display()
                            ))?;
                            Some(SourceLocation::Archive(path))
                        }
                        other => other.clone(),
                    };
                    (id, Edge::Published(*root, source))
                }
            };
            if edges
                .insert(expected.clone(), edge.clone())
                .is_some_and(|earlier| earlier != edge)
            {
                return Err(format!(
                    "{}: {field}.{name}: bindings of {expected} differ",
                    manifest.display()
                )
                .into());
            }
        }
        Ok(())
    }
}

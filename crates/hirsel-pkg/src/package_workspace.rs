use crate::package_content::{ARCHIVE_LIMIT, Id, Root};
use crate::package_dir::MANIFEST;
use crate::package_files::{Captured, FileId, WalkError, open_directory, walk};
use crate::package_manifest::{Dependency, Manifest, Package, SourceLocation};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq)]
enum Edge {
    Toolchain,
    Member,
    Published(Root, Option<SourceLocation>),
}

mod capture;
mod edges;
pub(crate) use capture::archive_path;
use capture::{WorkspaceRootRefusal, cycles, read_manifest};
use edges::{EdgeInputs, check_charge};

struct Discovered {
    dir: File,
    path: PathBuf,
    manifest: Result<Manifest, String>,
}

fn parent(directory: &File) -> io::Result<File> {
    // This ascent discovers workspace ownership; it is not a confined walk.
    hirsel_host_tools::open_parent(directory)
}

fn identity(directory: &File) -> io::Result<FileId> {
    directory.metadata().map(|metadata| FileId::of(&metadata))
}

type Manifests = BTreeMap<FileId, Option<Captured>>;

fn capture_manifest(
    manifests: &mut Manifests,
    directory: &File,
    path: &Path,
) -> Result<Option<Captured>, Box<dyn std::error::Error>> {
    let id = identity(directory)?;
    Ok(match manifests.entry(id) {
        std::collections::btree_map::Entry::Occupied(entry) => entry.get().clone(),
        std::collections::btree_map::Entry::Vacant(entry) => {
            let value = read_manifest(directory, path)?;
            entry.insert(value).clone()
        }
    })
}

fn ancestor_spelling(path: &Path) -> PathBuf {
    if path.ends_with("..") {
        return path.join("..");
    }
    if path == Path::new(".") {
        return PathBuf::from("..");
    }
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => PathBuf::from("."),
        Some(parent) if parent != path => parent.to_path_buf(),
        _ => path.join(".."),
    }
}

fn discover(
    dir: &Path,
    manifests: &mut Manifests,
) -> Result<Option<(Discovered, Discovered)>, Box<dyn std::error::Error>> {
    let mut directory = open_directory(dir).map_err(hirsel_core_ids::path_error::at(dir))?;
    let mut path = dir.to_path_buf();
    let mut member: Option<Discovered> = None;
    let first;
    loop {
        if let Some(captured) = capture_manifest(manifests, &directory, &path)? {
            let at = path.join(MANIFEST);
            let (workspace, manifest) = Manifest::classify(&captured.bytes, &at);
            if !workspace && member.is_some() {
                manifest?;
            } else {
                let discovered = Discovered {
                    dir: directory.try_clone()?,
                    path: path.clone(),
                    manifest,
                };
                if workspace {
                    first = discovered;
                    break;
                }
                member = Some(discovered);
            }
        }
        let above = parent(&directory)?;
        let id = identity(&directory)?;
        if identity(&above)? == id {
            let Some(member) = member else {
                return Ok(None);
            };
            let same = Discovered {
                dir: member.dir.try_clone()?,
                path: member.path.clone(),
                manifest: Ok(Manifest {
                    toolchain: None,
                    selections: None,
                    package: None,
                    workspace: None,
                }),
            };
            return Ok(Some((same, member)));
        }
        directory = above;
        path = ancestor_spelling(&path);
    }
    let requested = match member {
        Some(member) => member,
        None => Discovered {
            dir: first.dir.try_clone()?,
            path: first.path.clone(),
            manifest: Ok(Manifest {
                toolchain: None,
                selections: None,
                package: None,
                workspace: None,
            }),
        },
    };
    Ok(Some((first, requested)))
}

/// Validate workspace membership and the selected package's launch allowances.
pub fn launch_settings(
    dir: &Path,
) -> Result<crate::package_manifest::ManifestLaunch, Box<dyn std::error::Error>> {
    let mut manifests = Manifests::new();
    let Some((root, selected)) = discover(dir, &mut manifests)? else {
        return Ok(Default::default());
    };
    let root_id = identity(&root.dir)?;
    let selected_id = identity(&selected.dir)?;
    let root_manifest = root.path.join(MANIFEST);
    let selected_manifest = selected.path.join(MANIFEST);
    let mut root_config = match root.manifest {
        Ok(config) => config,
        Err(error) => {
            let running = crate::installed::running_version()?;
            let mut refusals = vec![error];
            // The embedded root package is the first member. An incompatible
            // root package must not prevent reading the listed members' minimums.
            if let Some(captured) = manifests.get(&root_id).and_then(Option::as_ref)
                && matches!(
                    Manifest::minimum_refusal(&captured.bytes, &root_manifest, running),
                    Some((true, _))
                )
                && let Some(members) =
                    hirsel_config_schema::project_workspace_members(&captured.bytes)
            {
                let mut seen = BTreeSet::from([root_id]);
                for member in members {
                    let Ok(dir) =
                        walk(&root.dir, Path::new(&member)).and_then(|item| item.directory())
                    else {
                        continue;
                    };
                    if !seen.insert(identity(&dir)?) {
                        continue;
                    }
                    let path = root.path.join(member);
                    if let Ok(Some(captured)) = capture_manifest(&mut manifests, &dir, &path)
                        && let Some((_, refusal)) = Manifest::minimum_refusal(
                            &captured.bytes,
                            &path.join(MANIFEST),
                            running,
                        )
                    {
                        refusals.push(refusal);
                    }
                }
            }
            return Err(refusals.join("\nhirsel: ").into());
        }
    };
    let mut selected_config = Some(selected.manifest);
    if root_id == selected_id {
        let same = selected_config.take().unwrap()?;
        root_config.selections = root_config.selections.or(same.selections);
        root_config.package = root_config.package.or(same.package);
    }
    let root_refusal = root_config
        .workspace
        .as_ref()
        .filter(|_| root_id == selected_id && root_config.package.is_none())
        .map(|config| WorkspaceRootRefusal::new(root_manifest.clone(), &config.members));
    if let Some(refusal) = root_refusal {
        return Err(refusal.into());
    }
    let mut opened = BTreeMap::new();
    let mut drafts = BTreeMap::new();

    let workspace = root_config.workspace;
    let package = root_config.package;
    if let Some(package) = package {
        opened.insert(root_id, package.id.clone());
        drafts.insert(
            package.id.clone(),
            (
                root.dir.try_clone()?,
                PathBuf::new(),
                root_manifest.clone(),
                package,
            ),
        );
    }
    if let Some(config) = &workspace {
        let mut refusals = Vec::new();
        let mut listed_ids = BTreeSet::from([root_id]);
        for listed in &config.members {
            let result = (|| -> Result<_, Box<dyn std::error::Error>> {
                let opened_member = walk(&root.dir, Path::new(listed)).map_err(|error| {
                    format!(
                        "{}: workspace.members: {listed:?} {}",
                        root_manifest.display(),
                        error.explain("workspace", "a directory")
                    )
                })?;
                let relative = opened_member.path.clone();
                if relative.to_str().is_none() {
                    return Err(format!(
                        "{}: workspace.members: {listed:?} resolves to a non-UTF-8 directory name",
                        root_manifest.display()
                    )
                    .into());
                }
                let dir = opened_member.directory().map_err(|error| {
                    format!(
                        "{}: workspace.members: {listed:?} {}",
                        root_manifest.display(),
                        error.explain("workspace", "a directory")
                    )
                })?;
                let dir_id = identity(&dir)?;
                if !listed_ids.insert(dir_id) {
                    return Err(format!(
                        "{}: workspace.members: {listed:?} is listed twice",
                        root_manifest.display()
                    )
                    .into());
                }
                let path = root.path.join(listed);
                let manifest_path = path.join(MANIFEST);
                let manifest = if dir_id == selected_id
                    && let Some(manifest) = selected_config.take()
                {
                    manifest?
                } else {
                    let captured = capture_manifest(&mut manifests, &dir, &path)?
                        .ok_or_else(|| format!("{}: does not exist", manifest_path.display()))?;
                    Manifest::parse(&captured.bytes, &manifest_path)?
                };
                if manifest.toolchain.is_some() {
                    return Err(format!(
                        "{}: toolchain belongs on the workspace manifest",
                        manifest_path.display()
                    )
                    .into());
                }
                if manifest.selections.is_some() {
                    return Err(format!(
                        "{}: selections: only the workspace root's manifest selects",
                        manifest_path.display()
                    )
                    .into());
                }
                if manifest.workspace.is_some() {
                    return Err(format!(
                        "{}: workspace.members: {listed:?} belongs to the workspace at {}",
                        root_manifest.display(),
                        manifest_path.display()
                    )
                    .into());
                }
                let mut ancestor_path = relative.parent();
                let mut ancestor = parent(&dir)?;
                loop {
                    if identity(&ancestor)? == root_id {
                        break;
                    }
                    let Some(relative) = ancestor_path else {
                        return Err(format!(
                            "{}: workspace.members: {listed:?} resolves outside the workspace",
                            root_manifest.display()
                        )
                        .into());
                    };
                    let at = root.path.join(relative);
                    if let Some(captured) = capture_manifest(&mut manifests, &ancestor, &at)? {
                        if Manifest::parse(&captured.bytes, &at.join(MANIFEST))?
                            .workspace
                            .is_some()
                        {
                            return Err(format!(
                                "{}: workspace.members: {listed:?} belongs to the workspace at {}",
                                root_manifest.display(),
                                at.join(MANIFEST).display()
                            )
                            .into());
                        }
                    }
                    let above = parent(&ancestor)?;
                    if identity(&above)? == identity(&ancestor)? {
                        return Err(format!(
                            "{}: workspace.members: {listed:?} resolves outside the workspace",
                            root_manifest.display()
                        )
                        .into());
                    }
                    ancestor_path = relative.parent();
                    ancestor = above;
                }
                let package = manifest.package.ok_or_else(|| {
                    format!("{}: expected a package record", manifest_path.display())
                })?;
                if drafts.contains_key(&package.id) {
                    return Err(format!(
                        "{}: workspace.members: {listed:?} repeats {}",
                        root_manifest.display(),
                        package.id
                    )
                    .into());
                }
                Ok((dir_id, dir, relative, manifest_path, package))
            })();
            match result {
                Ok((dir_id, dir, relative, manifest_path, package)) => {
                    opened.insert(dir_id, package.id.clone());
                    drafts.insert(package.id.clone(), (dir, relative, manifest_path, package));
                }
                Err(error) => refusals.push(error.to_string()),
            }
        }
        if let Some(Err(error)) = selected_config {
            refusals.push(error);
        }
        if !refusals.is_empty() {
            return Err(refusals.join("\nhirsel: ").into());
        }
    }
    let member = opened.get(&selected_id).cloned();
    if member.is_none() && root_id != selected_id {
        return Err(format!(
            "{} is inside the workspace at {} but is not one of its members",
            selected_manifest.display(),
            root_manifest.display()
        )
        .into());
    }
    let selections = root_config.selections.unwrap_or_default();
    if let Some(id) = selections.keys().find(|id| drafts.contains_key(*id)) {
        return Err(format!(
            "{}: selections: {id} is a member of this workspace",
            root_manifest.display()
        )
        .into());
    }
    let mut edges_by_member = BTreeMap::new();
    for (id, (_, relative, manifest, package)) in &drafts {
        check_charge(package, workspace.as_ref(), manifest)?;
        let mut edges = BTreeMap::new();
        EdgeInputs {
            root: &root.dir,
            opened: &opened,
            root_manifest: &root_manifest,
            inherited: workspace.as_ref().map(|config| &config.dependencies),
        }
        .add(&package.dependencies, relative, manifest, &mut edges)?;
        edges_by_member.insert(id.clone(), edges);
    }
    cycles(&edges_by_member)?;
    let mut selected = None;
    for (id, (dir, _, manifest_path, package)) in drafts {
        capture::check_files(&dir, &manifest_path, &package)?;
        if Some(&id) == member.as_ref() {
            selected = Some(package);
        }
    }
    let package = selected.expect("discovery requires a package or a workspace root");
    crate::package_dir::grants::validate_exec(package.program.as_ref())?;
    Ok(package.launch)
}

use super::*;

#[derive(Clone, Debug, Serialize)]
pub struct WorkspaceRootRefusal {
    manifest: PathBuf,
    members: Vec<String>,
    omitted: usize,
}

impl WorkspaceRootRefusal {
    pub(super) fn new(manifest: PathBuf, members: &[String]) -> Self {
        const SHOWN: usize = 12;
        let mut ordered: Vec<_> = members.iter().collect();
        ordered.sort_unstable();
        Self {
            manifest,
            members: ordered.into_iter().take(SHOWN).cloned().collect(),
            omitted: members.len().saturating_sub(SHOWN),
        }
    }
}

impl std::fmt::Display for WorkspaceRootRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} is a workspace root, not a package; name a member directory",
            self.manifest.display()
        )?;
        if self.members.is_empty() {
            return write!(f, ". The manifest declares no members");
        }
        write!(f, ". Declared members: ")?;
        for (i, member) in self.members.iter().enumerate() {
            if i != 0 {
                write!(f, ", ")?;
            }
            write!(f, "{member:?}")?;
        }
        if self.omitted != 0 {
            write!(f, ", and {} more (see the manifest)", self.omitted)?;
        }
        Ok(())
    }
}

impl std::error::Error for WorkspaceRootRefusal {}

pub(crate) fn archive_path(from: &Path, path: &str) -> Option<String> {
    if path.is_empty() || path.starts_with('/') {
        return None;
    }
    let mut components: Vec<_> = from.iter().map(|c| c.to_str()).collect::<Option<_>>()?;
    for component in path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                components.pop()?;
            }
            normal => components.push(normal),
        }
    }
    (!components.is_empty()).then(|| components.join("/"))
}

pub(super) fn cycles(edges: &BTreeMap<Id, BTreeMap<Id, Edge>>) -> Result<(), String> {
    let mut finished = BTreeSet::new();
    for start in edges.keys() {
        if finished.contains(start) {
            continue;
        }
        let member_edges = |id: &Id| {
            edges[id]
                .iter()
                .filter_map(|(id, edge)| matches!(edge, Edge::Member).then_some(id))
        };
        let mut stack = vec![(start, member_edges(start))];
        let mut visiting = BTreeMap::from([(start, 0)]);
        while let Some((id, outgoing)) = stack.last_mut() {
            let Some(next) = outgoing.next() else {
                finished.insert(*id);
                visiting.remove(id);
                stack.pop();
                continue;
            };
            if finished.contains(next) {
                continue;
            }
            if let Some(&first) = visiting.get(next) {
                let mut cycle: Vec<_> = stack[first..].iter().map(|(id, _)| *id).collect();
                let smallest = cycle
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, id)| *id)
                    .unwrap()
                    .0;
                cycle.rotate_left(smallest);
                cycle.push(cycle[0]);
                return Err(format!(
                    "the members' path bindings form a cycle: {}",
                    cycle
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" -> ")
                ));
            }
            visiting.insert(next, stack.len());
            stack.push((next, member_edges(next)));
        }
    }
    Ok(())
}

pub(super) fn read_manifest(dir: &File, path: &Path) -> Result<Option<Captured>, String> {
    let manifest = path.join(MANIFEST);
    let file = match walk(dir, Path::new(MANIFEST)) {
        Ok(file) => file,
        Err(WalkError::Missing) => return Ok(None),
        Err(error) => {
            return Err(format!(
                "{}: {}",
                manifest.display(),
                error.explain("package", "a regular file")
            ));
        }
    };
    let captured = file.read(ARCHIVE_LIMIT).map_err(|error| {
        format!(
            "{}: {}",
            manifest.display(),
            error.explain("package", "a regular file")
        )
    })?;
    Ok(Some(captured))
}

fn file_error(path: &Path, field: &str, file: &str, error: &WalkError) -> String {
    format!(
        "{}: {field} {file:?} {}",
        path.display(),
        error.explain("package", "a regular file")
    )
}

// Discovery still refuses missing, oversized or inaccessible inputs even when
// the launcher only needs the selected package's allowances.
pub(super) fn check_files(
    dir: &File,
    manifest_path: &Path,
    package: &Package,
) -> Result<(), String> {
    let read = |file: &str, field: &str| {
        let result = walk(dir, Path::new(file)).and_then(|file| file.read(ARCHIVE_LIMIT));
        result
            .map(|_| ())
            .map_err(|error| file_error(manifest_path, field, file, &error))
    };
    for file in package.sources.keys() {
        read(file, "sources:")?;
    }
    for file in package.test_sources.keys() {
        read(file, "tests.sources:")?;
    }
    for path in &package.refusal_cases {
        read(path, "tests.refusals:")?;
    }
    for (module, files) in &package.foreign {
        for (file, what) in files {
            read(file, &format!("foreign.{}: {what}", module.join(".")))?;
        }
    }
    let mut remaining = crate::package_content::ASSET_BYTES;
    for path in &package.assets {
        let error = |e| file_error(manifest_path, "assets:", path, &e);
        let opened =
            crate::package_files::walk_with_links(dir, Path::new(path), false).map_err(error)?;
        if opened.length() > remaining as u64 {
            return Err(crate::package_content::ASSET_OVERFLOW.into());
        }
        let bytes = opened
            .read_vec(remaining.min(ARCHIVE_LIMIT))
            .map_err(error)?;
        remaining -= bytes.len();
    }
    Ok(())
}

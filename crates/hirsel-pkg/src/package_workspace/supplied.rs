use super::*;
use std::sync::Arc;

pub(super) fn relative(from: &Path, path: &str) -> Option<PathBuf> {
    let mut result = from.to_owned();
    for component in Path::new(path).components() {
        match component {
            std::path::Component::Normal(name) => result.push(name),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir if result.pop() => {}
            _ => return None,
        }
    }
    Some(result)
}

impl Workspace {
    pub fn from_files(
        files: &BTreeMap<PathBuf, Arc<[u8]>>,
        selected: &Path,
        limit: usize,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let read = |path: &Path| {
            files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("{}: does not exist", path.display()))
        };
        let root = Path::new(MANIFEST);
        let config = Manifest::parse(&read(root)?, root)?;
        let workspace = config.workspace;
        let mut packages = BTreeMap::new();
        if let Some(package) = config.package {
            packages.insert(PathBuf::new(), package);
        }
        if let Some(ws) = &workspace {
            for name in &ws.members {
                let directory = relative(Path::new(""), name)
                    .filter(|p| !p.as_os_str().is_empty() && p.to_str() == Some(name))
                    .ok_or_else(|| format!("invalid workspace member {name}"))?;
                let path = directory.join(MANIFEST);
                let manifest = Manifest::parse(&read(&path)?, &path)?;
                if manifest.workspace.is_some()
                    || manifest.selections.is_some()
                    || manifest.toolchain.is_some()
                {
                    return Err(format!(
                        "{}: workspace, selections and toolchain belong on the root manifest",
                        path.display()
                    )
                    .into());
                }
                let package = manifest.package.ok_or("expected a package record")?;
                if packages.insert(directory, package).is_some() {
                    return Err(format!("workspace.members: {name:?} is listed twice").into());
                }
            }
        }
        if packages.len() > limit {
            return Err("too many workspace packages".into());
        }
        let logical: BTreeMap<_, _> = packages
            .iter()
            .map(|(dir, p)| (dir.clone(), p.id.clone()))
            .collect();
        for path in files
            .keys()
            .filter(|path| path.ends_with(MANIFEST) && *path != root)
        {
            if !logical.contains_key(path.parent().unwrap()) {
                return Err(format!("{} is not a workspace member", path.display()).into());
            }
        }
        let member = logical
            .get(selected)
            .ok_or_else(|| format!("{} is not a package in this workspace", selected.display()))?
            .clone();
        let selections = config.selections.unwrap_or_default();
        let mut members = BTreeMap::new();
        let mut edges_by_member = BTreeMap::new();
        for (directory, package) in packages {
            let manifest_path = directory.join(MANIFEST);
            let id = package.id.clone();
            if members.contains_key(&id) || selections.contains_key(&id) {
                return Err(format!("{id} is repeated or selected as a workspace member").into());
            }
            check_charge(&package, workspace.as_ref(), &manifest_path)?;
            let mut edges = BTreeMap::new();
            let mut aliases = BTreeMap::new();
            let mut ceilings = BTreeMap::new();
            EdgeInputs {
                disk: None,
                logical: Some(&logical),
                root_manifest: root,
                inherited: workspace.as_ref().map(|ws| &ws.dependencies),
                tolerant: false,
            }
            .add(
                &package.dependencies,
                "dependencies",
                &directory,
                &manifest_path,
                &mut Trace::default(),
                &mut false,
                &mut edges,
                &mut aliases,
                &mut ceilings,
            )?;
            edges_by_member.insert(id.clone(), edges.clone());
            let (mut content, tests, refusal_cases) =
                capture::member_content(&package, |file, _, _| {
                    read(&directory.join(file)).map(Some)
                })?;
            let mut remaining = crate::package_content::ASSET_BYTES;
            for name in &package.assets {
                let bytes = read(&directory.join(name))?;
                remaining = remaining
                    .checked_sub(bytes.len())
                    .ok_or(crate::package_content::ASSET_OVERFLOW)?;
                content
                    .assets
                    .insert(name.clone(), bytes::Bytes::from_owner(bytes));
            }
            members.insert(
                id,
                Member {
                    directory,
                    manifest_path,
                    package,
                    edges,
                    aliases,
                    ceilings,
                    content,
                    tests,
                    refusal_cases,
                    directory_id: None,
                    toolchain: false,
                    supplied: false,
                    closed_example: false,
                },
            );
        }
        cycles(&edges_by_member)?;
        Ok(Self {
            root: None,
            directory: PathBuf::new(),
            member: Some(member),
            members,
            selections,
            workspace_dependencies: workspace.map(|ws| ws.dependencies).unwrap_or_default(),
            incomplete: false,
            root_refusal: None,
            library_root: None,
            inputs: Default::default(),
            manifests: Default::default(),
            test_bindings: Default::default(),
        })
    }
}

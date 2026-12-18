use super::*;
use hirsel_core_check::{CoreImage, Meter, PackageProduct, image, install_info::InstalledCheck};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::installed::{InstalledPackages, PackageCache};
use hirsel_pkg::package_content::toolchain_supply;
use hirsel_pkg::package_manifest::{Package, SourceLocation, Workspace};
use hirsel_pkg::package_workspace::{archive_path, check_charge, resolve_dependency};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Manifests<'a> {
    roots: BTreeMap<&'a str, Result<Workspace, String>>,
    packages: BTreeMap<&'a str, Result<Package, String>>,
}

impl<'a> Manifests<'a> {
    pub fn parse(&mut self, dir: &'a str, files: &Files) {
        if dir.starts_with('@') {
            return;
        }
        let path = format!("{dir}/{MANIFEST}");
        let Some(bytes) = files.get(MANIFEST) else {
            self.packages.insert(dir, Err(format!("missing {path}")));
            return;
        };
        let (workspace, parsed) = Manifest::classify(bytes, Path::new(&path));
        match parsed {
            Ok(manifest) => {
                if let Some(root) = manifest.workspace {
                    self.roots.insert(dir, Ok(root));
                }
                if let Some(package) = manifest.package {
                    self.packages.insert(dir, Ok(package));
                }
            }
            Err(error) if workspace => {
                self.roots.insert(dir, Err(error));
            }
            Err(error) => {
                self.packages.insert(dir, Err(error));
            }
        }
    }

    fn owner(&self, dir: &str) -> Option<&'a str> {
        Path::new(dir).ancestors().find_map(|path| {
            self.roots
                .get_key_value(path.to_str()?)
                .map(|(&root, _)| root)
        })
    }

    pub fn root_status(&self, dir: &str) -> Option<Result<(), String>> {
        let config = self.roots.get(dir)?;
        Some(config.as_ref().map_err(Clone::clone).and_then(|root| {
            for name in &root.members {
                let member = format!("{dir}/{name}");
                if !self.packages.contains_key(member.as_str()) || self.owner(&member) != Some(dir)
                {
                    return Err(format!(
                        "{dir}/{MANIFEST}: missing or nested workspace member {member}"
                    ));
                }
            }
            Ok(())
        }))
    }

    pub fn package(&self, dir: &str, tests: bool) -> Result<(Package, Option<&'a str>), String> {
        let mut package = self.packages[dir].clone()?;
        let path = format!("{dir}/{MANIFEST}");
        let manifest = Path::new(&path);
        let owner = self.owner(dir);
        let root = owner.unwrap_or("");
        let workspace = owner
            .map(|name| self.roots[name].as_ref().map_err(Clone::clone))
            .transpose()?;
        let relative = Path::new(dir).strip_prefix(root).unwrap();
        if let Some(ws) = workspace
            && dir != root
            && !ws.members.iter().any(|name| Path::new(name) == relative)
        {
            return Err(format!("{dir} is not a member of {root}/{MANIFEST}"));
        }
        check_charge(&package, workspace, manifest)?;
        if !tests {
            package.test_dependencies.clear();
        }
        for (field, rows) in [
            ("dependencies", &mut package.dependencies),
            ("tests.dependencies", &mut package.test_dependencies),
        ] {
            for (name, row) in rows {
                let (dep, from) = resolve_dependency(
                    row,
                    workspace.map(|ws| &ws.dependencies),
                    name,
                    relative,
                    manifest,
                    field,
                )?;
                *row = match dep {
                    Dependency::Member(id, location, ceiling) => {
                        let relative = super::relative(from.to_str().unwrap(), location)
                            .ok_or_else(|| format!("{path}: invalid member path for {name}"))?;
                        let full = Path::new(root).join(relative);
                        let target = full.to_str().unwrap().trim_end_matches('/');
                        if self.owner(target) != owner {
                            return Err(format!("{path}: {target} is outside this workspace"));
                        }
                        Dependency::Member(id.clone(), target.to_owned(), *ceiling)
                    }
                    Dependency::Published(_, _, Some(SourceLocation::Archive(file)), _)
                        if archive_path(from, file).is_none() =>
                    {
                        return Err(format!("{path}: invalid archive path for {name}"));
                    }
                    other => other.clone(),
                };
            }
        }
        Ok((package, owner))
    }

    pub fn workspace_only(&self, dir: &str) -> bool {
        self.roots.contains_key(dir) && !self.packages.contains_key(dir)
    }
}

type Captured = Result<(Content, [u8; 32]), String>;

pub(super) struct Toolchain {
    compiler: CompilerIdentity,
    pub(super) images: image::WorkspaceImages,
    projections: BTreeMap<ContentHash, Facts>,
    kit: Result<Option<InstalledCheck>, String>,
    core: Option<Arc<CoreImage>>,
    std: std::cell::OnceCell<Result<Arc<CoreImage>, String>>,
    installed: BTreeMap<Id, Captured>,
    bindings: BTreeMap<Id, Result<Supply, String>>,
}

struct Supply {
    installed: BTreeSet<Id>,
    pinned: BTreeMap<Root, hirsel_pkg::package_content::Library>,
    stamp: ContentHash,
}

impl Toolchain {
    pub fn new(compiler: CompilerIdentity) -> Self {
        Self {
            compiler,
            images: Default::default(),
            projections: Default::default(),
            kit: crate::installation().map_err(|e| e.to_string()),
            core: None,
            std: Default::default(),
            installed: BTreeMap::new(),
            bindings: BTreeMap::new(),
        }
    }

    fn std_image(&self, kit: &InstalledCheck) -> Result<Arc<CoreImage>, String> {
        self.std
            .get_or_init(|| {
                kit.product(self.compiler, "std")
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| "the installed toolchain has no std image".to_owned())
            })
            .clone()
    }

    fn capture(&mut self, id: &Id) -> Result<Supply, String> {
        let (installed, pinned) = toolchain_supply(vec![id.clone()])?;
        let kit = self.kit.as_ref().map_err(Clone::clone)?;
        let mut stamps = Vec::new();
        for package in &installed {
            let captured = self.installed.entry(package.clone()).or_insert_with(|| {
                let mut cache = PackageCache::default();
                let content = InstalledPackages::read_cached(
                    package,
                    || Ok(kit.as_ref().map(|kit| InstalledPackages(kit.cache()))),
                    Some(&mut cache),
                )
                .map_err(|error| error.to_string())?;
                Ok((content, cache.stamp(package).unwrap()))
            });
            let (_, stamp) = captured.as_ref().map_err(Clone::clone)?;
            stamps.push((package.to_string(), *stamp));
        }
        let roots: Vec<_> = pinned.keys().collect();
        let image = kit
            .as_ref()
            .map(|kit| self.std_image(kit).map(|image| image.identity))
            .transpose()?;
        let stamp = encoding::hash_fixed("hirsel.workspace.toolchain", &(stamps, roots, image))
            .map_err(|e| e.to_string())?;
        Ok(Supply {
            installed,
            pinned,
            stamp,
        })
    }

    pub fn stamps(&mut self, member: &Member) -> Vec<Result<ContentHash, String>> {
        let mut stamps = Vec::new();
        for (_, dep) in member.edges(true) {
            if let Dependency::Toolchain(id) = dep {
                if !self.bindings.contains_key(id) {
                    let result = self.capture(id);
                    self.bindings.insert(id.clone(), result);
                }
                stamps.push(
                    self.bindings[id]
                        .as_ref()
                        .map(|s| s.stamp)
                        .map_err(Clone::clone),
                );
            }
        }
        stamps
    }

    pub fn use_images(
        &mut self,
        request: &mut CheckRequest,
        owner: &Id,
        directories: &BTreeMap<hirsel_core_ids::PackageId, &str>,
        limit: usize,
        checked: &mut impl FnMut(&str),
    ) -> Result<Option<Facts>, String> {
        let kit = self.kit.as_ref().map_err(Clone::clone)?;
        let base = if request
            .inputs
            .packages
            .iter()
            .any(|p| p.package.name == "std")
        {
            let Some(kit) = kit else {
                return Ok(None);
            };
            self.std_image(kit)?
        } else if let Some(core) = &self.core {
            core.clone()
        } else {
            let core =
                PackageProduct::bundled(self.compiler, &request.store, &mut Meter::new(false))
                    .map_err(|e| e.to_string())?
                    .image;
            self.core = Some(core.clone());
            core
        };
        if !request.use_image(base).map_err(|e| e.to_string())? {
            return Err("toolchain image does not match the requested libraries".into());
        }
        let installed = kit.as_ref().map(InstalledCheck::images);
        let produced = request.store.join("images");
        let key = self
            .images
            .prepare(
                self.compiler,
                request,
                &owner.compiler_id(),
                &image::ImageStores {
                    checked: installed.as_slice(),
                    produced: &produced,
                },
                &mut |key, id, product, check| {
                    let Some(&dir) = directories.get(id).filter(|dir| dir.starts_with('@')) else {
                        return;
                    };
                    checked(dir);
                    let mut facts = empty(limit);
                    let snapshot = BTreeSet::new();
                    let result = project(
                        &mut facts,
                        product,
                        check,
                        id,
                        Some(dir),
                        &snapshot,
                        &mut |_, _| {},
                    )
                    .map(|()| facts.bytes);
                    self.projections.insert(key, result);
                },
            )
            .map_err(|e| e.to_string())?;
        Ok(key.and_then(|key| self.projections.remove(&key)))
    }

    pub fn add(&self, bound: &BTreeSet<&Id>, request: &mut CheckRequest) -> Result<(), String> {
        let mut supplied = BTreeMap::new();
        for id in bound {
            let supply = self.bindings[*id].as_ref().map_err(Clone::clone)?;
            for package in &supply.installed {
                let (content, _) = self.installed[package].as_ref().map_err(Clone::clone)?;
                if let Some((_, Some(_))) = supplied.insert(package, (content, None)) {
                    return Err(format!("conflicting toolchain bindings for {package}"));
                }
            }
            for (root, library) in &supply.pinned {
                let content = &library.content;
                if let Some((_, prior)) = supplied.insert(&content.id, (content, Some(*root)))
                    && prior != Some(*root)
                {
                    return Err(format!("conflicting toolchain bindings for {}", content.id));
                }
            }
        }
        for (id, (content, root)) in supplied {
            if let Some(existing) = request
                .inputs
                .packages
                .iter()
                .find(|p| p.package == id.compiler_id())
            {
                if root.is_some()
                    && existing.namespace.as_ref().and_then(|ns| ns.root)
                        == root.map(|r| ContentHash(r.0))
                {
                    continue;
                }
                return Err(format!("conflicting toolchain binding for {id}"));
            }
            request
                .inputs
                .packages
                .push(PackageDir::supplied_dependency(content, root));
        }
        Ok(())
    }
}

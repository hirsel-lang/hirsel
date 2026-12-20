use super::objects::Records;
use super::{Artifact, Image, ImageFile, Images};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::{ObjectKey, ObjectKind};
use hirsel_core_ids::{ContentHash, launch::GrantKind};
use hirsel_core_net::GrantRule;
use hirsel_host_tools::launch::resolver::Ceiling;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex};

const RESOLVED_CACHE_LIMIT: usize = 512;

pub(crate) struct Stores {
    compiler: hirsel_core_ids::CompilerIdentity,
    publication_grace: std::time::Duration,
    records: Arc<Records>,
    code_root: std::path::PathBuf,
    code: CodeStore,
    resolved: Mutex<BTreeMap<[u8; 32], Image>>,
    remembered_descriptions: Mutex<BTreeMap<[u8; 32], ContentHash>>,
    #[cfg(test)]
    resolve_loads: std::sync::atomic::AtomicUsize,
}

impl Stores {
    pub fn open(
        compiler: hirsel_core_ids::CompilerIdentity,
        state: &Path,
        publication_grace: std::time::Duration,
    ) -> io::Result<Self> {
        let objects = state.join("objects");
        std::fs::create_dir_all(&objects)?;
        Ok(Self {
            compiler,
            publication_grace,
            records: Arc::new(Records::open(&objects)?),
            code_root: state.join("code"),
            code: CodeStore::new(state.join("code")),
            resolved: Mutex::new(BTreeMap::new()),
            remembered_descriptions: Mutex::new(BTreeMap::new()),
            #[cfg(test)]
            resolve_loads: std::sync::atomic::AtomicUsize::new(0),
        })
    }

    pub fn records(&self) -> Arc<Records> {
        self.records.clone()
    }

    fn image(&self, record: hirsel_code_admission::AssemblyRecord) -> Result<Image, String> {
        #[cfg(test)]
        self.resolve_loads
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let recipe = record
            .read_recipe(&self.code)
            .map_err(|e| format!("recipe: {e}"))?;
        super::runtime_release::late_load(
            &recipe,
            Some((self.compiler.reviewed_x86_closure(), record.link_closure)),
        )?;
        if record.packed {
            let module = self
                .records
                .open_module_named(record.identity, record.digest)
                .map_err(|e| format!("module: {e}"))?;
            let root = hirsel_core_ir::release_recipe::ObjectRef {
                hash: record.recipe,
                len: record.recipe_len,
            };
            let services = super::pack_host::admitted::packed_serving(
                &self.code_root,
                root,
                record.decoded_bytes,
                |s| crate::launch_config::services(&s.admit()?.plan),
            )
            .map_err(|error| format!("packed launch config: {error}"))?;
            return Ok(Image {
                sealed: super::sealed::Entry::packed_recipe(&recipe.launch.grants)
                    .map_err(|e| e.to_string())?,
                services,
                artifact: Artifact::Packed(super::PackedRelease {
                    code: self.code_root.clone(),
                    root: hirsel_core_ir::release_recipe::ObjectRef {
                        hash: record.recipe,
                        len: record.recipe_len,
                    },
                    decoded_bytes: record.decoded_bytes,
                    module,
                }),
                digest: record.digest.0,
                assembly: record.identity.0,
                recipe: (record.recipe.0 != [0; 32]).then_some(record.recipe.0),
                n_place: recipe.launch.n_place,
                place: true,
                recording: false,
                prefix: Vec::new(),
                edge: None,
                env: None,
            });
        }
        let verified = self
            .records
            .open_image(record.digest)
            .map_err(|e| format!("image: {e}"))?;
        let place = hirsel_host_tools::launch::is_place(&verified);
        let declared = hirsel_host_tools::launch::read_services(&verified)
            .map_err(|error| format!("image launch config: {error}"))?;
        Ok(Image {
            sealed: super::sealed::Entry::check_recipe(&recipe.launch.grants)
                .map_err(|e| e.to_string())?,
            services: hirsel_host_tools::launch::Services {
                resolver: resolver_ceiling(&recipe),
                ..declared
            },
            artifact: Artifact::Executable {
                path: self.records.image_path(record.digest),
                file: ImageFile::Verified(verified),
            },
            digest: record.digest.0,
            assembly: record.identity.0,
            recipe: (record.recipe.0 != [0; 32]).then_some(record.recipe.0),
            n_place: recipe.launch.n_place,
            place,
            recording: record.recording,
            prefix: hirsel_code_admission::exec_launch::arguments(&recipe).collect(),
            edge: None,
            env: env_grant(&recipe),
        })
    }
    fn cached_image(&self, assembly: [u8; 32]) -> Option<Image> {
        self.resolved
            .lock()
            .unwrap()
            .get(&assembly)
            .and_then(Image::copy)
    }

    fn cache_image(&self, assembly: [u8; 32], image: &Image) {
        if matches!(image.artifact, Artifact::Executable { .. }) && !image.sealed.is_empty() {
            return;
        }
        if let Some(copy) = image.copy() {
            let mut resolved = self.resolved.lock().unwrap();
            if resolved.len() >= RESOLVED_CACHE_LIMIT && !resolved.contains_key(&assembly) {
                resolved.clear();
            }
            resolved.insert(assembly, copy);
        }
    }
}

impl Images for Stores {
    fn remember_description(
        &self,
        assembly: [u8; 32],
        ready: &super::session::PlaceReady,
    ) -> io::Result<()> {
        let describe_hash =
            ContentHash::of_parts("hirsel.describe.v1", [ready.describe.as_slice()]);
        if self
            .remembered_descriptions
            .lock()
            .unwrap()
            .get(&assembly)
            .is_some_and(|known| *known == describe_hash)
        {
            return Ok(());
        }
        let record = self.records.assembly(ContentHash(assembly))?;
        self.records.put_description(&record, &ready.describe)?;
        let mut remembered = self.remembered_descriptions.lock().unwrap();
        if remembered.len() >= RESOLVED_CACHE_LIMIT && !remembered.contains_key(&assembly) {
            remembered.clear();
        }
        remembered.insert(assembly, describe_hash);
        Ok(())
    }

    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String> {
        if let Some(cached) = self.cached_image(assembly) {
            return Ok(cached);
        }
        let record = self
            .records
            .assembly(ContentHash(assembly))
            .map_err(|e| format!("assembly record: {e}"))?;
        let image = self.image(record)?;
        self.cache_image(assembly, &image);
        Ok(image)
    }

    fn for_image(&self, digest: [u8; 32]) -> Result<Image, String> {
        let record = self
            .records
            .for_image(ContentHash(digest))
            .map_err(|e| format!("assembly record: {e}"))?;
        let assembly = record.identity.0;
        if let Some(cached) = self.cached_image(assembly) {
            return Ok(cached);
        }
        let image = self.image(record)?;
        self.cache_image(assembly, &image);
        Ok(image)
    }

    fn collect(
        &self,
        keep: &BTreeSet<[u8; 32]>,
        reserved: &dyn Fn(ObjectKey) -> bool,
        checkpoint: &mut dyn FnMut(),
    ) -> io::Result<u64> {
        let mut assemblies = BTreeSet::new();
        let mut images = BTreeSet::new();
        let mut code = BTreeSet::new();
        for &root in keep {
            checkpoint();
            let record = match self.records.assembly(ContentHash(root)) {
                Ok(record) => record,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            assemblies.insert(record.identity);
            if !record.packed {
                images.insert(record.digest);
            }
            // A kept record whose recipe cannot be read stops the collection: what it
            // lists is unknown, so no code object may go.
            let recipe = record.read_recipe(&self.code)?;
            code.insert(key_of(ObjectKind::Recipe, record.recipe));
            code.extend(
                super::code_job::members(&recipe)
                    .into_iter()
                    .map(|(kind, object)| key_of(kind, object.hash)),
            );
        }
        self.resolved
            .lock()
            .unwrap()
            .retain(|assembly, _| assemblies.contains(&ContentHash(*assembly)));
        self.remembered_descriptions
            .lock()
            .unwrap()
            .retain(|assembly, _| assemblies.contains(&ContentHash(*assembly)));
        let removed = self.records.collect(&assemblies, &images, checkpoint)?;
        let code_removed = self.code.collect(
            |kind, hash| {
                checkpoint();
                let object = key_of(kind, hash);
                code.contains(&object) || reserved(object)
            },
            self.publication_grace,
        )?;
        Ok(removed + code_removed)
    }
}

fn key_of(kind: ObjectKind, hash: ContentHash) -> ObjectKey {
    ObjectKey { kind, hash }
}

fn env_grant(
    recipe: &hirsel_core_ir::release_recipe::Recipe,
) -> Option<hirsel_core_net::EnvPatterns> {
    use hirsel_core_ids::launch::GrantKind;
    match recipe
        .launch
        .grants
        .iter()
        .find(|grant| grant.kind == GrantKind::Env)?
        .values
        .as_slice()
    {
        [patterns] => hirsel_core_net::EnvPatterns::parse(patterns),
        _ => None,
    }
}

/// The resolver ceiling a recipe's Net and Cred grants give its image.
fn resolver_ceiling(recipe: &hirsel_core_ir::release_recipe::Recipe) -> Ceiling {
    let mut ceiling = Ceiling::default();
    for grant in &recipe.launch.grants {
        match grant.kind {
            GrantKind::Net => {
                for text in &grant.values {
                    if let Ok(GrantRule::Resolve(rule)) = GrantRule::parse(text) {
                        ceiling.resolve(rule.pattern_text());
                    }
                }
            }
            GrantKind::Cred => {
                if let [source, _] = grant.values.as_slice() {
                    ceiling.credential(source);
                }
            }
            _ => {}
        }
    }
    ceiling
}

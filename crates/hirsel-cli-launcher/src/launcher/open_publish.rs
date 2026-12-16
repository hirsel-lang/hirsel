use super::super::session::{Reader, Wire, Writer};
use super::{Failure, PublishLimits, RuntimeRelease, Source};
use hirsel_core_driver::native::recipe_grants::EntryBinding;
use hirsel_core_ids::launch::GrantKind;
use std::sync::atomic::AtomicBool;
use std::time::Instant;
use std::{io, path::Path};

#[derive(Clone, Copy)]
pub(in crate::launcher) struct TreeLimits {
    content: u64,
    encoded: u64,
}

impl From<crate::launch_settings::HostPolicy> for TreeLimits {
    fn from(policy: crate::launch_settings::HostPolicy) -> Self {
        Self {
            content: policy.source_bytes,
            encoded: policy.source_bytes + policy.manifest_bytes,
        }
    }
}

impl TreeLimits {
    pub(in crate::launcher) fn admitted() -> Self {
        let frame = super::protocol::MAX_FRAME as u64;
        Self {
            content: frame,
            encoded: frame,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tree {
    pub package: String,
    pub grants: Vec<String>,
    pub dirs: Vec<String>,
    pub files: Vec<(String, Vec<u8>)>,
    pub(crate) required_entries: Vec<(u32, Vec<u8>)>,
}

impl Tree {
    pub(super) fn source_package(&self) -> Option<hirsel_pkg::package_manifest::Package> {
        let package = Path::new(&self.package);
        let manifest = package
            .strip_prefix(".")
            .unwrap_or(package)
            .join(hirsel_pkg::package_dir::MANIFEST);
        self.files
            .iter()
            .find(|(name, _)| Path::new(name) == manifest)
            .and_then(|(_, bytes)| {
                hirsel_pkg::package_manifest::Manifest::parse(bytes, &manifest).ok()
            })
            .and_then(|manifest| manifest.package)
    }

    fn header(&self, w: &mut Writer) {
        w.bytes(self.package.as_bytes());
        w.strings(&self.grants);
        w.strings(&self.dirs);
    }

    fn entries(&self, w: &mut Writer) {
        w.len(self.required_entries.len());
        for (kind, key) in &self.required_entries {
            w.u32(*kind);
            w.bytes(key);
        }
    }

    pub fn manifest(&self) -> Vec<u8> {
        use sha2::Digest as _;
        let mut w = Writer::default();
        self.header(&mut w);
        self.entries(&mut w);
        w.len(self.files.len());
        for (path, bytes) in &self.files {
            w.bytes(path.as_bytes());
            w.bytes(&sha2::Sha256::digest(bytes));
            w.u64(bytes.len() as u64);
        }
        w.0
    }
}

impl Wire for Tree {
    fn put(&self, w: &mut Writer) {
        self.header(w);
        w.len(self.files.len());
        for (path, bytes) in &self.files {
            w.bytes(path.as_bytes());
            w.bytes(bytes);
        }
        self.entries(w);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let package = r.string()?;
        let grants = r.strings()?;
        let dirs = r.strings()?;
        let files = (0..r.count(8)?)
            .map(|_| Ok((r.string()?, r.bytes()?)))
            .collect::<io::Result<_>>()?;
        let required_entries = (0..r.count(8)?)
            .map(|_| Ok((r.u32()?, r.bytes()?)))
            .collect::<io::Result<_>>()?;
        Ok(Self {
            package,
            grants,
            dirs,
            files,
            required_entries,
        })
    }
}

fn validate(input: Writer) -> Result<(), Failure> {
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.source-tree.v1",
        include_bytes!(concat!("../../source-tree.", "ir")),
        include_bytes!(concat!("../../source-tree.", "digest")),
        input.0,
    )
    .map_err(Failure::Invalid)?;
    match reply.as_slice() {
        [0] => Ok(()),
        _ => Err(Failure::Invalid(
            String::from_utf8_lossy(&reply).into_owned(),
        )),
    }
}

pub(in crate::launcher) fn lock_roots_allowed(
    tree: &Tree,
    packages: &[[u8; 32]],
) -> Result<(), Failure> {
    use hirsel_pkg::package_lock::{FROZEN_FLAG, pinned_roots};
    let Some((_, lock)) = tree.files.iter().find(|(path, _)| path == "hirsel.lock") else {
        return Ok(());
    };
    let mut input = Writer(vec![2]);
    input.bytes(FROZEN_FLAG.as_bytes());
    input.len(packages.len());
    input.0.extend_from_slice(packages.as_flattened());
    for (id, root, source) in pinned_roots(lock).map_err(Failure::Invalid)? {
        input.0.extend_from_slice(&root.0);
        input.bytes(format!("{id} {root}").as_bytes());
        input.bytes(source.as_bytes());
    }
    validate(input)
}

fn tree(bytes: &[u8], limits: TreeLimits, hub: bool) -> Result<Tree, Failure> {
    if bytes.len() as u64 > limits.encoded {
        return Err(Failure::Invalid("source tree: over its byte limit".into()));
    }
    let mut input = Writer(Vec::with_capacity(9 + bytes.len()));
    input.bool(hub);
    input.u64(limits.content);
    input.0.extend_from_slice(bytes);
    validate(input)?;
    Tree::decode(bytes).map_err(|_| Failure::Invalid("source tree: malformed".into()))
}

pub(super) struct Hub<'a> {
    pub(super) evidence: hirsel_pkg::root_evidence::RootEvidence,
    pub(super) image_bytes: u64,
    pub(super) limits: PublishLimits,
    pub(super) cancel: &'a AtomicBool,
    pub(super) deadline: Instant,
}

pub(in crate::launcher) type Image = (u64, u64, Vec<u8>);

impl Hub<'_> {
    pub(super) fn check(
        release: &RuntimeRelease,
        bindings: &[EntryBinding],
    ) -> Result<(), Failure> {
        use hirsel_core_ir::release_recipe::{Role, Serve};
        if !matches!(
            release.recipe().serve().map(|export| &export.role),
            Some(Role::Serve(Serve::Place(_)))
        ) {
            return Err(Failure::Denied(
                "a published template must serve a Place".into(),
            ));
        }
        if let Some(binding) = bindings
            .iter()
            .find(|binding| binding.kind == GrantKind::Places && binding.values.len() != 1)
        {
            return Err(Failure::Denied(format!(
                "the template declares Places parameter `{}`",
                binding.param
            )));
        }
        Ok(())
    }
}

pub(in crate::launcher) fn source(
    bytes: &[u8],
    gated: bool,
    hub: Option<super::HubSource>,
    limits: TreeLimits,
) -> Result<Source, Failure> {
    use sha2::Digest as _;
    let tree = tree(bytes, limits, hub.is_some())?;
    let digest = gated.then(|| sha2::Sha256::digest(tree.manifest()).into());
    Ok(Source::Tree(tree, digest, hub))
}

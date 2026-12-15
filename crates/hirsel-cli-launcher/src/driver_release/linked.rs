//! The image facts of one linked driver image, derived from its verified
//! module (DRV-4 "Before invocation").
//!
//! [`image_inventory`] reads every function an image exposes from the PROG-9
//! descriptors its module carries: the identity bytes, the revision and the
//! text offset of the entry whose code the descriptor names. Addresses are
//! offsets into the image's own text, so they compare only inside that image.
//! Nothing here reads the release being admitted: the admission compares the
//! two afterwards.
//!
//! The module format records no export keys, reachability digests or provider
//! imports, so the roots an image serves arrive beside it as [`ServedRoots`],
//! and the pool is the loader's choice.

use hirsel_core_ids::ContentHash;
use hirsel_core_layout::driver_abi::inventory::{
    FunctionIdentity, ProjectionDigest, ProviderImport,
};
use hirsel_mod::{Kind, Malformed, Module};
use hirsel_rt_host::driver_host::{ImageFunction, ImageInventory};
use std::collections::BTreeMap;

/// The roots one linked image serves: Host export keys, the reachability
/// digest of each and the provider imports the image links.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServedRoots {
    pub roots: Vec<String>,
    pub projections: Vec<ProjectionDigest>,
    pub imports: Vec<ProviderImport>,
}

/// Why a linked image yields no image facts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImageRefusal {
    /// The bytes are not the module the release delivered.
    Digest,
    Malformed(Malformed),
    /// The module was linked against another runtime ABI.
    Abi,
    /// A descriptor's code word does not name its entry's code.
    Descriptor(Vec<u8>),
    /// Two entries carry one identity with different revisions or code.
    Ambiguous(Vec<u8>),
}

/// The verified facts of the linked image `bytes`, whose module digest the
/// delivery records as `digest`. Only entries a guest may bind (callables and
/// image-local callables) with a revisioned descriptor are functions.
pub fn image_inventory(
    bytes: &[u8],
    digest: ContentHash,
    served: ServedRoots,
    pool: u64,
) -> Result<ImageInventory, ImageRefusal> {
    if hirsel_mod::digest(bytes) != digest {
        return Err(ImageRefusal::Digest);
    }
    let module = Module::parse(bytes).map_err(ImageRefusal::Malformed)?;
    if module.header.abi != hirsel_mod::abi() {
        return Err(ImageRefusal::Abi);
    }
    let code_words: BTreeMap<u32, i64> = module
        .data_fixups()
        .filter(|fixup| fixup.kind == Kind::Rel64Text)
        .map(|fixup| (fixup.site, fixup.addend))
        .collect();
    let mut functions = BTreeMap::<Vec<u8>, ImageFunction>::new();
    for entry in module.entry_records().filter(|e| e.role.bindable()) {
        let Some(descriptor) = module.descriptor(&entry).map_err(ImageRefusal::Malformed)? else {
            continue;
        };
        let Some(revision) = descriptor.revision else {
            continue;
        };
        let identity = descriptor.identity.to_vec();
        if code_words.get(&entry.descriptor) != Some(&i64::from(entry.text)) {
            return Err(ImageRefusal::Descriptor(identity));
        }
        let function = ImageFunction {
            function: FunctionIdentity {
                identity: identity.clone(),
                revision: *revision,
            },
            address: u64::from(entry.text),
        };
        if let Some(seen) = functions.insert(identity.clone(), function.clone())
            && seen != function
        {
            return Err(ImageRefusal::Ambiguous(identity));
        }
    }
    Ok(ImageInventory {
        code: 0..module.text().len() as u64,
        functions: functions.into_values().collect(),
        roots: served.roots,
        projections: served.projections,
        imports: served.imports,
        pool,
    })
}

//! FFI-10 and FFI-11: a contained module is admitted by its pin and its shape
//! before anything is compiled or linked.
use crate::code_admission::AdmissionError;
use hirsel_code_admission::contained::{admit_checked, supported_target};
use hirsel_code_admission_host::contained::precompile;
use hirsel_core_ids::{ContentHash, Sha256Digest};
use hirsel_core_ir::release_recipe::ForeignLeaf;
use hirsel_core_layout::Target;
use hirsel_core_resolve::ForeignArchiveCapture;
use std::io::{Read, Seek, SeekFrom};

/// A build's link inputs: its runtime, link recipe and part cache.
pub(crate) type Link<'a> = (
    &'a std::path::Path,
    ContentHash,
    &'a crate::tool_inputs::LinkRecipe,
    &'a PartCache,
);

/// FFI-15 Caching: the build user's own part cache, and the compiler and
/// toolchain image identities (`k` and `i`) its keys hold, with the
/// contained runtime archive the compiled module runs on.
pub(crate) struct PartCache {
    pub(crate) store: crate::store::Store,
    pub(crate) image: [ContentHash; 2],
    contained: Option<ContentHash>,
}

impl PartCache {
    pub(crate) fn new(
        options: &crate::native::NativeOptions,
        toolchain: &crate::tool_inputs::Toolchain,
    ) -> std::io::Result<Self> {
        let store = crate::store::Store::cas(&options.cas)?;
        Ok(Self {
            store,
            image: [options.compiler.0, toolchain.image],
            contained: match toolchain.contained {
                crate::native::RuntimeSlots::Split(content) => content,
                crate::native::RuntimeSlots::Supplied => Some(toolchain.runtime),
            },
        })
    }

    fn key(&self, pin: Sha256Digest, target: Target, binding: ContentHash) -> ContentHash {
        let [compiler, image] = &self.image;
        let contained = self
            .contained
            .as_ref()
            .map_or(&[][..], |digest| &digest.0[..]);
        let parts = [
            &pin.0[..],
            target.triple().as_bytes(),
            &compiler.0,
            &image.0,
            contained,
            &binding.0,
        ];
        ContentHash::of_parts("hirsel.contained-object.v3", parts)
    }
}

/// Admit a reached contained module (FFI-11) in its sealed copy, then
/// precompile those sealed bytes, which are all the compiler is given, for
/// `target` (FFI-15). The artifact is the image's one copy of its code.
pub(crate) fn compile_module(
    leaf: &ForeignLeaf,
    row: &ForeignArchiveCapture,
    target: &str,
    cache: Option<&PartCache>,
) -> Result<Vec<u8>, AdmissionError> {
    let bytes = sealed_bytes(row)?;
    compile_bytes(leaf, row.pin, &row.path, &bytes, target, cache)
}

/// Check a test's captured module before the runner looks for a stored pass.
pub fn validate_module(
    leaf: &ForeignLeaf,
    module: &ForeignArchiveCapture,
    target: &str,
) -> Result<(), AdmissionError> {
    let bytes = sealed_bytes(module)?;
    admit_checked(leaf, module.pin.0, &module.path, &bytes)?;
    supported_target(target)?;
    Ok(())
}

/// Admit and precompile a contained module's bytes, as a recipe's admission
/// loads them from the code store, for `target`. `path` names the module
/// in refusals. The module is admitted on every build; only its artifact
/// comes from `cache` when given (FFI-15 Caching).
pub(crate) fn compile_bytes(
    leaf: &ForeignLeaf,
    pin: Sha256Digest,
    path: &str,
    bytes: &[u8],
    target: &str,
    cache: Option<&PartCache>,
) -> Result<Vec<u8>, AdmissionError> {
    let checked = admit_checked(leaf, pin.0, path, bytes)?;
    let target = supported_target(target)?;
    let key = cache.map(|cache| {
        (
            cache,
            cache.key(
                pin,
                target,
                leaf.imports()
                    .expect("checked contained table")
                    .digest(&leaf.symbols),
            ),
        )
    });
    if let Some((cache, key)) = key
        && let Some(artifact) = cache.store.get(key)?
    {
        return Ok(artifact);
    }
    let artifact =
        hirsel_rt_kernel::fiber::with_chained_fault_installer(|| precompile(target, &checked))
            .map_err(|err| {
            AdmissionError::Refused(format!(
                "FFI-15: fault handler check failed: {}",
                hirsel_rt_kernel::run_stop::Stop::from(err).name()
            ))
        })??;
    if let Some((cache, key)) = key {
        cache.store.put_keyed(key, &artifact)?;
    }
    Ok(artifact)
}

fn sealed_bytes(row: &ForeignArchiveCapture) -> Result<Vec<u8>, AdmissionError> {
    let mut sealed = crate::foreign_archive::seal(&row.bytes).map_err(|_| {
        AdmissionError::Refused("FFI-11: this host cannot seal staged modules".into())
    })?;
    let file = sealed.file_mut();
    file.seek(SeekFrom::Start(0))?;
    let mut bytes = Vec::with_capacity(row.bytes.len());
    file.read_to_end(&mut bytes)?;
    Ok(bytes)
}

#[cfg(feature = "native-test-fixtures")]
pub fn compile_fixture(
    leaf: &ForeignLeaf,
    row: &ForeignArchiveCapture,
    target: &str,
) -> Result<Vec<u8>, AdmissionError> {
    compile_module(leaf, row, target, None)
}

#[test]
fn contained_artifacts_do_not_cross_host_bindings() {
    use hirsel_core_ids::DefPath;
    use hirsel_core_ir::{
        Identity,
        release_recipe::{
            ContainedImport, ContainedImports, ForeignCode, MemberBinding, ObjectRef,
        },
    };
    use sha2::{Digest, Sha256};
    let bytes = b"\0asm\x01\0\0\0\x01\x04\x01\x60\0\0\x02\x07\x01\x01m\x01f\0\0\x05\x03\x01\0\x01\x07\x0a\x01\x06memory\x02\0";
    let pin = Sha256Digest(Sha256::digest(bytes).into());
    let leaf = |revision| ForeignLeaf {
        module: DefPath::from_full("fixture@1/guest").unwrap(),
        symbols: String::new(),
        functions: vec![],
        code: ForeignCode::Wasm {
            module: ObjectRef {
                hash: ContentHash(pin.0),
                len: bytes.len() as u64,
            },
            imports: ContainedImports {
                rows: vec![ContainedImport {
                    namespace: "m".into(),
                    field: "f".into(),
                    params: vec![],
                    result: None,
                    requesting: false,
                    target: MemberBinding {
                        identity: Identity::plain(DefPath::from_full("fixture@1/host/f").unwrap()),
                        address: ContentHash([revision; 32]),
                    },
                }],
                ..Default::default()
            },
        },
    };
    let dir = tempfile::tempdir().unwrap();
    let cache = PartCache {
        store: crate::store::Store::cas(dir.path()).unwrap(),
        image: [ContentHash([3; 32]), ContentHash([4; 32])],
        contained: Some(ContentHash([5; 32])),
    };
    let target = Target::X86_64Linux;
    let compile =
        |leaf| compile_bytes(leaf, pin, "test.wasm", bytes, target.triple(), Some(&cache)).unwrap();
    let (a, b) = (leaf(1), leaf(2));
    let key =
        |leaf: &ForeignLeaf| cache.key(pin, target, leaf.imports().unwrap().digest(&leaf.symbols));
    let mut c = leaf(1);
    c.symbols = "other_".into();
    assert_ne!(key(&a), key(&b));
    assert_ne!(key(&a), key(&c));
    let first = compile(&a);
    assert_eq!(cache.store.get(key(&a)).unwrap().as_ref(), Some(&first));
    assert!(cache.store.get(key(&b)).unwrap().is_none());
    assert!(cache.store.get(key(&c)).unwrap().is_none());
    let second = compile(&b);
    assert_eq!(cache.store.get(key(&b)).unwrap(), Some(second));
    assert_eq!(compile(&a), first);
}

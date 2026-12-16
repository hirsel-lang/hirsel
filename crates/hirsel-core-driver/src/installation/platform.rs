//! Development native code for a checked package closure, built for the one
//! target the installation ships for. The installation selects the signed index and key.
//! Each read checks the bytes against that index. Release builds take their
//! library code from the image's prebuilt release std instead.
use super::{Flavour, Installed, Meter};
use crate::native::{Link, NativeOptions};
use crate::prelude::*;
use crate::{CheckProduct, CheckRequest, CorpusManifest, Driver, LibraryInput, Store};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_pkg::installed::registration::PlatformSelection;
use hirsel_store::{hpack, kind};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Clone)]
pub struct PlatformPack {
    pub(crate) root: ContentHash,
    file: Arc<hpack::SignedFile>,
    dev: ContentHash,
}

fn scope(
    compiler: CompilerIdentity,
    target: &str,
    image: ContentHash,
    engine: &[u8],
) -> ContentHash {
    ContentHash::of_parts(
        "hirsel.fixed-library.v1",
        [&compiler.0.0[..], target.as_bytes(), &image.0, engine],
    )
}

impl PlatformPack {
    pub(crate) fn dev_store(&self, cache: Store) -> Store {
        cache.over_signed(self.file.clone(), self.dev)
    }

    pub fn open(
        path: &Path,
        compiler: CompilerIdentity,
        target: &str,
        selection: &PlatformSelection,
    ) -> io::Result<Self> {
        let file = hpack::SignedFile::open(
            hpack::open(path)?,
            &[hpack::Verifier::Ed25519(&selection.public)],
            selection.index_bytes,
            &selection.root.0,
        )?;
        let dev = scope(compiler, target, selection.image, b"dev");
        if file.get(kind::SELECTION, &dev.0, &dev.0)?.as_deref() != Some(&dev.0[..]) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "platform pack target or compiler differs",
            ));
        }
        Ok(Self {
            root: selection.root,
            file: Arc::new(file),
            dev,
        })
    }

    /// Build in private stores, then publish the complete container atomically.
    pub fn publish(
        directory: &Path,
        checked: &CheckProduct,
        options: &NativeOptions,
        signer: &Ed25519KeyPair,
    ) -> io::Result<PlatformSelection> {
        let public = signer
            .public_key()
            .as_ref()
            .try_into()
            .expect("Ed25519 public key");
        Self::produce(directory, checked, options, public, &|message| {
            Ok(signer.sign(message).as_ref().to_vec())
        })
    }

    fn produce(
        directory: &Path,
        checked: &CheckProduct,
        options: &NativeOptions,
        public: [u8; 32],
        sign: &dyn Fn(&[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<PlatformSelection> {
        let image = checked
            .image
            .as_ref()
            .ok_or_else(|| io::Error::other("platform pack requires a checked image"))?;
        std::fs::create_dir_all(directory)?;
        let scratch = tempfile::tempdir_in(directory)?;
        let dev = Store::cas_artifact(&scratch.path().join("dev"))?;
        let roots = checked
            .fixed_library_roots(|id| {
                id.version == "1"
                    && matches!(
                        id.name.as_str(),
                        "core" | "std" | "store" | "runner" | "platform" | "hirsel.ai/auth"
                    )
            })
            .map_err(io::Error::other)?;
        let mut instances = 0;
        // Development objects are individually keyed. Release decoded IR and
        // source maps between batches even for large platform modules.
        for batch in roots.chunks(64) {
            let product = checked.prebuild_batch(image);
            let (built, _) = product
                .prepare_fixed_library(image, options, &dev, batch.to_vec())
                .map_err(io::Error::other)?;
            instances += built.instances;
            dev.commit()?;
        }
        if instances == 0 {
            return Err(io::Error::other(
                "platform pack has no fixed library functions",
            ));
        }
        let image = image.content()?;
        let origin = scope(options.compiler, &options.target, image, b"dev").0;
        let mut entries = vec![hpack::Put {
            kind: kind::SELECTION,
            name: origin,
            origin,
            revision: None,
            bytes: hirsel_store::Entry::Pending(origin.as_slice().into()),
        }];
        for kind in [kind::RECORD, kind::BLOB] {
            for key in dev.keys(kind)? {
                let bytes = dev
                    .entry(kind, key)?
                    .ok_or_else(|| io::Error::other("missing compiled package entry"))?;
                entries.push(hpack::Put {
                    kind,
                    name: key.0,
                    origin,
                    revision: None,
                    bytes,
                });
            }
        }
        let mut staged = tempfile::NamedTempFile::new_in(directory)?;
        let detached = OnceCell::new();
        let signature = |message: &[u8]| {
            let bytes = sign(message)?;
            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, public)
                .verify(message, &bytes)
                .map_err(|_| {
                    io::Error::other("platform signature does not verify the rebuilt index")
                })?;
            detached
                .set(bytes.clone())
                .map_err(|_| io::Error::other("duplicate platform signature"))?;
            Ok(bytes)
        };
        let cosign = hpack::Cosign {
            key: hpack::Verifier::Ed25519(&public),
            sign: &signature,
        };
        hpack::write_sealed(
            staged.as_file_mut(),
            hpack::Seal::Signed(&[cosign]),
            entries,
        )?;
        let (index_bytes, root) = hpack::SignedFile::selection(staged.as_file())?;
        let root = ContentHash(root);
        let selection = PlatformSelection {
            image,
            public,
            root,
            index_bytes,
            signature: detached.into_inner().expect("writer sealed the pack"),
        };
        hirsel_durable_publish::durable_publish(staged.path(), &Self::path(directory, &selection))?;
        Ok(selection)
    }
    pub fn path(directory: &Path, selection: &PlatformSelection) -> PathBuf {
        directory.join(format!(
            "{}-{}.hpack",
            ContentHash(selection.public),
            selection.root
        ))
    }
}

impl Installed {
    pub fn platform_pack(
        &self,
        compiler: CompilerIdentity,
        target: &str,
    ) -> io::Result<Option<PlatformPack>> {
        self.registration
            .platform
            .get(target)
            .map(|selection| {
                PlatformPack::open(
                    &PlatformPack::path(&self.cache().join("platform"), selection),
                    compiler,
                    target,
                    selection,
                )
            })
            .transpose()
    }

    /// Pack `target`, the one target the installation's archive ships for.
    /// Any other target's build compiles the closure itself.
    pub fn publish_platform(
        compiler: CompilerIdentity,
        root: &Path,
        inputs: &Path,
        target: &str,
        signer: &Ed25519KeyPair,
    ) -> io::Result<()> {
        Self::produce_platform(compiler, root, inputs, target, |dir, checked, options| {
            PlatformPack::publish(dir, checked, options, signer)
        })
    }

    pub fn reproduce_platform(
        compiler: CompilerIdentity,
        root: &Path,
        inputs: &Path,
        target: &str,
        seals: &Path,
    ) -> io::Result<()> {
        let selections: BTreeMap<String, PlatformSelection> =
            serde_json::from_slice(&std::fs::read(seals)?).map_err(io::Error::other)?;
        Self::produce_platform(compiler, root, inputs, target, |dir, checked, options| {
            let published = selections.get(&options.target).ok_or_else(|| {
                io::Error::other("missing published platform signature for target")
            })?;
            PlatformPack::produce(dir, checked, options, published.public, &|_| {
                Ok(published.signature.clone())
            })
        })
    }

    fn produce_platform(
        compiler: CompilerIdentity,
        root: &Path,
        inputs: &Path,
        target: &str,
        publish: impl Fn(&Path, &CheckProduct, &NativeOptions) -> io::Result<PlatformSelection>,
    ) -> io::Result<()> {
        let _lock = super::profiles::lock(root)?;
        let mut installed = Self::at(root)?
            .ok_or_else(|| io::Error::other("platform pack requires an installed toolchain"))?;
        let scratch = tempfile::tempdir()?;
        let cache = installed.cache();
        use hirsel_pkg::{package_lock::Mode, package_workspace::Workspace};
        use hirsel_pkg_registry::{
            package_lock::Lock, package_resolve::Resolution, package_sources::PackageSources,
        };
        let workspace = Workspace::discover(inputs)
            .map_err(|error| io::Error::other(error.to_string()))?
            .ok_or_else(|| io::Error::other("missing platform pack dependency manifest"))?;
        let member = workspace
            .member
            .clone()
            .ok_or_else(|| io::Error::other("platform pack inputs must select a package"))?;
        let store =
            PackageSources::with_transport(Some(inputs.join("vendor")), Mode::FROZEN.transport())
                .map_err(io::Error::other)?
                .with_temporary_cache(scratch.path().join("packages"));
        let resolved = Resolution::resolve(workspace, store, true)
            .map_err(|error| io::Error::other(error.to_string()))?;
        Lock::compare(&resolved, Mode::FROZEN).map_err(io::Error::other)?;
        let app = resolved.package_dir(&member, false, || {
            Ok(Some(hirsel_pkg::installed::InstalledPackages(
                cache.clone(),
            )))
        })?;
        let mut meter = Meter::new(false);
        let image =
            installed.package_image(compiler, scratch.path(), app.dependencies, &mut meter)?;
        let request = CheckRequest {
            manifest: None,
            inputs: CorpusManifest {
                core: image.directory()?.inputs.core.clone(),
                packages: Vec::new(),
            },
            store: scratch.path().join("request"),
            library: LibraryInput::Image(image),
            entry: None,
        };
        let product = Driver::new(compiler).check(request, &mut meter)?;
        if !product.accepted() {
            return Err(io::Error::other(format!(
                "platform library check refused: {:?} {:?}",
                product.diagnostics, product.incomplete
            )));
        }
        let runtime = installed.runtime(target, Flavour::PLAIN).ok_or_else(|| {
            io::Error::other("platform pack requires the target's executable runtime")
        })?;
        let options = NativeOptions::development(
            compiler,
            target.to_owned(),
            runtime,
            Link::Installed(
                installed
                    .link(target)
                    .ok_or_else(|| io::Error::other("missing platform link recipe"))?,
            ),
            scratch.path().join("program"),
            crate::store::collect::user()?,
        );
        let selection = publish(&cache.join("platform"), &product, &options)?;
        installed
            .registration
            .platform
            .insert(target.to_owned(), selection);
        installed.registration.write(root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PackageProduct;
    use hirsel_pkg::package_content::{Content, Id, Library, PackageArchive, Source};
    use hirsel_pkg::package_lock::Mode;
    use hirsel_pkg::package_manifest::name::Version;
    use hirsel_pkg::package_store::PackageStore;
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::package_lock::Lock;
    use hirsel_pkg_registry::package_resolve::Resolution;
    use hirsel_pkg_registry::package_sources::PackageSources;

    #[test]
    fn platform_pack_preserves_vendored_package_check_diagnostic_without_recheck() {
        let dir = tempfile::tempdir().unwrap();
        let prefix = dir.path().join("prefix");
        let inputs = dir.path().join("inputs");
        std::fs::create_dir_all(inputs.join("src")).unwrap();

        let compiler = hirsel_compiler_id::IDENTITY;
        let mut setup_meter = Meter::new(false);
        let std_product =
            PackageProduct::bundled_std(compiler, &prefix.join("core-packages"), &mut setup_meter)
                .unwrap();
        crate::installation::register(&prefix, "std", &std_product.image, [], None).unwrap();

        let content = Content {
            assets: Default::default(),
            comptime: Default::default(),
            id: Id {
                name: "fixture.test/broken".into(),
                major: 1,
            },
            version: Version::parse("1.0.0").unwrap(),
            min_hirsel: hirsel_core_ids::hirsel_version::Core::new(0, 5, 0),
            files: [(
                "src/lib.hirsel".into(),
                Source {
                    module: vec!["lib".into()],
                    bytes: "pub fn answer() -> u64 {\n    // PRIVATE_SOURCE_CONTENT_MARKER\n    unknown_helper()\n}\n"
                        .into(),
                },
            )]
            .into(),
            bindings: Default::default(),
            extension: Default::default(),
            foreign: Default::default(),
            extension: Default::default(),
        };
        let (root, encoded) = content.inventory().unwrap().encode().unwrap();
        let archive = PackageArchive::encode(
            root,
            &[(
                root,
                Library {
                    content,
                    encoded: encoded.clone().into(),
                },
            )]
            .into(),
            None,
        )
        .unwrap();
        std::fs::write(inputs.join("broken.hpkg"), archive).unwrap();
        let vendor = PackageStore::new(Some(inputs.join("vendor"))).unwrap();
        vendor.install_entry(root, &encoded).unwrap();

        std::fs::write(
            inputs.join("hirsel.hcfg"),
            format!(
                "pkg_v1.Package(\n    name: \"fixture.test/app\",\n    version: \"1.0.0\",\n    min_hirsel: \"0.5.0\",\n    charge: ChargeV1,\n    sources: [(\"src/lib.hirsel\", \"lib\")],\n    dependencies: [(\"broken\", Published(package: \"fixture.test/broken\", major: 1, root: \"{root}\", locator: Archive(\"broken.hpkg\"), authority: []))],\n)\n"
            ),
        )
        .unwrap();
        std::fs::write(
            inputs.join("src/lib.hirsel"),
            "pub fn entry() -> u64 { broken.lib.answer() }\n",
        )
        .unwrap();

        let workspace = Workspace::discover(&inputs).unwrap().unwrap();
        let member = workspace.member.clone().unwrap();
        let lock_scratch = tempfile::tempdir().unwrap();
        let store =
            PackageSources::with_transport(Some(inputs.join("vendor")), Mode::FROZEN.transport())
                .unwrap()
                .with_temporary_cache(lock_scratch.path().join("packages"));
        let resolved = Resolution::resolve(workspace, store, true).unwrap();
        Lock::compare(&resolved, Mode::UPDATE)
            .unwrap()
            .commit(&resolved.workspace)
            .unwrap();

        let signer = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        hirsel_meter::trace::begin();
        let error = Installed::publish_platform(
            compiler,
            &prefix,
            &inputs,
            crate::host::HOST_TARGET.triple(),
            &signer,
        )
        .unwrap_err();
        let checks = hirsel_meter::trace::work("driver checks");
        hirsel_meter::trace::finish();
        assert_eq!(
            checks, 1,
            "platform pack must preserve the failure without running a second check"
        );
        let message = error.to_string();

        assert!(
            message.contains("fixture.test/broken@1"),
            "missing package identity in error: {message}"
        );
        assert!(
            message.contains("fixture.test/broken@1/src/lib.hirsel:3:"),
            "missing logical source location in error: {message}"
        );
        assert!(
            message.contains("LANG-"),
            "missing LANG rule code in error: {message}"
        );
        assert!(
            message.contains("unknown_helper"),
            "missing actionable diagnostic reason in error: {message}"
        );
        assert!(
            !message.contains("PRIVATE_SOURCE_CONTENT_MARKER"),
            "error leaked source contents: {message}"
        );
        assert!(
            !message.contains(&prefix.to_string_lossy().into_owned()),
            "error leaked prefix host path: {message}"
        );
        assert!(
            !message.contains(&inputs.to_string_lossy().into_owned()),
            "error leaked inputs host path: {message}"
        );
        assert!(
            !message.contains("an installed toolchain package does not check"),
            "error fell back to generic swallowed message: {message}"
        );

        let installed = Installed::at(&prefix).unwrap().unwrap();
        let app = resolved
            .package_dir(&member, false, || {
                Ok(Some(hirsel_pkg::installed::InstalledPackages(
                    installed.cache(),
                )))
            })
            .unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let mut meter = Meter::new(false);
        hirsel_meter::trace::begin();
        let direct_error = installed
            .package_image(compiler, scratch.path(), app.dependencies, &mut meter)
            .err()
            .expect("broken vendored dependency must fail package_image");
        let direct_checks = hirsel_meter::trace::work("driver checks");
        hirsel_meter::trace::finish();
        assert_eq!(direct_error.to_string(), message);
        assert_eq!(
            direct_checks, 1,
            "package_image must not run a second check pass"
        );
    }
}

//! A package's checked image is a toolchain input, not a user-build computation.
//! The bundled source identity is fixed when Cargo/Buck constructs the toolchain.
use super::*;
use crate::image::ImageInput;
use hirsel_bundled::LibrarySource;
use hirsel_core_ids::ComptimeEnvelope;
use hirsel_core_resolve::ModuleSource;

const STD_COMPTIME: ComptimeEnvelope = ComptimeEnvelope {
    steps: hirsel_bundled::STD_COMPTIME_STEPS,
    bytes: hirsel_bundled::STD_COMPTIME_BYTES,
    activations: hirsel_bundled::STD_COMPTIME_ACTIVATIONS,
    package_steps: hirsel_bundled::STD_COMPTIME_PACKAGE_STEPS,
};

/// The ordinary package-image mechanism accepts core today and core+std unchanged.
/// Explicit source manifests use their content digest; bundled core has a build-time
/// digest and needs no source scan at process startup.
pub struct PackageProduct {
    pub image: Arc<CoreImage>,
    pub rebuilt: bool,
}
impl PackageProduct {
    pub fn bundled_digest() -> ContentHash {
        ContentHash(hirsel_bundled::DIGEST)
    }
    pub fn bundled_manifest(root: &Path) -> PackageManifest {
        Self::manifest(root, "core", hirsel_bundled::SOURCES, vec![])
    }
    pub fn bundled_std_manifest(root: &Path) -> PackageManifest {
        Self::manifest(
            root,
            "std",
            hirsel_bundled::STD_SOURCES,
            vec![package("core")],
        )
    }
    fn manifest(
        root: &Path,
        name: &str,
        sources: &[LibrarySource],
        dependencies: Vec<PackageId>,
    ) -> PackageManifest {
        PackageManifest {
            comptime: if name == "std" {
                STD_COMPTIME
            } else {
                Default::default()
            },
            namespace: None,
            package: package(name),
            dependencies,
            sources: sources
                .iter()
                .map(|&(file, module, text)| ModuleSource {
                    package_path: Some(file.to_owned()),
                    foreign: None,
                    captured: Some(hirsel_core_resolve::CapturedSource {
                        bytes: bytes::Bytes::from_static(text.as_bytes()),
                        name: None,
                        on_disk: false,
                        test: false,
                    }),
                    file: root.join(file),
                    modules: module.split('/').map(str::to_owned).collect(),
                    signatures: true,
                })
                .collect(),
            toolchain: false,
        }
    }
    pub fn bundled_std_digest() -> ContentHash {
        ContentHash(hirsel_bundled::STD_DIGEST)
    }
    /// Selected directory for the compiled toolchain and bundled source identity.
    pub fn cache_directory(
        compiler: hirsel_core_ids::CompilerIdentity,
        root: &Path,
        std: bool,
    ) -> io::Result<PathBuf> {
        cache_path(
            compiler,
            root,
            if std {
                Self::bundled_std_digest()
            } else {
                Self::bundled_digest()
            },
        )
    }
    pub fn bundled(
        compiler: hirsel_core_ids::CompilerIdentity,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Self> {
        Self::bundled_libraries(compiler, root, meter, None)
    }
    pub fn bundled_std(
        compiler: hirsel_core_ids::CompilerIdentity,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Self> {
        Self::bundled_libraries(compiler, root, meter, Some(hirsel_bundled::STD_SOURCES))
    }
    fn bundled_libraries(
        compiler: hirsel_core_ids::CompilerIdentity,
        root: &Path,
        meter: &mut Meter,
        std: Option<&[LibrarySource]>,
    ) -> io::Result<Self> {
        let digest = match std {
            None => Self::bundled_digest(),
            Some(texts) if texts.len() == hirsel_bundled::STD_SOURCES.len() => {
                Self::bundled_std_digest()
            }
            Some(texts) => ContentHash::of_parts(
                "hirsel.bundled-std-selection.v2",
                [
                    &Self::bundled_std_digest().0[..],
                    &encode(&texts.iter().map(|&(file, _, _)| file).collect::<Vec<_>>())?[..],
                ],
            ),
        };
        let directory = cache_path(compiler, root, digest)?;
        // Held from the lookup until the product is written (`collect::pin`).
        let _held = crate::store::collect::pin(&directory)?;
        if let Some(image) = CoreImage::open(compiler, &directory)?
            && image.source_stamp == digest
        {
            meter.finish("package product load");
            return Ok(Self {
                image,
                rebuilt: false,
            });
        }
        meter.finish("package product lookup");
        let mut packages = vec![];
        let mut selected = vec![("core", hirsel_bundled::SOURCES, vec![])];
        if let Some(texts) = std {
            selected.push(("std", texts, vec![package("core")]));
        }
        for (name, texts, dependencies) in selected {
            let sources = directory.join("sources").join(name);
            for &(file, _, text) in texts {
                use std::io::Write;
                let path = sources.join(file);
                let parent = path
                    .parent()
                    .expect("a bundled source has a parent directory");
                std::fs::create_dir_all(parent)?;
                let mut file = tempfile::NamedTempFile::new_in(parent)?;
                file.write_all(text.as_bytes())?;
                #[expect(
                    clippy::disallowed_methods,
                    reason = "a build-cache copy: the product compiles from the captured bytes and reopens without reading it, so a torn copy is trusted by no reader"
                )]
                file.persist(&path)?;
            }
            packages.push(Self::manifest(&sources, name, texts, dependencies));
        }
        let built = Self::produce(
            compiler,
            ImageInput::prepare(
                Self::request(
                    CorpusManifest {
                        core: package("core"),
                        packages,
                    },
                    directory.clone(),
                ),
                true,
            )?,
            meter,
            digest,
        )?;
        crate::store::collect::commit_entry(&directory)?;
        Ok(built)
    }
    /// Source-owned package producers use this explicit identity once per package
    /// revision. The installed consumer passes only the resulting cache key/image.
    pub fn sources(
        compiler: hirsel_core_ids::CompilerIdentity,
        inputs: CorpusManifest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Self> {
        Self::source_request(
            compiler,
            Self::request(inputs, root.to_owned()),
            root,
            meter,
        )
    }
    fn source_request(
        compiler: hirsel_core_ids::CompilerIdentity,
        request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Self> {
        let mut input = ImageInput::prepare(request, false)?;
        let digest = input.digest()?;
        let directory = cache_path(compiler, root, digest)?;
        let _held = crate::store::collect::pin(&directory)?;
        if let Some(image) = CoreImage::open(compiler, &directory)?
            && image.source_stamp == digest
        {
            meter.finish("package product load");
            return Ok(Self {
                image,
                rebuilt: false,
            });
        }
        meter.finish("package product lookup");
        input.set_store(directory.clone());
        let built = Self::produce(compiler, input, meter, digest)?;
        crate::store::collect::commit_entry(&directory)?;
        Ok(built)
    }
    fn request(inputs: CorpusManifest, store: PathBuf) -> CheckRequest {
        CheckRequest {
            manifest: None,
            inputs,
            store,
            library: LibraryInput::Sources,
            entry: None,
        }
    }
    fn produce(
        compiler: hirsel_core_ids::CompilerIdentity,
        input: ImageInput,
        meter: &mut Meter,
        source_stamp: ContentHash,
    ) -> io::Result<Self> {
        let (checked, image) =
            Driver::new(compiler).produce_package(input, meter, false, source_stamp)?;
        let image = image.ok_or_else(|| {
            let error = io::Error::other(format!(
                "package product incomplete: {} refusals, {} gaps; first: {}",
                checked.diagnostics.len(),
                checked.incomplete.len(),
                checked
                    .diagnostics
                    .first()
                    .map(|d| d.message.as_str())
                    .or_else(|| checked.resources.first().map(|r| r.message.as_str()))
                    .or_else(|| checked.incomplete.first().map(|g| g.message.as_str()))
                    .unwrap_or("unavailable")
            ));
            crate::checked::RejectedCheck::with_product(checked, error)
        })?;
        Ok(Self {
            image,
            rebuilt: true,
        })
    }
}
fn cache_path(
    compiler: hirsel_core_ids::CompilerIdentity,
    root: &Path,
    sources: ContentHash,
) -> io::Result<PathBuf> {
    let identity =
        ContentHash::of_parts("hirsel.package-product.v1", [&compiler.0.0[..], &sources.0]);
    Ok(root.join(identity.to_string()))
}
pub enum ProductLibraries {
    Core,
    BundledStd,
    SourceTree,
}

impl Driver {
    pub fn check_with_product(
        &mut self,
        request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Arc<CheckProduct>> {
        self.check_package_product(
            request,
            root,
            meter,
            (false, ProductLibraries::BundledStd),
            None,
        )?
        .product()
    }
    pub fn check_reachable_with_product(
        &mut self,
        request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Arc<CheckProduct>> {
        self.check_package_product(
            request,
            root,
            meter,
            (true, ProductLibraries::BundledStd),
            None,
        )?
        .product()
    }
    pub fn check_with_core_product(
        &mut self,
        request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Arc<CheckProduct>> {
        self.check_package_product(request, root, meter, (false, ProductLibraries::Core), None)?
            .product()
    }
    pub fn check_reachable_with_core_product(
        &mut self,
        request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
    ) -> io::Result<Arc<CheckProduct>> {
        self.check_package_product(request, root, meter, (true, ProductLibraries::Core), None)?
            .product()
    }
    /// Prepare the compiler's library input for an ordinary or multi-export check.
    pub fn prepare_package_product(
        compiler: hirsel_core_ids::CompilerIdentity,
        mut request: CheckRequest,
        root: &Path,
        meter: &mut Meter,
        (reachable, libraries): (bool, ProductLibraries),
    ) -> io::Result<CheckRequest> {
        if reachable && let LibraryInput::Image(image) = &request.library {
            request.library = LibraryInput::ReachableImage(Arc::clone(image));
        }
        if !matches!(request.library, LibraryInput::Sources) {
            return Ok(request);
        }
        let Some(core) = request
            .inputs
            .packages
            .iter()
            .find(|p| p.package == request.inputs.core)
        else {
            return Ok(request);
        };
        let source_tree = matches!(libraries, ProductLibraries::SourceTree);
        let is_bundled = !source_tree && matches_bundle(core, "core", hirsel_bundled::SOURCES, &[]);
        let std_package = package("std");
        let std = request
            .inputs
            .packages
            .iter()
            .find(|p| p.package == std_package);
        let standard = if is_bundled && matches!(libraries, ProductLibraries::BundledStd) {
            std.and_then(|manifest| bundled_std_selection(manifest, hirsel_bundled::STD_SOURCES))
        } else {
            None
        };
        // std from source shares core's image, so core templates see std's codec hooks.
        let source_std = std.filter(|_| standard.is_none());
        let image_has_std = standard.is_some() || source_std.is_some();
        let product = if let Some(texts) = standard {
            PackageProduct::bundled_libraries(compiler, root, meter, Some(&texts))?
        } else if is_bundled && source_std.is_none() {
            PackageProduct::bundled(compiler, root, meter)?
        } else {
            let mut packages = vec![core.clone()];
            packages.extend(source_std.cloned());
            let inputs = CorpusManifest {
                core: request.inputs.core.clone(),
                packages,
            };
            let mut library = PackageProduct::request(inputs, root.to_owned());
            library.manifest.clone_from(&request.manifest);
            PackageProduct::source_request(compiler, library, root, meter)?
        };
        request.inputs.packages.retain(|p| {
            p.package != request.inputs.core && !(image_has_std && p.package == std_package)
        });
        request.library = if reachable {
            LibraryInput::ReachableImage(product.image)
        } else {
            LibraryInput::Image(product.image)
        };
        Ok(request)
    }
}

// An explicit manifest may select fewer installed modules than the current
// toolchain publishes. Its image must preserve that namespace, not add names.
fn bundled_std_selection(
    input: &PackageManifest,
    inventory: &[LibrarySource],
) -> Option<Vec<LibrarySource>> {
    if input.package != package("std")
        || input.dependencies != [package("core")]
        || input.comptime != STD_COMPTIME
    {
        return None;
    }
    let mut selected = Vec::with_capacity(input.sources.len());
    let mut bytes = Vec::new();
    for source in &input.sources {
        if !source.signatures || source.foreign.is_some() {
            return None;
        }
        let path = source.package_path.as_deref()?;
        let at = inventory
            .binary_search_by_key(&path, |&(file, _, _)| file)
            .ok()?;
        let expected = inventory[at];
        if source
            .modules
            .iter()
            .map(String::as_str)
            .ne(expected.1.split('/'))
            || !matches_source(source, expected.2, &mut bytes)
        {
            return None;
        }
        selected.push(expected);
    }
    selected.sort_unstable_by_key(|&(file, _, _)| file);
    if selected.windows(2).any(|w| w[0].0 == w[1].0) {
        return None;
    }
    Some(selected)
}

fn matches_bundle(
    input: &PackageManifest,
    name: &str,
    sources: &[LibrarySource],
    dependencies: &[PackageId],
) -> bool {
    if input.package != package(name)
        || input.comptime != Default::default()
        || input.dependencies != dependencies
        || input.sources.len() != sources.len()
    {
        return false;
    }
    let mut selected = input
        .sources
        .iter()
        .map(|source| (source.modules.join("/"), source))
        .collect::<Vec<_>>();
    selected.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let mut bytes = Vec::new();
    selected
        .into_iter()
        .zip(sources)
        .all(|((_, source), (_, module, text))| {
            source.signatures
                && source.foreign.is_none()
                && source
                    .modules
                    .iter()
                    .map(String::as_str)
                    .eq(module.split('/'))
                && matches_source(source, text, &mut bytes)
        })
}

fn matches_source(source: &ModuleSource, expected: &str, bytes: &mut Vec<u8>) -> bool {
    use std::io::Read;

    if let Some(captured) = &source.captured {
        return &*captured.bytes == expected.as_bytes();
    }
    if bytes.len() < expected.len() {
        bytes.resize(expected.len(), 0);
    }
    let bytes = &mut bytes[..expected.len()];
    let Ok(mut file) = std::fs::File::open(&source.file) else {
        return false;
    };
    // An exact prefix by itself would also accept a longer file.
    file.read_exact(bytes).is_ok()
        && bytes == expected.as_bytes()
        && file
            .read_exact(&mut [0])
            .is_err_and(|err| err.kind() == std::io::ErrorKind::UnexpectedEof)
}

pub fn normalized(path: &Path) -> PathBuf {
    let mut result = PathBuf::new();
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir().unwrap().join(path)
    };
    for component in absolute.components() {
        match component {
            std::path::Component::ParentDir => {
                result.pop();
            }
            std::path::Component::CurDir => {}
            c => result.push(c.as_os_str()),
        }
    }
    result
}

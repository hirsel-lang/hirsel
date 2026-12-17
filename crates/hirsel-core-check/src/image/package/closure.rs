//! Opening or producing the package images of a request's closure, each by
//! its key, and composing them over the toolchain image (PKG §10).
use super::*;

fn image_key(
    compiler: hirsel_core_ids::CompilerIdentity,
    stamp: ContentHash,
    toolchain: ContentHash,
    children: &[(&String, ContentHash)],
) -> io::Result<ContentHash> {
    Ok(ContentHash::of_parts(
        "hirsel.package-image-key.v1",
        [
            &compiler.checker().0.0[..],
            &FORMAT.to_le_bytes(),
            &stamp.0,
            &toolchain.0,
            &encode(&children)?,
        ],
    ))
}
fn bindings(package: &PackageManifest) -> BTreeMap<String, PackageId> {
    let mut aliases = package
        .namespace
        .as_ref()
        .map(|namespace| namespace.aliases.clone())
        .unwrap_or_default();
    for dependency in &package.dependencies {
        if !aliases.values().any(|named| named == dependency) {
            let short = dependency
                .name
                .rsplit('/')
                .next()
                .unwrap_or(&dependency.name);
            aliases
                .entry(short.to_owned())
                .or_insert_with(|| dependency.clone());
        }
    }
    aliases
}

fn resting(images: &Path, builders: &[ContentHash]) -> PathBuf {
    let id = ContentHash::of_parts(
        "hirsel.image-builders.v1",
        builders.iter().map(|builder| &builder.0[..]),
    );
    images.join(RECEIVED).join(id.to_string())
}
const RECEIVED: &str = "received";

/// Whether `package` has an image (PKG §10): a published package, or a
/// toolchain library other than `core` and `std` read from its installed
/// archive. A driver has none: it is checked only bound to its client.
pub fn has_image(package: &PackageManifest) -> bool {
    let Some(namespace) = &package.namespace else {
        return false;
    };
    if namespace.open_alias.is_some() {
        return false;
    }
    namespace.root.is_some()
        || (package.toolchain
            && !["core", "std"].contains(&package.package.name.as_str())
            && !package.sources.is_empty()
            && package
                .sources
                .iter()
                .all(|source| source.captured.as_ref().is_some_and(|c| !c.on_disk)))
}

/// Where a request's package images are kept, one store per image key.
pub struct ImageStores<'a> {
    /// Directories of images this host checked or its toolchain shipped,
    /// opened in order and never written.
    pub checked: &'a [PathBuf],
    /// The directory a missing image is produced in, opened last.
    pub produced: &'a Path,
}

enum Dependency {
    Toolchain(PackageId),
    Image(usize),
    Cycle,
}

struct Job<'a> {
    manifest: &'a PackageManifest,
    children: Vec<(String, Dependency)>,
    depth: usize,
}

struct Plan<'a> {
    manifests: BTreeMap<&'a PackageId, &'a PackageManifest>,
    visiting: BTreeMap<PackageId, Option<usize>>,
    jobs: Vec<Job<'a>>,
}

impl<'a> Plan<'a> {
    fn new(request: &'a CheckRequest) -> Self {
        let mut manifests = BTreeMap::new();
        for manifest in request
            .inputs
            .packages
            .iter()
            .filter(|manifest| has_image(manifest))
        {
            manifests.entry(&manifest.package).or_insert(manifest);
        }
        Self {
            manifests,
            visiting: BTreeMap::new(),
            jobs: Vec::new(),
        }
    }

    fn visit(&mut self, package: PackageId) -> Dependency {
        let Some(&manifest) = self.manifests.get(&package) else {
            return Dependency::Toolchain(package);
        };
        if let Some(visited) = self.visiting.get(&package) {
            return visited.map_or(Dependency::Cycle, Dependency::Image);
        }
        self.visiting.insert(package.clone(), None);
        let children: Vec<_> = bindings(manifest)
            .into_iter()
            .map(|(alias, child)| (alias, self.visit(child)))
            .collect();
        let depth = children
            .iter()
            .filter_map(|(_, child)| match child {
                Dependency::Image(index) => Some(self.jobs[*index].depth + 1),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let index = self.jobs.len();
        self.jobs.push(Job {
            manifest,
            children,
            depth,
        });
        self.visiting.insert(package, Some(index));
        Dependency::Image(index)
    }
}

struct Built {
    key: ContentHash,
    image: Arc<PackageImage>,
    closure: Vec<usize>,
    files: usize,
}

enum ImageBuild {
    Built(Built),
    Skipped,
    Refused(Arc<PackageImageRefusal>),
}

type Outcome = Result<ImageBuild, Arc<io::Error>>;

struct Images<'a> {
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &'a CheckRequest,
    toolchain: &'a Arc<CoreImage>,
    stores: &'a ImageStores<'a>,
    remote: Option<&'a dyn crate::remote_access::ImageRemote>,
}
impl Images<'_> {
    fn image(
        &self,
        index: usize,
        job: &Job<'_>,
        done: &[Option<Outcome>],
        meter: &mut Meter,
        mut workspace: Option<&mut WorkspaceBuild<'_, '_>>,
    ) -> Outcome {
        let mut children = vec![];
        let mut below = vec![];
        let mut rests = BTreeSet::new();
        for (alias, child) in &job.children {
            let built = match child {
                Dependency::Toolchain(package) => {
                    if !self.toolchain.directory()?.stamps.contains_key(package) {
                        return Ok(ImageBuild::Skipped);
                    }
                    continue;
                }
                Dependency::Cycle => return Ok(ImageBuild::Skipped),
                Dependency::Image(child) => match finished(done, *child) {
                    Ok(ImageBuild::Built(built)) => built,
                    Ok(ImageBuild::Skipped) => return Ok(ImageBuild::Skipped),
                    Ok(ImageBuild::Refused(refusal)) => {
                        return Ok(ImageBuild::Refused(Arc::clone(refusal)));
                    }
                    Err(error) => return Err(Arc::clone(error)),
                },
            };
            rests.extend(built.image.builders.iter().copied());
            children.push((alias, built.key));
            for package in &built.closure {
                if !below.contains(package) {
                    below.push(*package);
                }
            }
        }
        let mut input = self.request.clone();
        input.inputs.packages = vec![job.manifest.clone()];
        // An image records no ceiling: each request applies its own (§11).
        if let Some(namespace) = &mut input.inputs.packages[0].namespace {
            namespace.authority.clear();
        }
        input.entry = None;
        input.capture_sources()?;
        input.inputs.normalise(input.manifest.as_deref());
        let stamp = stamp(
            &input.inputs.packages[0],
            input.manifest.as_deref(),
            None,
            false,
        )?;
        let key = image_key(
            self.compiler,
            stamp.hash,
            self.toolchain.content()?,
            &children,
        )?;
        // An image checked over received images is kept with them, under
        // their builders, and is one of theirs for every later use.
        let rests: Vec<ContentHash> = rests.into_iter().collect();
        let name = key.to_string();
        let path = match rests.is_empty() {
            true => self.stores.produced.join(&name),
            false => resting(self.stores.produced, &rests).join(&name),
        };
        // A damaged image is a miss, like an absent one.
        let mut image = workspace
            .as_ref()
            .and_then(|build| build.memo.produced.get(&key).cloned());
        if image.is_none() && rests.is_empty() {
            for store in self.stores.checked {
                image = PackageImage::open(self.compiler, &store.join(&name), key, vec![])
                    .unwrap_or(None);
                if image.is_some() {
                    break;
                }
            }
        }
        if image.is_none() && workspace.is_none() {
            image = PackageImage::open(self.compiler, &path, key, rests.clone()).unwrap_or(None);
        }
        if image.is_none() {
            image = self.received(key)?;
        }
        let mut files = 0;
        if image.is_none() {
            let layers = images(done, &below);
            let base = match &mut workspace {
                Some(build) => build.memo.compose(self.toolchain, &layers, true)?,
                None => CoreImage::compose(self.toolchain, &layers)?,
            };
            input.store = path.clone();
            files = input.inputs.packages[0].sources.len();
            // Checked as the checker: no record names a host's code generator.
            let mut driver = if workspace.is_some() {
                Driver::for_package_check(self.compiler.checker())
            } else {
                Driver::new(self.compiler.checker())
            };
            match driver.produce_package_image(
                input,
                &base,
                key,
                meter,
                workspace
                    .as_mut()
                    .map(|build| &mut *build.project as &mut Projection<'_>),
            )? {
                ProducedPackageImage::Image(Some(produced)) if workspace.is_some() => {
                    workspace
                        .unwrap()
                        .memo
                        .produced
                        .insert(key, produced.clone());
                    image = Some(produced);
                }
                ProducedPackageImage::Image(Some(_)) => {
                    // A builder signs only images its own checker produced.
                    if let Some(remote) = self.remote {
                        remote.offer_image(&path, key, rests.clone());
                    }
                    image = PackageImage::open(self.compiler, &path, key, rests)?;
                }
                ProducedPackageImage::Image(None) => {}
                ProducedPackageImage::Refused(refusal) => {
                    return Ok(ImageBuild::Refused(Arc::new(refusal)));
                }
            }
        }
        below.push(index);
        Ok(match image {
            Some(image) => ImageBuild::Built(Built {
                key,
                image,
                closure: below,
                files,
            }),
            None => ImageBuild::Skipped,
        })
    }
    fn received(&self, key: ContentHash) -> io::Result<Option<Arc<PackageImage>>> {
        let Some(remote) = self.remote else {
            return Ok(None);
        };
        let store = remote.image_store()?;
        let Some(offer) = remote.package_image(&store, key)? else {
            return Ok(None);
        };
        let path = resting(self.stores.produced, &offer.builders).join(key.to_string());
        let open = || PackageImage::open(self.compiler, &path, key, offer.builders.clone());
        let mut image = open()?;
        if image.is_none() {
            remote.receive_image(&store, &offer, &path)?;
            image = open()?;
        }
        Ok(image.filter(|image| image.identity == offer.root))
    }
    fn build(&self, jobs: &[Job<'_>], meter: &mut Meter) -> io::Result<Vec<Option<Outcome>>> {
        let run = |index: usize, done: &[Option<Outcome>], meter: &mut Meter| {
            // A lazy image page can report an IO error through unwinding.
            // Keep it in the job's outcome so root and alias order still win.
            hirsel_core_ids::published::catch_io(|| {
                Ok(self.image(index, &jobs[index], done, meter, None))
            })
            .unwrap_or_else(|error| Err(Arc::new(error)))
        };
        let mut done: Vec<_> = (0..jobs.len()).map(|_| None).collect();
        if hirsel_guard::jobs() == 1 || meter.enabled() {
            for index in 0..jobs.len() {
                done[index] = Some(run(index, &done, meter));
            }
            return Ok(done);
        }
        let mut levels = Vec::<Vec<usize>>::new();
        for (index, job) in jobs.iter().enumerate() {
            if levels.len() <= job.depth {
                levels.resize_with(job.depth + 1, Vec::new);
            }
            levels[job.depth].push(index);
        }
        for level in levels {
            if let [index] = level.as_slice() {
                done[*index] = Some(run(*index, &done, meter));
                continue;
            }
            // The allocator's process limit covers every worker. Guard workers
            // also share this job budget with pools nested inside each image.
            let built = hirsel_guard::in_order(level, |index| {
                let result = run(index, &done, &mut Meter::new(false));
                Ok::<_, io::Error>((index, result))
            })?;
            for (index, result) in built {
                done[index] = Some(result);
            }
        }
        Ok(done)
    }
}

fn finished(done: &[Option<Outcome>], index: usize) -> &Outcome {
    done[index].as_ref().expect("dependencies finish first")
}

fn built_outcome(done: &[Option<Outcome>], index: usize) -> &Built {
    match finished(done, index) {
        Ok(ImageBuild::Built(built)) => built,
        _ => unreachable!("only built images enter composed closures"),
    }
}

fn images(done: &[Option<Outcome>], packages: &[usize]) -> Vec<Arc<PackageImage>> {
    packages
        .iter()
        .map(|&index| Arc::clone(&built_outcome(done, index).image))
        .collect()
}

pub enum PackageImagesOutcome {
    Used(usize),
    Skipped,
    Refused(PackageImageRefusal),
}

/// Give `request` the checked images of its imaged packages other than
/// `member` (when named), composed over its toolchain image (PKG §10). Each is
/// opened by key from `stores`; a miss is produced there, children first. Only
/// with `remote`, a build or test request's, does it read or produce an image
/// resting on a received one: every other caller uses only images this host
/// checked or its toolchain shipped. The reply is the number of source files
/// checked to produce the images that missed. A refused package or a package
/// with a source dependency outside the toolchain image leaves the request
/// to be checked from source.
pub fn use_package_images(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &mut CheckRequest,
    member: Option<&PackageId>,
    stores: &ImageStores<'_>,
    remote: Option<&dyn crate::remote_access::ImageRemote>,
    meter: &mut Meter,
) -> io::Result<Option<usize>> {
    match use_package_images_detailed(compiler, request, member, stores, remote, meter)? {
        PackageImagesOutcome::Used(files) => Ok(Some(files)),
        PackageImagesOutcome::Skipped | PackageImagesOutcome::Refused(_) => Ok(None),
    }
}

pub(super) type Projection<'a> =
    dyn FnMut(ContentHash, &PackageId, &CheckProduct, &crate::editor_cache::Check) + 'a;

/// Verified package images owned by a single workspace request. Only an
/// image produced here has a corresponding source projection. Installed
/// images still require a source check when selected as the query owner.
#[derive(Default)]
pub struct WorkspaceImages {
    pages: Arc<crate::image_index::WorkspacePages>,
    produced: BTreeMap<ContentHash, Arc<PackageImage>>,
    prefix: Option<Box<Prefix>>,
}

struct WorkspaceBuild<'a, 'p> {
    memo: &'a mut WorkspaceImages,
    project: &'a mut Projection<'p>,
    selected: Option<ContentHash>,
}

impl WorkspaceImages {
    /// An owner checked from source needs no previous composition. Keep
    /// individual verified packages available for later owners.
    pub fn release_composition(&mut self) {
        self.prefix = None;
    }

    fn compose(
        &mut self,
        base: &Arc<CoreImage>,
        images: &[Arc<PackageImage>],
        producing: bool,
    ) -> io::Result<Arc<CoreImage>> {
        base.indexed.workspace(&self.pages);
        for image in images {
            image.indexed.workspace(&self.pages);
        }
        hirsel_core_ids::published::catch_io(|| {
            super::compose(base, images, Some((&mut self.prefix, producing)))
        })
    }

    /// Prepare exactly the images required by this request. A returned key
    /// identifies the owner's completed source projection. Otherwise the
    /// owner must still be checked over the prepared dependencies.
    pub fn prepare(
        &mut self,
        compiler: hirsel_core_ids::CompilerIdentity,
        request: &mut CheckRequest,
        owner: &PackageId,
        stores: &ImageStores<'_>,
        project: &mut Projection<'_>,
    ) -> io::Result<Option<ContentHash>> {
        let mut build = WorkspaceBuild {
            memo: self,
            project,
            selected: None,
        };
        let outcome = prepare_images(
            compiler,
            request,
            Some(owner),
            stores,
            None,
            &mut Meter::new(false),
            Some(&mut build),
        )?;
        if !matches!(outcome, PackageImagesOutcome::Used(_)) {
            build.memo.release_composition();
        }
        Ok(build.selected)
    }
}

pub fn use_package_images_detailed(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &mut CheckRequest,
    member: Option<&PackageId>,
    stores: &ImageStores<'_>,
    remote: Option<&dyn crate::remote_access::ImageRemote>,
    meter: &mut Meter,
) -> io::Result<PackageImagesOutcome> {
    prepare_images(compiler, request, member, stores, remote, meter, None)
}

fn prepare_images(
    compiler: hirsel_core_ids::CompilerIdentity,
    request: &mut CheckRequest,
    member: Option<&PackageId>,
    stores: &ImageStores<'_>,
    remote: Option<&dyn crate::remote_access::ImageRemote>,
    meter: &mut Meter,
    mut workspace: Option<&mut WorkspaceBuild<'_, '_>>,
) -> io::Result<PackageImagesOutcome> {
    let (toolchain, reachable) = match &request.library {
        LibraryInput::Image(image) => (Arc::clone(image), false),
        LibraryInput::ReachableImage(image) => (Arc::clone(image), true),
        _ => return Ok(PackageImagesOutcome::Skipped),
    };
    let imaged: Vec<PackageId> = request
        .inputs
        .packages
        .iter()
        .filter(|p| member != Some(&p.package) && has_image(p))
        .map(|p| p.package.clone())
        .collect();
    if (imaged.is_empty() && workspace.is_none()) || toolchain.composition.is_some() {
        return Ok(PackageImagesOutcome::Skipped);
    }
    // Validate explicit inputs for the base before publishing any children over
    // it. Each child key below then commits to this base and its own bindings.
    crate::checked::resolution_inputs(request, Some(&*toolchain.directory()?))?;
    let images_builder = Images {
        compiler,
        request,
        toolchain: &toolchain,
        stores,
        remote,
    };
    let _phase = hirsel_meter::trace::span("package images");
    let mut plan = Plan::new(request);
    let roots: Vec<_> = imaged
        .into_iter()
        .map(|package| {
            let Dependency::Image(root) = plan.visit(package) else {
                unreachable!("an imaged root has a job");
            };
            root
        })
        .collect();
    let done = if let Some(workspace) = workspace.as_deref_mut() {
        // Only a published owner can supply an image. Local members (and
        // their test sources) always go through the ordinary consumer check.
        let selected = member.cloned().map(|id| plan.visit(id));
        let mut done = Vec::with_capacity(plan.jobs.len());
        for (i, job) in plan.jobs.iter().enumerate() {
            let result = hirsel_core_ids::published::catch_io(|| {
                Ok(images_builder.image(i, job, &done, meter, Some(workspace)))
            })
            .unwrap_or_else(|error| Err(Arc::new(error)));
            done.push(Some(result));
        }
        if let Some(Dependency::Image(i)) = selected
            && let Ok(ImageBuild::Built(built)) = finished(&done, i)
            && workspace.memo.produced.contains_key(&built.key)
        {
            workspace.selected = Some(built.key);
            return Ok(PackageImagesOutcome::Used(built.files));
        }
        if roots.is_empty() {
            return Ok(PackageImagesOutcome::Skipped);
        }
        done
    } else {
        images_builder.build(&plan.jobs, meter)?
    };
    let mut order: Vec<PackageId> = vec![];
    let mut indices = vec![];
    let mut files = 0;
    for root in roots {
        let built = match finished(&done, root) {
            Ok(ImageBuild::Built(built)) => built,
            Ok(ImageBuild::Skipped) => return Ok(PackageImagesOutcome::Skipped),
            Ok(ImageBuild::Refused(refusal)) => {
                return Ok(PackageImagesOutcome::Refused((**refusal).clone()));
            }
            Err(error) => {
                let error = Arc::clone(error);
                drop(done);
                return Err(Arc::try_unwrap(error).expect("only this report owns the error"));
            }
        };
        for &below in &built.closure {
            if !indices.contains(&below) {
                indices.push(below);
                order.push(plan.jobs[below].manifest.package.clone());
                files += built_outcome(&done, below).files;
            }
        }
    }
    let composed_images = images(&done, &indices);
    if let Some(remote) = remote {
        let builders: Vec<ContentHash> = composed_images
            .iter()
            .flat_map(|image| image.builders.iter().copied())
            .collect();
        remote.rests_on(&builders);
    }
    let composed = match workspace {
        Some(build) => build.memo.compose(&toolchain, &composed_images, false)?,
        None => CoreImage::compose(&toolchain, &composed_images)?,
    };
    for package in &mut request.inputs.packages {
        if order.contains(&package.package) {
            package.sources.clear();
        }
    }
    request.library = if reachable {
        LibraryInput::ReachableImage(composed)
    } else {
        LibraryInput::Image(composed)
    };
    Ok(PackageImagesOutcome::Used(files))
}

#[test]
fn workspace_extends_only_an_identical_ordered_image_prefix() {
    let compiler = hirsel_compiler_id::IDENTITY;
    let temp = tempfile::tempdir().unwrap();
    let core = PackageProduct::bundled(compiler, temp.path(), &mut Meter::new(false))
        .unwrap()
        .image;
    let build = |name: &str| {
        let mut request =
            crate::test_requests::request("pub fn value() -> u64 { 7u64 }", temp.path());
        request.inputs.packages[0].package = package(name);
        request.store = temp.path().join(name);
        let key = ContentHash::of_bytes(name.as_bytes());
        let image = Driver::new(compiler.checker())
            .produce_package_image(request, &core, key, &mut Meter::new(false), None)
            .unwrap();
        let ProducedPackageImage::Image(Some(image)) = image else {
            panic!("expected an image");
        };
        image
    };
    let a = build("first");
    let b = build("second");
    let mut workspace = WorkspaceImages::default();
    let one = workspace
        .compose(&core, std::slice::from_ref(&a), true)
        .unwrap();
    let rows = a.indexed.decoded_rows();
    assert!(rows > 0);
    drop(one);
    let layers = [a.clone(), b.clone()];
    let both = workspace.compose(&core, &layers, false).unwrap();
    assert_eq!(a.indexed.decoded_rows(), rows);
    let fresh = CoreImage::compose(&core, &layers).unwrap();
    assert_eq!(both.identity, fresh.identity);
    let paths = |image: &CoreImage| {
        let directory = image.directory().unwrap();
        directory
            .index
            .definitions()
            .map(|(id, _)| directory.index.definition_path(id))
            .collect::<Vec<_>>()
    };
    assert_eq!(paths(&both), paths(&fresh));
    let reopen = |image: &PackageImage| {
        PackageImage::open(
            compiler,
            image.store.root(),
            image.root.source_stamp,
            vec![],
        )
        .unwrap()
        .unwrap()
    };
    let again = workspace
        .compose(&core, &[reopen(&a), reopen(&b)], false)
        .unwrap();
    assert!(Arc::ptr_eq(
        &both.directory().unwrap(),
        &again.directory().unwrap()
    ));
    let reversed = workspace.compose(&core, &[b, a], false).unwrap();
    assert_ne!(reversed.identity, both.identity);
    assert_ne!(paths(&reversed), paths(&both));
}

#[test]
fn result_error_identity_survives_reopening_the_toolchain() {
    let compiler = hirsel_compiler_id::IDENTITY;
    let temp = tempfile::tempdir().unwrap();
    let mut meter = Meter::new(false);
    let core = PackageProduct::bundled(compiler, temp.path(), &mut meter)
        .unwrap()
        .image;
    let mut dep = crate::test_requests::request(
        "pub fn finish() -> Result[(), Exit] { Ok(()) }\n",
        temp.path(),
    );
    dep.store = temp.path().join("helper");
    dep.inputs.packages[0].package = package("helper");
    dep.inputs.packages[0].sources[0].modules = vec!["helper".into()];
    dep.inputs.packages[0].dependencies = vec![package("core")];
    let layer = Driver::new(compiler.checker())
        .produce_package_image(
            dep,
            &core,
            ContentHash::of_bytes(b"helper"),
            &mut meter,
            None,
        )
        .unwrap();
    let layer = match layer {
        ProducedPackageImage::Image(image) => image.unwrap(),
        ProducedPackageImage::Refused(error) => panic!("{error}"),
    };
    let reopened = CoreImage::open(compiler, &core.store_root())
        .unwrap()
        .unwrap();
    let mut app = crate::test_requests::request(
        "fn run() -> Result[(), Exit] { helper.finish()?; helper.finish() }\n",
        temp.path(),
    );
    app.inputs.packages[0].dependencies = vec![package("core"), package("helper")];
    app.library = LibraryInput::Image(CoreImage::compose(&reopened, &[layer]).unwrap());
    let checked = Driver::new(compiler).check(app, &mut meter).unwrap();
    assert!(checked.accepted(), "{:?}", checked.diagnostics);
}

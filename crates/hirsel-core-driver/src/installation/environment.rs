use super::*;
use serde::Serialize;

#[derive(Serialize)]
pub struct ProductEnvironment {
    pub directory: PathBuf,
    pub image: Option<String>,
    pub registered: bool,
}
pub struct CachePaths<'a> {
    pub store: &'a Path,
    pub test_cache: &'a Path,
    pub core_product: &'a Path,
    pub packages: &'a Path,
    pub guest_archives: &'a Path,
}

#[derive(Serialize)]
pub struct Environment {
    pub version: &'static str,
    pub docs: &'static str,
    pub executable: PathBuf,
    pub installed_root: Option<PathBuf>,
    pub store: PathBuf,
    pub test_cache: PathBuf,
    pub core_product: PathBuf,
    pub packages: PathBuf,
    pub guest_archives: PathBuf,
    pub package_cache: PathBuf,
    pub products: BTreeMap<&'static str, ProductEnvironment>,
    pub target: String,
    pub runtime: Option<PathBuf>,
    pub recording_runtime: Option<PathBuf>,
    pub prof_runtime: Option<PathBuf>,
    pub prof_recording_runtime: Option<PathBuf>,
    pub observed_runtime: Option<PathBuf>,
    pub observed_recording_runtime: Option<PathBuf>,
    pub exec_helper: Option<PathBuf>,
}
pub fn environment(
    compiler: hirsel_core_ids::CompilerIdentity,
    executable: &Path,
    installed: Option<&Installed>,
    caches: &CachePaths<'_>,
    target: &str,
    runtime: Option<&Path>,
    recording_runtime: Option<&Path>,
) -> io::Result<Environment> {
    let mut products = BTreeMap::new();
    for name in ["core", "std"] {
        let directory =
            PackageProduct::cache_directory(compiler, caches.core_product, name == "std")?;
        let image = if directory.is_dir() {
            CoreImage::open(compiler, &directory)?.map(|image| image.identity.to_string())
        } else {
            None
        };
        let registered = installed.is_some_and(|installed| {
            installed
                .registration()
                .products
                .get(name)
                .is_some_and(|path| {
                    crate::product::normalized(&installed.root.join(path))
                        == crate::product::normalized(&directory)
                })
        });
        products.insert(
            name,
            ProductEnvironment {
                directory,
                image,
                registered,
            },
        );
    }
    let core_product = crate::product::normalized(caches.core_product);
    Ok(Environment {
        version: version()?,
        docs: DOCS_URL,
        executable: executable.to_owned(),
        installed_root: installed.map(|i| i.root.clone()),
        store: crate::product::normalized(caches.store),
        test_cache: crate::product::normalized(caches.test_cache),
        core_product: core_product.clone(),
        packages: crate::product::normalized(caches.packages),
        guest_archives: crate::product::normalized(caches.guest_archives),
        package_cache: core_product,
        products,
        target: target.to_owned(),
        runtime: runtime.map(Path::to_owned),
        recording_runtime: recording_runtime.map(Path::to_owned),
        prof_runtime: installed.and_then(|installed| installed.runtime(target, Flavour::PROF)),
        prof_recording_runtime: installed
            .and_then(|installed| installed.runtime(target, Flavour::PROF_RECORDING)),
        observed_runtime: installed
            .and_then(|installed| installed.runtime(target, Flavour::OBSERVED)),
        observed_recording_runtime: installed
            .and_then(|installed| installed.runtime(target, Flavour::OBSERVED_RECORDING)),
        exec_helper: installed.and_then(|installed| installed.exec_helper(target)),
    })
}

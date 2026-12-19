//! What a check reads of the running toolchain's installation: its
//! version, the specification links it names, its package cache and the
//! checked products it registered.
use crate::CoreImage;
use hirsel_config_schema::install_layout;
use hirsel_host_tools::compiler_executable;
use hirsel_pkg::installed::InstalledPackages;
use hirsel_pkg::installed::registration::Registration;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The registered toolchain at `root`, read for checking only.
pub struct InstalledCheck {
    pub root: PathBuf,
    registration: Registration,
}

impl InstalledCheck {
    pub fn at(root: &Path) -> io::Result<Option<Self>> {
        Ok(Registration::read(root)?.map(|registration| Self {
            root: root.to_owned(),
            registration,
        }))
    }

    pub fn cache(&self) -> PathBuf {
        self.root.join(install_layout::PACKAGES)
    }

    /// The package images this toolchain shipped (PKG §10), one store per
    /// image key.
    pub fn images(&self) -> PathBuf {
        self.cache().join("images")
    }

    pub fn product(
        &self,
        compiler: hirsel_core_ids::CompilerIdentity,
        name: &str,
    ) -> io::Result<Option<Arc<CoreImage>>> {
        installed_product(&self.root, &self.registration, compiler, name, None)
    }
}

/// The checked product `name` that the registration at `root` selects,
/// reusing `previous` when it is the same image.
pub fn installed_product(
    root: &Path,
    registration: &Registration,
    compiler: hirsel_core_ids::CompilerIdentity,
    name: &str,
    previous: Option<&Arc<CoreImage>>,
) -> io::Result<Option<Arc<CoreImage>>> {
    let Some(path) = registration.products.get(name) else {
        return Ok(None);
    };
    let directory = root.join(path);
    let image = CoreImage::open(compiler, &directory)?.ok_or_else(|| {
        io::Error::other(format!(
            "installed {name} product is missing or damaged: {}",
            directory.display()
        ))
    })?;
    let image = previous
        .filter(|prior| {
            prior.identity == image.identity && prior.store_root() == image.store_root()
        })
        .cloned()
        .unwrap_or(image);
    let has_package = image
        .directory()?
        .inputs
        .packages
        .iter()
        .any(|package| package.package == crate::package(name));
    if !has_package {
        return Err(io::Error::other(format!(
            "installed {name} product has the wrong package identity"
        )));
    }
    Ok(Some(image))
}

pub fn installed_packages() -> io::Result<Option<InstalledPackages>> {
    Ok(Registration::discover(&compiler_executable()?)?
        .map(|(root, _)| InstalledPackages(root.join(install_layout::PACKAGES))))
}

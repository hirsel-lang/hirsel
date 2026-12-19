//! The registered installation a compiler executable belongs to: its runtime,
//! link and helper slots, found from the executable alone.
use hirsel_config_schema::install_layout;
use hirsel_config_schema::install_layout::{REGISTRATION as FILE, registration_roots};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::installed::registration::{Flavour, Observation, Registration};
use std::io;
use std::path::{Path, PathBuf};

/// The registration files searched relative to the physical compiler executable.
pub fn registration_paths(executable: &Path) -> impl Iterator<Item = PathBuf> {
    executable
        .parent()
        .into_iter()
        .flat_map(registration_roots)
        .map(|root| root.join(FILE))
}

pub struct Installed {
    pub root: PathBuf,
    registration: Registration,
}
impl Installed {
    /// An installation at `root` with a registration not yet published.
    pub fn new(root: PathBuf, registration: Registration) -> Self {
        Self { root, registration }
    }
    pub fn at(root: &Path) -> io::Result<Option<Self>> {
        Ok(Registration::read(root)?.map(|registration| Self {
            root: root.to_owned(),
            registration,
        }))
    }
    pub fn discover(executable: &Path) -> io::Result<Option<Self>> {
        Ok(Registration::discover(executable)?
            .map(|(root, registration)| Self { root, registration }))
    }
    /// An installed helper program under `libexec/hirsel`.
    pub fn libexec(&self, name: &str) -> PathBuf {
        self.root.join(install_layout::LIBEXEC).join(name)
    }
    pub fn cache(&self) -> PathBuf {
        self.root.join(install_layout::PACKAGES)
    }
    /// The package images this toolchain shipped (PKG §10), one store per
    /// image key.
    pub fn images(&self) -> PathBuf {
        self.cache().join("images")
    }
    /// The offline documentation sidecar directory (`share/hirsel/docs`).
    pub fn docs_dir(&self) -> PathBuf {
        self.root.join("share/hirsel/docs")
    }
    /// The signed offline documentation manifest (`share/hirsel/docs/manifest.v1`).
    pub fn docs_manifest(&self) -> PathBuf {
        self.docs_dir().join("manifest.v1")
    }

    pub fn runtimes(&self) -> impl Iterator<Item = (Flavour, &str, &Path)> {
        self.registration
            .runtimes
            .iter()
            .map(|((flavour, target), path)| (*flavour, target.as_str(), path.as_path()))
    }

    pub fn runtime(&self, target: &str, flavour: Flavour) -> Option<PathBuf> {
        self.registration
            .runtimes
            .get(&(flavour, target.to_owned()))
            .map(|path| self.root.join(path))
    }

    /// The digest named by the selected runtime's registration path.
    pub fn registered_runtime_digest(
        &self,
        target: &str,
        flavour: Flavour,
    ) -> io::Result<Option<ContentHash>> {
        let Some(path) = self
            .registration
            .runtimes
            .get(&(flavour, target.to_owned()))
        else {
            return Ok(None);
        };
        path.parent()
            .and_then(Path::file_name)
            .and_then(std::ffi::OsStr::to_str)
            .and_then(hirsel_core_ids::hex::decode_lower_32)
            .map(|digest| Some(ContentHash(digest)))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "installed runtime archive {} has no registered digest",
                        self.root.join(path).display()
                    ),
                )
            })
    }
    /// The link recipe this installation provides for `target`. Every
    /// installed runtime's target has one, whatever host the compiler runs on.
    pub fn link(&self, target: &str) -> Option<PathBuf> {
        self.registration
            .links
            .get(target)
            .map(|path| self.root.join(path))
    }
    /// Resolve the registered desktop Exec helper for an embedded launch.
    pub fn exec_helper(&self, target: &str) -> Option<PathBuf> {
        self.registration
            .exec_helpers
            .get(target)
            .map(|path| self.root.join(path))
    }

    /// The registration this installation was found by.
    pub fn registration(&self) -> &Registration {
        &self.registration
    }

    pub fn registration_mut(&mut self) -> &mut Registration {
        &mut self.registration
    }

    pub fn into_registration(self) -> Registration {
        self.registration
    }
}

/// The slot option a flavour is installed by, for diagnostics.
pub fn slot_name(flavour: Flavour) -> String {
    let slot = match (flavour.embedded, flavour.observation, flavour.record) {
        (true, ..) => "embed-runtime",
        (false, Observation::None, false) => "runtime",
        (false, Observation::None, true) => "recording-runtime",
        (false, Observation::Prof, false) => "prof-runtime",
        (false, Observation::Prof, true) => "prof-recording-runtime",
        (false, Observation::Observed, false) => "observed-runtime",
        (false, Observation::Observed, true) => "observed-recording-runtime",
    };
    slot.to_owned()
}

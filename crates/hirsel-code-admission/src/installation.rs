//! The registered installation a compiler executable belongs to: its runtime,
//! link and helper slots, found from the executable alone.
use hirsel_config_schema::install_layout;
use hirsel_config_schema::install_layout::{REGISTRATION as FILE, registration_roots};
use hirsel_core_ids::ContentHash;
use hirsel_pkg::installed::registration::{Flavour, Registration};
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
    /// The registration this installation was found by.
    pub fn registration(&self) -> &Registration {
        &self.registration
    }
}

/// A missing file or operand in the installed native link kit.
#[derive(Debug)]
pub struct MissingInstalledLinkInput(pub String);

impl std::fmt::Display for MissingInstalledLinkInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for MissingInstalledLinkInput {}

impl MissingInstalledLinkInput {
    pub fn at(path: &Path) -> io::Error {
        Self::error(format!(
            "the installed link input {} is missing",
            path.display()
        ))
    }

    pub fn error(message: String) -> io::Error {
        io::Error::new(io::ErrorKind::NotFound, Self(message))
    }
}

pub fn installed_key(
    target: &str,
    editor: &std::ffi::OsStr,
    operands: &[String],
    files: &[(&Path, &ContentHash)],
    absent: &[PathBuf],
) -> io::Result<ContentHash> {
    let mut bytes = Vec::new();
    hirsel_core_ids::encoding::write_fixed(
        &mut bytes,
        &(
            5u32,
            target,
            Path::new("bin/ld.lld"),
            editor,
            operands,
            files,
            absent,
        ),
    )?;
    Ok(ContentHash::of_parts(
        "hirsel.installed-link-recipe.v5",
        [bytes.as_slice()],
    ))
}

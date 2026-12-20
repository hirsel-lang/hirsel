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

/// Where a native link's link editor and its argv come from.
#[derive(Clone, Debug)]
pub enum Link {
    /// Capture the link recipe through this C driver (`--cc`, or the pinned
    /// LLVM's clang for a compiler that is not installed).
    Driver(PathBuf),
    /// The recipe an installation bundled: its own `bin/ld.lld`
    /// and its link kit. No C driver runs.
    Installed(PathBuf),
}
impl Link {
    #[doc(hidden)]
    pub fn driver(&self) -> &Path {
        match self {
            Link::Driver(driver) => driver,
            Link::Installed(_) => panic!("tests link through a C driver"),
        }
    }
}
pub fn read_runtime_archive(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path).map_err(|error| {
        io::Error::other(format!(
            "failed to read runtime archive {}: {error}",
            path.display()
        ))
    })
}

/// Keep user-supplied archives in the runtime slot they implement.
pub fn check_runtime(path: &Path, bytes: &[u8], recording: bool) -> io::Result<()> {
    let defines_recording = archive_defines_symbol(bytes, b"hirsel_core_os_run_recording");
    if defines_recording == recording {
        return Ok(());
    }
    let required = if recording {
        "a recording runtime archive"
    } else {
        "a runtime archive without recording"
    };
    Err(io::Error::other(format!(
        "this build requires {required}: {}",
        path.display()
    )))
}

/// Check whether a Unix static archive (`.a`) defines `symbol` in its symbol
/// table: the GNU `/` or `/SYM64/` member, or a BSD (Darwin) `__.SYMDEF`
/// member, whose names carry Mach-O's leading underscore.
pub fn archive_defines_symbol(bytes: &[u8], symbol: &[u8]) -> bool {
    archive_has_symbol(bytes, |name| name == symbol)
}

pub fn archive_has_symbol(bytes: &[u8], matches: impl Fn(&[u8]) -> bool) -> bool {
    if !bytes.starts_with(b"!<arch>\n") {
        return false;
    }
    let mut at = 8usize;
    while at + 60 <= bytes.len() {
        let header = &bytes[at..at + 60];
        if &header[58..60] != b"`\n" {
            break;
        }
        let name = &header[0..16];
        let size = std::str::from_utf8(&header[48..58])
            .ok()
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let data_start = at + 60;
        let data_end = data_start.saturating_add(size).min(bytes.len());
        let data = &bytes[data_start..data_end];
        // BSD: `#1/<n>` puts the member's name in its first n data bytes,
        // then ranlib entries (strx, offset), each counted in bytes.
        if let Some(n) = name.strip_prefix(b"#1/")
            && let Some(n) = std::str::from_utf8(n)
                .ok()
                .and_then(|n| n.trim().parse::<usize>().ok())
            && data.get(..n).is_some_and(|d| d.starts_with(b"__.SYMDEF"))
        {
            let wide = data[..n].starts_with(b"__.SYMDEF_64");
            let word = if wide { 8 } else { 4 };
            let read = |at: usize| {
                let b = data.get(n + at..n + at + word)?;
                Some(if wide {
                    u64::from_le_bytes(b.try_into().unwrap()) as usize
                } else {
                    u32::from_le_bytes(b.try_into().unwrap()) as usize
                })
            };
            let Some(entries) = read(0) else { return false };
            let Some(size) = read(word + entries) else {
                return false;
            };
            let start = n + 2 * word + entries;
            return data
                .get(start..start.saturating_add(size))
                .is_some_and(|names| {
                    names
                        .split(|&b| b == 0)
                        .any(|s| s.strip_prefix(b"_").is_some_and(&matches))
                });
        }
        if name.starts_with(b"/ ") && data.len() >= 4 {
            let count = u32::from_be_bytes(data[0..4].try_into().unwrap()) as usize;
            let strings_start = 4 + count * 4;
            if strings_start <= data.len() {
                return data[strings_start..].split(|&b| b == 0).any(&matches);
            }
        } else if name.starts_with(b"/SYM64/ ") && data.len() >= 8 {
            let count = usize::try_from(u64::from_be_bytes(data[0..8].try_into().unwrap()));
            if let Ok(count) = count
                && let Some(strings_start) = count.checked_add(1).and_then(|n| n.checked_mul(8))
                && let Some(names) = data.get(strings_start..)
            {
                return names.split(|&b| b == 0).any(&matches);
            }
        }
        at = data_end + (size & 1);
    }
    false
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

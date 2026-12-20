use crate::package_content::Id;
use hirsel_config_schema::install_layout;
use hirsel_core_ids::hirsel_version::HirselVersion;
use std::{io, path::PathBuf, sync::LazyLock};
pub mod registration;

pub use install_layout::prepared_directory;

pub(crate) fn running_version() -> io::Result<&'static HirselVersion> {
    static RUNNING: LazyLock<Result<HirselVersion, String>> =
        LazyLock::new(|| stamped_version().map_err(|error| error.to_string()));
    RUNNING
        .as_ref()
        .map_err(|error| io::Error::other(error.clone()))
}

/// Full release or pre-release version of this toolchain (`running_version`).
pub fn version() -> io::Result<&'static str> {
    running_version().map(HirselVersion::as_str)
}

fn stamped_version() -> io::Result<HirselVersion> {
    let executable = hirsel_host_tools::compiler_executable()?;
    hirsel_host_tools::require_named_compiler(&executable)?;
    let (_, version) = install_layout::compiler_installation(&executable)?;
    Ok(version)
}

#[derive(Debug)]
pub enum PackageRefusal {
    NoSupplier(Id),
    NoRegistration(Id),
    MissingArchive { package: Id, path: PathBuf },
}

impl std::fmt::Display for PackageRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoSupplier(package) => write!(f, "no toolchain supplier for {package}"),
            Self::NoRegistration(package) => {
                write!(f, "{package} needs the toolchain registration")
            }
            Self::MissingArchive { package, path } => {
                write!(
                    f,
                    "the installed archive for {package} is missing at {}",
                    path.display()
                )
            }
        }
    }
}

impl std::error::Error for PackageRefusal {}

use super::REGISTRATION as FILE;
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::{BuildTarget, Target};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

pub const VERSION: u32 = 12;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Observation {
    None,
    Prof,
    Observed,
}

/// The target runtime archive a link needs: the base archive, or the
/// contained archive, which is the base plus the contained module engine.
/// A link's checked reachable foreign code decides it, never its caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Engine {
    Base,
    Contained,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Flavour {
    pub observation: Observation,
    pub record: bool,
    pub embedded: bool,
}

impl Flavour {
    pub const PLAIN: Self = Self {
        observation: Observation::None,
        record: false,
        embedded: false,
    };

    pub const EMBEDDED: Self = Self {
        embedded: true,
        ..Self::PLAIN
    };

    pub const RECORDING: Self = Self {
        record: true,
        ..Self::PLAIN
    };

    pub const PROF: Self = Self {
        observation: Observation::Prof,
        ..Self::PLAIN
    };

    pub const PROF_RECORDING: Self = Self {
        record: true,
        ..Self::PROF
    };

    pub const OBSERVED: Self = Self {
        observation: Observation::Observed,
        ..Self::PLAIN
    };

    pub const OBSERVED_RECORDING: Self = Self {
        record: true,
        ..Self::OBSERVED
    };
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PreparedSelection {
    pub directory: PathBuf,
    pub image: ContentHash,
    pub record: ContentHash,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PlatformSelection {
    pub image: ContentHash,
    /// A rebuild can reuse this public signature only for the identical index.
    pub signature: Vec<u8>,
    pub public: [u8; 32],
    pub root: ContentHash,
    pub index_bytes: u64,
}

#[derive(Serialize, Deserialize)]
pub struct RegistrationFile {
    pub version: u32,
    pub source_targets: Vec<SourceTarget>,
    pub products: BTreeMap<String, PathBuf>,
    pub platform: BTreeMap<String, PlatformSelection>,
    pub prepared: BTreeMap<String, Vec<PreparedSelection>>,
    pub runtimes: Vec<RuntimeRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub native_kits: Vec<NativeKitRow>,
    pub exec_helpers: BTreeMap<String, PathBuf>,
    pub links: BTreeMap<String, PathBuf>,
}

/// Source discriminants follow table order. Runtime availability is recorded independently.
#[derive(Serialize, Deserialize, Eq, PartialEq)]
pub struct SourceTarget {
    triple: String,
    os: String,
    arch: String,
    layout: String,
}

pub fn source_targets() -> Vec<SourceTarget> {
    BuildTarget::ALL
        .into_iter()
        .map(|target| SourceTarget {
            triple: target.triple().into(),
            os: target.source_os().into(),
            arch: target.source_arch().into(),
            layout: target.layout_id().into(),
        })
        .collect()
}

#[derive(Serialize, Deserialize)]
pub struct RuntimeRow {
    pub target: String,
    #[serde(flatten)]
    pub flavour: Flavour,
    pub path: PathBuf,
}

/// These are presentations. The caller supplies the authorized edge independently.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeKitRow {
    pub role: u8,
    pub producer: NativeKitSide,
    pub target: Option<NativeKitSide>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeKitSide {
    pub triple: String,
    pub origin: [u8; 32],
    pub abi: [u8; 32],
    pub inventory: [u8; 32],
    pub grants: Vec<u8>,
    pub operation_table: Vec<u8>,
    pub approved: Vec<(u8, Vec<u8>)>,
    pub inputs: Vec<(u8, [u8; 32])>,
}

pub fn check_native_kits(rows: &[NativeKitRow]) -> io::Result<()> {
    let mut slots = std::collections::BTreeSet::new();
    for row in rows {
        let target = row.target.as_ref().map(|kit| &kit.triple);
        if !slots.insert((row.role, &row.producer.triple, target)) {
            return Err(io::Error::other("duplicate native kit role and targets"));
        }
        for kit in std::iter::once(&row.producer).chain(&row.target) {
            if Target::from_triple(&kit.triple).is_none()
                || kit.inputs.is_empty()
                || !kit.inputs.is_sorted_by(|a, b| a.0 < b.0)
                || !kit.approved.is_sorted_by(|a, b| a.0 < b.0)
                || !kit.approved.iter().any(|(role, _)| *role == row.role)
                || !kit.grants.is_sorted_by(|a, b| a < b)
                || kit
                    .approved
                    .iter()
                    .any(|(_, grants)| !grants.is_sorted_by(|a, b| a < b))
            {
                return Err(io::Error::other("invalid native kit registration"));
            }
        }
    }
    Ok(())
}

impl RegistrationFile {
    pub fn read(root: &Path) -> io::Result<Option<Self>> {
        let path = root.join(FILE);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        #[derive(Deserialize)]
        struct Header {
            version: u32,
        }
        let header: Header = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if header.version != VERSION {
            return Err(io::Error::other(format!(
                "unsupported core toolchain registration version {} in {}; reinstall the toolchain in a fresh prefix",
                header.version,
                path.display(),
            )));
        }
        let file: RegistrationFile = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
        if file.source_targets != source_targets() {
            return Err(io::Error::other(
                "installed source target table differs from the compiler",
            ));
        }
        check_native_kits(&file.native_kits)?;
        check_runtime_rows(
            file.runtimes
                .iter()
                .map(|row| (row.flavour, row.target.as_str(), row.path.as_path())),
        )?;
        Ok(Some(file))
    }
}

pub fn check_runtime_slot(target: &str, flavour: Flavour) -> io::Result<()> {
    let target = Target::from_triple(target)
        .ok_or_else(|| io::Error::other("unsupported installed runtime target"))?;
    let embed_only = match target {
        Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => false,
        Target::Aarch64Ios | Target::Aarch64IosSim => true,
    };
    if embed_only && !flavour.embedded {
        return Err(io::Error::other(
            "iOS targets have only an embed runtime slot",
        ));
    }
    if flavour.embedded && flavour != Flavour::EMBEDDED {
        return Err(io::Error::other(
            "the embed runtime slot has no recording or observation flavour",
        ));
    }
    Ok(())
}

/// The installed path of a runtime archive: under its own target, in the
/// directory its content digest names.
pub fn runtime_path(target: &str, digest: ContentHash) -> PathBuf {
    Path::new("runtime")
        .join(target)
        .join(digest.to_string())
        .join("libhirsel_core_rt.a")
}

/// Check a registration's runtime rows as a list, before any map collapses
/// them: each slot is valid for its target and given once, and each row has
/// its own digest-addressed path.
pub fn check_runtime_rows<'a>(
    rows: impl IntoIterator<Item = (Flavour, &'a str, &'a Path)>,
) -> io::Result<()> {
    let rows: Vec<_> = rows.into_iter().collect();
    let mut slots = std::collections::BTreeSet::new();
    let mut paths = std::collections::BTreeSet::new();
    for &(flavour, target, path) in &rows {
        check_runtime_slot(target, flavour)?;
        if !slots.insert((flavour, target)) {
            return Err(io::Error::other(
                "duplicate runtime in core toolchain registration",
            ));
        }
        if !paths.insert(path) {
            return Err(io::Error::other(format!(
                "one runtime archive registered under two slots: {}",
                path.display()
            )));
        }
        let addressed = path
            .parent()
            .and_then(Path::file_name)
            .and_then(std::ffi::OsStr::to_str)
            .and_then(hirsel_core_ids::hex::decode_lower_32)
            .is_some_and(|digest| path == runtime_path(target, ContentHash(digest)));
        if !addressed {
            return Err(io::Error::other(format!(
                "runtime archive {} is not at runtime/{target}/<digest>/libhirsel_core_rt.a",
                path.display()
            )));
        }
    }
    Ok(())
}

/// Read exactly the selected record, funding its entire length before
/// allocation. A missing digest match includes data appended during the read.
pub fn read_prepared<E: From<io::Error>>(
    path: &Path,
    compiler: ContentHash,
    target: &str,
    expected: ContentHash,
    allocate: impl FnOnce(u64) -> Result<Vec<u8>, E>,
) -> Result<Option<Vec<u8>>, E> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut bytes = allocate(len)?;
    file.read_exact(&mut bytes)?;
    if file.read(&mut [0])? != 0
        || hirsel_core_ids::prepared::digest(compiler, target, &bytes) != expected
    {
        return Ok(None);
    }
    Ok(Some(bytes))
}

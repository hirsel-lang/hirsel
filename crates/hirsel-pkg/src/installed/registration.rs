use super::{REGISTRATION as FILE, registration_roots};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::{BuildTarget, Target};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
};

const VERSION: u32 = 12;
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
        record: false,
        embedded: false,
    };

    pub const PROF_RECORDING: Self = Self {
        record: true,
        ..Self::PROF
    };

    pub const OBSERVED: Self = Self {
        observation: Observation::Observed,
        record: false,
        embedded: false,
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

#[derive(Default)]
pub struct Registration {
    pub prepared: BTreeMap<String, Vec<PreparedSelection>>,
    pub products: BTreeMap<String, PathBuf>,
    pub platform: BTreeMap<String, PlatformSelection>,
    pub runtimes: BTreeMap<(Flavour, String), PathBuf>,
    pub native_kits: Vec<NativeKitRow>,
    pub exec_helpers: BTreeMap<String, PathBuf>,
    /// Each linked target's recipe, relative to the root.
    pub links: BTreeMap<String, PathBuf>,
}

#[derive(Serialize, Deserialize)]
struct RegistrationFile {
    version: u32,
    source_targets: Vec<SourceTarget>,
    products: BTreeMap<String, PathBuf>,
    platform: BTreeMap<String, PlatformSelection>,
    prepared: BTreeMap<String, Vec<PreparedSelection>>,
    runtimes: Vec<RuntimeRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    native_kits: Vec<NativeKitRow>,
    exec_helpers: BTreeMap<String, PathBuf>,
    links: BTreeMap<String, PathBuf>,
}

/// Source discriminants follow table order. Runtime availability is recorded independently.
#[derive(Serialize, Deserialize, Eq, PartialEq)]
struct SourceTarget {
    triple: String,
    os: String,
    arch: String,
    layout: String,
}

fn source_targets() -> Vec<SourceTarget> {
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
struct RuntimeRow {
    target: String,
    #[serde(flatten)]
    flavour: Flavour,
    path: PathBuf,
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

fn check_native_kits(rows: &[NativeKitRow]) -> io::Result<()> {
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

impl Registration {
    pub fn select(&mut self, target: &str, selection: PreparedSelection) {
        let rows = self.prepared.entry(target.to_owned()).or_default();
        match rows.binary_search_by_key(&selection.image, |s| s.image) {
            Ok(at) => rows[at] = selection,
            Err(at) => rows.insert(at, selection),
        }
    }

    pub fn discover(executable: &Path) -> io::Result<Option<(PathBuf, Self)>> {
        hirsel_host_tools::require_named_compiler(executable)?;
        let directory = executable
            .parent()
            .ok_or_else(|| io::Error::other("compiler has no installation directory"))?;
        for root in registration_roots(directory) {
            if let Some(registration) = Self::read(root)? {
                return Ok(Some((root.to_path_buf(), registration)));
            }
        }
        Ok(None)
    }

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
        let mut runtimes = BTreeMap::new();
        for row in file.runtimes {
            check_runtime_slot(&row.target, row.flavour)?;
            if runtimes
                .insert((row.flavour, row.target), row.path)
                .is_some()
            {
                return Err(io::Error::other(
                    "duplicate runtime in core toolchain registration",
                ));
            }
        }
        Ok(Some(Self {
            products: file.products,
            platform: file.platform,
            prepared: file.prepared,
            runtimes,
            native_kits: file.native_kits,
            exec_helpers: file.exec_helpers,
            links: file.links,
        }))
    }

    pub fn write(self, root: &Path) -> io::Result<()> {
        check_native_kits(&self.native_kits)?;
        let file = RegistrationFile {
            version: VERSION,
            source_targets: source_targets(),
            products: self.products,
            platform: self.platform,
            prepared: self.prepared,
            native_kits: self.native_kits,
            runtimes: self
                .runtimes
                .into_iter()
                .map(|((flavour, target), path)| RuntimeRow {
                    target,
                    flavour,
                    path,
                })
                .collect(),
            exec_helpers: self.exec_helpers,
            links: self.links,
        };
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut temp, &file).map_err(io::Error::other)?;
        temp.write_all(b"\n")?;
        let (_, staged) = temp.into_parts();
        hirsel_durable_publish::durable_publish(&staged, &root.join(FILE))?;
        staged.keep()?;
        Ok(())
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

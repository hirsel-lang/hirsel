use hirsel_config_schema::install_layout::{REGISTRATION as FILE, registration_roots};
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
        check_runtime_rows(
            file.runtimes
                .iter()
                .map(|row| (row.flavour, row.target.as_str(), row.path.as_path())),
        )?;
        let runtimes = file
            .runtimes
            .into_iter()
            .map(|row| ((row.flavour, row.target), row.path))
            .collect();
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
        check_runtime_rows(
            self.runtimes
                .iter()
                .map(|((flavour, target), path)| (*flavour, target.as_str(), path.as_path())),
        )?;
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

#[cfg(test)]
mod laws {
    use super::*;

    const FLAVOURS: [Flavour; 7] = [
        Flavour::PLAIN,
        Flavour::RECORDING,
        Flavour::PROF,
        Flavour::PROF_RECORDING,
        Flavour::OBSERVED,
        Flavour::OBSERVED_RECORDING,
        Flavour::EMBEDDED,
    ];

    fn row(flavour: Flavour, target: Target, tag: &str) -> (Flavour, &'static str, PathBuf) {
        let triple = target.triple();
        let digest = ContentHash::of_bytes(format!("{triple}/{tag}").as_bytes());
        (flavour, triple, runtime_path(triple, digest))
    }

    fn inventory() -> Vec<(Flavour, &'static str, PathBuf)> {
        let mut rows = Vec::new();
        for target in Target::ALL {
            let desktop = match target {
                Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => true,
                Target::Aarch64Ios | Target::Aarch64IosSim => false,
            };
            for (n, flavour) in FLAVOURS.into_iter().enumerate() {
                if !desktop && flavour != Flavour::EMBEDDED {
                    continue;
                }
                rows.push(row(flavour, target, &format!("base{n}")));
            }
        }
        rows
    }

    fn check(rows: &[(Flavour, &'static str, PathBuf)]) -> Result<(), String> {
        check_runtime_rows(rows.iter().map(|(f, t, p)| (*f, *t, p.as_path())))
            .map_err(|e| e.to_string())
    }

    #[test]
    fn the_full_inventory_registers_and_each_broken_row_is_refused() {
        let rows = inventory();
        assert_eq!(rows.len(), 23);
        assert_eq!(check(&rows), Ok(()));

        let darwin = Target::Aarch64Darwin;
        let ios = Target::Aarch64Ios;

        let mut aliased = rows.clone();
        let first = aliased
            .iter()
            .position(|(f, t, _)| *f == Flavour::PLAIN && *t == darwin.triple())
            .unwrap();
        let second = aliased
            .iter()
            .position(|(f, t, _)| *f == Flavour::RECORDING && *t == darwin.triple())
            .unwrap();
        aliased[second].2 = aliased[first].2.clone();
        assert!(
            check(&aliased)
                .unwrap_err()
                .starts_with("one runtime archive registered under two slots")
        );

        let mut duplicated = rows.clone();
        duplicated.push(row(Flavour::PLAIN, darwin, "again"));
        assert_eq!(
            check(&duplicated),
            Err("duplicate runtime in core toolchain registration".into())
        );

        let mut misplaced = rows.clone();
        misplaced[0].2 = Path::new("runtime")
            .join(misplaced[0].1)
            .join("libhirsel_core_rt.a");
        assert!(
            check(&misplaced)
                .unwrap_err()
                .ends_with("<digest>/libhirsel_core_rt.a")
        );

        let mut cross_target = rows.clone();
        let linux = Target::X86_64Linux.triple();
        let linux = cross_target
            .iter()
            .position(|(_, t, _)| *t == linux)
            .unwrap();
        cross_target[linux].2 = runtime_path(darwin.triple(), ContentHash::of_bytes(b"elsewhere"));
        assert!(
            check(&cross_target)
                .unwrap_err()
                .ends_with("<digest>/libhirsel_core_rt.a")
        );

        let mut ios_plain = rows;
        ios_plain.push(row(Flavour::PLAIN, ios, "plain"));
        assert_eq!(
            check(&ios_plain),
            Err("iOS targets have only an embed runtime slot".into())
        );
    }
}

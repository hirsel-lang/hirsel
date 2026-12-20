use crate::{ForeignThread, PackageId, Sha256Digest};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ModuleSource {
    pub file: PathBuf,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_path: Option<String>,
    pub modules: Vec<String>,
    pub signatures: bool,
    #[serde(default)]
    pub foreign: Option<Containment>,
    #[serde(skip)]
    pub captured: Option<CapturedSource>,
}

#[derive(Clone, Debug)]
pub struct CapturedSource {
    pub bytes: bytes::Bytes,
    pub name: Option<String>,
    pub on_disk: bool,
    pub test: bool,
}

impl ModuleSource {
    pub fn read(&self) -> std::io::Result<bytes::Bytes> {
        match &self.captured {
            Some(captured) => Ok(captured.bytes.clone()),
            None => std::fs::read(&self.file).map(bytes::Bytes::from),
        }
    }
}
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PackageManifest {
    pub package: PackageId,
    #[serde(default)]
    pub comptime: crate::ComptimeEnvelope,
    pub sources: Vec<ModuleSource>,
    pub dependencies: Vec<PackageId>,
    #[serde(skip)]
    pub namespace: Option<PackageNamespace>,
    /// True only for toolchain-supplied core packages or explicit `--inputs` manifests;
    /// never for `hirsel.hcfg` members or published archives.
    #[serde(default)]
    pub toolchain: bool,
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct PackageNamespace {
    #[serde(default)]
    pub version: Option<String>,
    /// Consumer policy; excluded from package content, images and compiler keys.
    #[serde(skip)]
    pub authority: Vec<(PackageId, String, u32)>,
    /// Request-only publication identity; excluded from images and checker keys.
    #[serde(skip)]
    pub root: Option<crate::ContentHash>,
    pub foreign: crate::ContentHash,
    pub published_sources: Option<crate::ContentHash>,
    #[serde(default)]
    pub aliases: std::collections::BTreeMap<String, PackageId>,
    #[serde(skip)]
    pub test_aliases: std::collections::BTreeSet<String>,

    #[serde(skip)]
    pub foreign_inputs: std::collections::BTreeMap<Vec<String>, ForeignModuleCapture>,
    /// Excluded from canonical library content.
    #[serde(skip)]
    pub program_exports: std::collections::BTreeMap<String, ProgramExport>,
    /// Excluded from canonical library content; published copies and dependencies never carry it.
    #[serde(skip)]
    pub host_functions: Vec<(String, Vec<crate::DefPath>)>,
    #[serde(skip)]
    pub driver: Option<DriverProgram>,
    #[serde(skip)]
    pub open_alias: Option<String>,
    #[serde(skip)]
    pub stated_loops: bool,
    /// The package header's checked field bounds (LANG-22), in canonical key order.
    /// Signed library content: a published copy carries them.
    #[serde(default)]
    pub bounds: Vec<crate::field_bounds::FieldBoundDecl>,
}

/// A selected program's driver as its check reads it: the entry choice, the
/// driver's exports and the client functions its producer and protocol
/// references may resolve to, each in resolution order.
#[derive(Clone, Debug, serde::Serialize)]
pub struct DriverProgram {
    /// The driver's manifest label, for diagnostics.
    pub label: String,
    pub entry: DriverProgramEntry,
    /// Each Host export by key.
    pub host: std::collections::BTreeMap<String, crate::DefPath>,
    /// Each Public export by key.
    pub public: std::collections::BTreeMap<String, crate::DefPath>,
    /// Each protocol reference's candidate client functions, by key.
    pub references: std::collections::BTreeMap<String, Vec<crate::DefPath>>,
    /// The content root of the package the protocol's provider alias resolved
    /// to, when the driver declares a protocol.
    pub provider_root: Option<[u8; 32]>,
}

/// A driver's one entry choice (DRV-3).
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub enum DriverProgramEntry {
    /// The driver's process entry is the program's entry.
    Process,
    /// The Host export `key` is the primary launch phase, paired with the
    /// client producer that resolves first among `produce`, if any.
    Hosted {
        key: String,
        produce: Option<Vec<crate::DefPath>>,
    },
    /// Host and Public exports only.
    ExportsOnly,
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct ProgramExport {
    pub path: crate::DefPath,
    pub role: ProgramExportRole,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize)]
pub enum ProgramExportRole {
    Replay,
    Publish,
}
#[derive(Clone, Debug)]
pub struct ForeignArchiveCapture {
    pub path: String,
    pub pin: Sha256Digest,
    pub system: Vec<String>,
    pub bytes: std::sync::Arc<[u8]>,
}

#[derive(Clone, Debug)]
pub enum ForeignCode {
    Native {
        thread: crate::ForeignThread,
        archives: std::collections::BTreeMap<String, ForeignArchiveCapture>,
    },
    Wasm {
        binding: crate::WasmBinding,
        module: ForeignArchiveCapture,
        imports: std::collections::BTreeMap<String, Vec<String>>,
    },
}

#[derive(
    Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Containment {
    Native(ForeignThread),
    Wasm(crate::Instances),
}

#[derive(Clone, Debug)]
pub struct ForeignModuleCapture {
    pub symbols: String,
    pub code: ForeignCode,
}

impl ForeignModuleCapture {
    pub fn containment(&self) -> Containment {
        match self.code {
            ForeignCode::Native { thread, .. } => Containment::Native(thread),
            ForeignCode::Wasm { ref binding, .. } => Containment::Wasm(binding.instances),
        }
    }

    pub fn archives(&self) -> Option<&std::collections::BTreeMap<String, ForeignArchiveCapture>> {
        match &self.code {
            ForeignCode::Native { archives, .. } => Some(archives),
            ForeignCode::Wasm { .. } => None,
        }
    }
}

fn source_entries(
    dir: &Path,
    exclude_tests: bool,
) -> std::io::Result<Vec<(std::fs::DirEntry, bool)>> {
    let mut entries = std::fs::read_dir(dir)?.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    let mut selected = Vec::new();
    for entry in entries {
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if !exclude_tests || entry.file_name() != "tests" {
                selected.push((entry, true));
            }
        } else if entry.path().extension().is_some_and(|x| x == "hirsel")
            && (kind.is_file() || (kind.is_symlink() && entry.path().metadata()?.is_file()))
        {
            selected.push((entry, false));
        }
    }
    Ok(selected)
}

impl PackageManifest {
    pub fn directory(root: &Path, package: PackageId, signatures: bool) -> std::io::Result<Self> {
        fn walk(
            root: &Path,
            dir: &Path,
            out: &mut Vec<ModuleSource>,
            signatures: bool,
            library: bool,
        ) -> std::io::Result<()> {
            let exclude_tests = library && dir == root;
            let entries = source_entries(dir, exclude_tests)?;
            for (entry, directory) in entries {
                let path = entry.path();
                if directory {
                    walk(root, &path, out, signatures, library)?;
                } else {
                    let relative = path
                        .strip_prefix(root)
                        .expect("walk stays under root")
                        .with_extension("");
                    let modules = relative
                        .components()
                        .map(|c| {
                            c.as_os_str().to_str().map(str::to_owned).ok_or_else(|| {
                                std::io::Error::new(
                                    std::io::ErrorKind::InvalidData,
                                    "module path is not UTF-8",
                                )
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    out.push(ModuleSource {
                        foreign: None,
                        captured: None,
                        package_path: None,
                        file: path,
                        modules,
                        signatures,
                    });
                }
            }
            Ok(())
        }
        let mut sources = vec![];
        walk(root, root, &mut sources, signatures, package.name == "core")?;
        Ok(Self {
            package,
            sources,
            dependencies: vec![],
            namespace: None,
            toolchain: false,
            comptime: Default::default(),
        })
    }
}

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
    pub fn disk(file: PathBuf, modules: Vec<String>, signatures: bool) -> Self {
        Self {
            file,
            modules,
            signatures,
            package_path: None,
            foreign: None,
            captured: None,
        }
    }

    pub fn disk_path(&self) -> Option<&Path> {
        self.captured
            .as_ref()
            .is_none_or(|source| source.on_disk)
            .then_some(self.file.as_path())
    }

    pub fn read(&self) -> std::io::Result<bytes::Bytes> {
        match &self.captured {
            Some(captured) => Ok(captured.bytes.clone()),
            None => std::fs::read(&self.file).map(bytes::Bytes::from),
        }
    }
    pub fn name(&self, manifest: Option<&Path>) -> std::io::Result<Option<String>> {
        if let Some(name) = self
            .captured
            .as_ref()
            .and_then(|capture| capture.name.as_ref())
        {
            return Ok(Some(name.clone()));
        }
        manifest
            .map(|root| manifest_name(root, &self.file))
            .transpose()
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

impl DriverProgram {
    /// Whether the driver has a process entry a direct run may start.
    pub fn runs_process(&self) -> bool {
        self.entry == DriverProgramEntry::Process
    }

    /// Every function a linked release of this driver may name: each export
    /// and every candidate of its producer and protocol references.
    pub fn candidates(&self) -> std::collections::BTreeSet<&crate::DefPath> {
        let produce = match &self.entry {
            DriverProgramEntry::Hosted {
                produce: Some(paths),
                ..
            } => &paths[..],
            _ => &[],
        };
        (self.host.values())
            .chain(self.public.values())
            .chain(self.references.values().flatten())
            .chain(produce)
            .collect()
    }

    /// The candidates the driver calls only inside its host process: every
    /// producer and protocol reference candidate that is not itself a Host or
    /// Public export. Their results never leave the process, so they are no
    /// PACK-14 host outputs; each Host and Public export is one.
    pub fn in_process(&self) -> std::collections::BTreeSet<&crate::DefPath> {
        let exported: std::collections::BTreeSet<_> =
            self.host.values().chain(self.public.values()).collect();
        let mut candidates = self.candidates();
        candidates.retain(|path| !exported.contains(path));
        candidates
    }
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

impl Containment {
    pub fn name(self) -> &'static str {
        match self {
            Self::Native(_) => "Native",
            Self::Wasm(_) => "Wasm",
        }
    }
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

    pub fn thread(&self) -> crate::ForeignThread {
        match self.code {
            ForeignCode::Native { thread, .. } => thread,
            ForeignCode::Wasm { .. } => crate::ForeignThread::Any,
        }
    }

    pub fn archives(&self) -> Option<&std::collections::BTreeMap<String, ForeignArchiveCapture>> {
        match &self.code {
            ForeignCode::Native { archives, .. } => Some(archives),
            ForeignCode::Wasm { .. } => None,
        }
    }

    pub fn binding(&self) -> Option<&crate::WasmBinding> {
        match &self.code {
            ForeignCode::Wasm { binding, .. } => Some(binding),
            _ => None,
        }
    }

    pub fn wasm(&self) -> Option<&ForeignArchiveCapture> {
        match &self.code {
            ForeignCode::Native { .. } => None,
            ForeignCode::Wasm { module, .. } => Some(module),
        }
    }

    pub fn imports(&self) -> Option<&std::collections::BTreeMap<String, Vec<String>>> {
        match &self.code {
            ForeignCode::Native { .. } => None,
            ForeignCode::Wasm { imports, .. } => Some(imports),
        }
    }
}

#[cfg(unix)]
pub fn source_directory_stamp(dir: &Path, exclude_tests: bool) -> crate::input_watch::Stamp {
    source_entries(dir, exclude_tests, false).map_or_else(
        |error| watch_read_error(&error),
        |entries| source_entries_stamp(&entries),
    )
}

#[cfg(unix)]
fn watch_read_error(error: &std::io::Error) -> crate::input_watch::Stamp {
    use crate::input_watch::Stamp;
    if matches!(
        error.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    ) {
        Stamp::Missing
    } else {
        Stamp::Unreadable
    }
}

#[cfg(unix)]
fn source_entries_stamp(entries: &[(std::fs::DirEntry, bool)]) -> crate::input_watch::Stamp {
    use std::os::unix::ffi::OsStrExt;
    let names = entries.iter().map(|(entry, directory)| {
        let mut bytes = vec![u8::from(*directory)];
        bytes.extend(entry.file_name().as_bytes());
        bytes
    });
    let names: Vec<_> = names.collect();
    crate::input_watch::Stamp::Content(crate::ContentHash::of_parts(
        "hirsel.watch-directory.v1",
        names.iter().map(Vec::as_slice),
    ))
}

fn source_entries(
    dir: &Path,
    exclude_tests: bool,
    _record: bool,
) -> std::io::Result<Vec<(std::fs::DirEntry, bool)>> {
    let list = || {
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
    };
    let entries = list();
    #[cfg(unix)]
    if _record {
        use crate::input_watch::{self, Kind};
        input_watch::record(dir, Kind::Directory { exclude_tests }, || {
            entries
                .as_ref()
                .map_or_else(watch_read_error, |entries| source_entries_stamp(entries))
        });
    }
    entries
}

impl PackageManifest {
    pub fn source_identity(
        &self,
        source: &ModuleSource,
        manifest_name: Option<&str>,
    ) -> std::io::Result<String> {
        const MAPPED: &str = "@module";
        let toolchain = self.toolchain
            || self.package.package_is("std", "1")
            || self.package.package_is("core", "1");
        let relative = source
            .package_path
            .as_deref()
            .or_else(|| {
                manifest_name.filter(|path| {
                    !toolchain
                        && crate::source::relative(path)
                        && path.split('/').next() != Some(MAPPED)
                })
            })
            .map(str::to_owned)
            .or_else(|| {
                // Loose inputs outside the manifest have no physical package
                // root. Keep every module component in their logical path.
                let file = source.file.file_name()?.to_str()?;
                let mut path: Vec<_> = source.modules.iter().map(String::as_str).collect();
                if path
                    .last()
                    .is_some_and(|module| file.strip_suffix(".hirsel") == Some(*module))
                {
                    return Some(format!("{}.hirsel", path.join("/")));
                }
                // The prefix keeps mapped files distinct from directory paths.
                path.insert(0, MAPPED);
                path.push(file);
                Some(path.join("/"))
            })
            .filter(|path| crate::source::relative(path))
            .ok_or_else(|| std::io::Error::other("source has no package-relative path"))?;
        let name = crate::source::name(&self.package, &relative, toolchain);
        crate::source::split(&name)
            .ok_or_else(|| std::io::Error::other("source has no logical package identity"))?;
        Ok(name)
    }

    pub fn mapped(
        root: &Path,
        package: PackageId,
        mapping: Vec<(String, String)>,
        signatures: bool,
        dependencies: Vec<PackageId>,
    ) -> Self {
        let sources = mapping
            .into_iter()
            .map(|(path, module)| ModuleSource {
                file: root.join(&path),
                package_path: Some(path),
                modules: module.split('.').map(str::to_owned).collect(),
                signatures,
                foreign: None,
                captured: None,
            })
            .collect();
        Self {
            package,
            sources,
            dependencies,
            namespace: None,
            toolchain: false,
            comptime: Default::default(),
        }
    }

    pub fn directory(root: &Path, package: PackageId, signatures: bool) -> std::io::Result<Self> {
        fn walk(
            root: &Path,
            dir: &Path,
            out: &mut Vec<ModuleSource>,
            signatures: bool,
            library: bool,
        ) -> std::io::Result<()> {
            let exclude_tests = library && dir == root;
            let entries = source_entries(dir, exclude_tests, true)?;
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

pub fn short_name(package: &str) -> &str {
    package.rsplit('/').next().unwrap_or(package)
}

impl PackageManifest {
    pub fn aliases<'a>(&'a self, dependency: &'a PackageId) -> Vec<&'a str> {
        let aliases: Vec<&str> = self
            .namespace
            .iter()
            .flat_map(|namespace| &namespace.aliases)
            .filter(|(_, bound)| *bound == dependency)
            .map(|(alias, _)| alias.as_str())
            .collect();
        if aliases.is_empty() {
            vec![short_name(&dependency.name)]
        } else {
            aliases
        }
    }
}

/// Slash-separated path relative to `root`; canonicalized first so relative inputs agree.
pub fn manifest_name(root: &Path, file: &Path) -> std::io::Result<String> {
    use std::path::Component;
    let (root, file) = (std::path::absolute(root)?, std::path::absolute(file)?);
    let normal = |p: &Path| -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for c in p.components() {
            match c {
                Component::ParentDir => drop(out.pop()),
                Component::Normal(s) => out.push(s.to_string_lossy().into_owned()),
                _ => {}
            }
        }
        out
    };
    let (root, file) = (normal(&root), normal(&file));
    let shared = root.iter().zip(&file).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; root.len() - shared];
    parts.extend(file[shared..].iter().map(String::as_str));
    Ok(parts.join("/"))
}

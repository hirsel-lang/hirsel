use super::{Error, Selection};
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_pkg::{
    package_content::ForeignCode,
    package_dir::{MANIFEST, TestRuns},
    package_files::{WalkError, open_directory, walk},
    package_manifest::SourceLocation,
    package_workspace::{Edge, Workspace},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::LazyLock;

pub(super) const VERSION: u32 = 2;
pub(super) const FILES: usize = 8192;
pub(super) const BYTES: usize = 32 << 20;
pub(super) const HEADER: usize = 2 << 20;
pub(super) const WIRE_BYTES: usize = 4 + HEADER + BYTES;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.remote-test-snapshot-plan.v1",
                include_bytes!(concat!("../../../remote-test-snapshot-plan.", "ir")),
                include_bytes!(concat!("../../../remote-test-snapshot-plan.", "digest")),
            )
            .expect("sealed remote test snapshot plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("remote test snapshot input");
    read_fixed(&PROGRAM(bytes).expect("remote test snapshot worker"))
        .expect("sealed remote test snapshot reply")
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Input {
    pub version: u32,
    pub checker: String,
    pub member: String,
    pub options: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<hirsel_core_ids::CodegenProfile>,
    pub failed: Option<Vec<Selection>>,
    pub fixtures: BTreeSet<String>,
    pub directories: BTreeSet<String>,
    pub files: Vec<Entry>,
}

#[derive(Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Entry {
    pub path: String,
    pub bytes: usize,
    pub digest: String,
}

pub(super) struct Encoded {
    pub body: Vec<u8>,
    pub id: String,
}

#[derive(Default, Eq, PartialEq)]
pub(super) struct Files {
    size: usize,
    files: BTreeMap<String, Vec<u8>>,
    versions: BTreeMap<String, Version>,
    directories: BTreeSet<String>,
    visited: usize,
}

#[derive(Eq, PartialEq)]
struct Version(u64, u64, u64, (i64, i64), (i64, i64));

impl From<Metadata> for Version {
    fn from(f: Metadata) -> Self {
        Self(
            f.dev(),
            f.ino(),
            f.len(),
            (f.mtime(), f.mtime_nsec()),
            (f.ctime(), f.ctime_nsec()),
        )
    }
}

impl Files {
    fn insert(&mut self, path: String, bytes: Vec<u8>) -> Result<(), Error> {
        let existing = self.files.get(&path);
        let next: u64 = call::<Result<u64, String>>((
            2u8,
            self.files.len() as u64,
            self.size as u64,
            &path,
            bytes.len() as u64,
            existing.is_some(),
            existing.is_some_and(|prev| prev == &bytes),
        ))?;
        if existing.is_none() {
            self.size = next as usize;
            self.files.insert(path, bytes);
        }
        Ok(())
    }

    fn read(
        &mut self,
        dir: &File,
        rel: &Path,
        wire: String,
        expected: Option<&[u8]>,
    ) -> Result<(), Error> {
        let (mut file, _) = walk(dir, rel).and_then(|f| f.reader()).map_err(|e| {
            format!(
                "snapshot {}: {}",
                rel.display(),
                e.explain("declared tree", "a regular file")
            )
        })?;
        let limit = expected.map_or(BYTES - self.size, <[u8]>::len);
        let before = Version::from(file.metadata()?);
        let mut bytes = Vec::new();
        (&mut file).take(limit as u64 + 1).read_to_end(&mut bytes)?;
        if bytes.len() > limit
            || Version::from(file.metadata()?) != before
            || expected.is_some_and(|exp| bytes != exp)
        {
            return Err("a remote test snapshot input changed or exceeds its byte limit".into());
        }
        if self.versions.get(&wire).is_some_and(|prev| prev != &before) {
            return Err("a remote test snapshot input changed during capture".into());
        }
        self.versions.insert(wire.clone(), before);
        self.insert(wire, bytes)
    }

    fn tree(&mut self, root: &File, prefix: &str, here: &Path, fixture: bool) -> Result<(), Error> {
        use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, openat, statat};
        use std::os::unix::ffi::OsStrExt;
        self.visited += 1;
        if self.visited > 4 * FILES {
            return Err("remote test snapshot exceeds its discovery limit".into());
        }
        let directory = walk(root, here)
            .and_then(|e| e.directory())
            .map_err(|e| e.explain("declared tree", "a directory"))?;
        let listing = openat(
            &directory,
            ".",
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
            Mode::empty(),
        )?;
        for item in Dir::new(listing)? {
            let item = item?;
            let name = item.file_name().to_bytes();
            if matches!(name, b"." | b"..") {
                continue;
            }
            self.visited += 1;
            if self.visited > 4 * FILES {
                return Err("remote test snapshot exceeds its discovery limit".into());
            }
            let name = std::ffi::OsStr::from_bytes(name);
            let path = here.join(name);
            let kind = FileType::from_raw_mode(
                statat(&directory, name, AtFlags::SYMLINK_NOFOLLOW)?.st_mode,
            );
            if kind == FileType::Directory {
                let name = text(&path)?;
                relative(name)?;
                if fixture {
                    self.directories.insert(format!("{prefix}/{name}"));
                }
                self.tree(root, prefix, &path, fixture)?;
            } else if fixture || path.extension().is_some_and(|ext| ext == "hirsel") {
                if fixture && kind != FileType::RegularFile {
                    return Err("remote test fixtures require regular files and directories".into());
                }
                self.read(root, &path, format!("{prefix}/{}", text(&path)?), None)?;
            }
        }
        Ok(())
    }

    pub(super) fn capture(
        scope: &Path,
        fixtures: &BTreeMap<String, &Path>,
    ) -> Result<(Self, String), Error> {
        let names: Vec<&str> = fixtures.keys().map(String::as_str).collect();
        call::<Result<(), String>>((4u8, names))?;
        let mut files = Self::default();
        let member =
            if let Some(mut ws) = Workspace::discover_remote_test(scope, None, FILES, BYTES)? {
                ws.include_test_dependencies()?;
                files.workspace(&ws, fixtures)?
            } else {
                files.tree(&open_directory(scope)?, "workspace", Path::new(""), false)?;
                String::new()
            };
        for (name, path) in fixtures {
            let dir = open_directory(&fs::canonicalize(path)?)?;
            files.tree(&dir, &format!("fixtures/{name}"), Path::new(""), true)?;
        }
        Ok((files, member))
    }

    fn workspace(
        &mut self,
        ws: &Workspace,
        fixtures: &BTreeMap<String, &Path>,
    ) -> Result<String, Error> {
        let manifest = ws
            .captured_manifest(&ws.root)?
            .ok_or("remote test workspace has no root manifest")?;
        self.read(
            &ws.root,
            Path::new(MANIFEST),
            format!("workspace/{MANIFEST}"),
            Some(&manifest.bytes),
        )?;
        let lock = hirsel_pkg_registry::package_lock::Lock::workspace_name(ws, true);
        if !matches!(walk(&ws.root, Path::new(lock)), Err(WalkError::Missing)) {
            self.read(&ws.root, Path::new(lock), format!("workspace/{lock}"), None)?;
        }
        for member in ws.members.values() {
            if let Some(tests) = &member.package.tests {
                let mut runs = TestRuns::from_config(tests, &member.manifest_path)?;
                runs.try_grants(|g| {
                    super::worker::validate_grants(g, |n| fixtures.contains_key(n))
                })?;
            }
            let path = member.manifest_path.strip_prefix(&ws.directory)?;
            let declared = path.parent().ok_or("member has no parent")?;
            if declared != member.directory {
                return Err(
                    "remote tests require workspace members without directory aliases".into(),
                );
            }
            let dir = walk(&ws.root, declared)
                .and_then(|e| e.directory())
                .map_err(|e| e.explain("workspace", "a member directory"))?;
            let manifest = ws
                .captured_manifest(&dir)?
                .ok_or("workspace member changed during snapshot capture")?;
            self.read(
                &ws.root,
                path,
                format!("workspace/{}", text(path)?),
                Some(&manifest.bytes),
            )?;
            let mut add = |name: &str, bytes: &[u8]| {
                let p = declared.join(name);
                self.read(
                    &ws.root,
                    &p,
                    format!("workspace/{}", text(&p)?),
                    Some(bytes),
                )
            };
            for (name, source) in member.content.files.iter().chain(&member.tests) {
                add(name, &source.bytes)?;
            }
            for case in &member.refusal_cases {
                add(&case.path, &case.bytes)?;
            }
            for module in member.content.foreign.values() {
                match &module.code {
                    ForeignCode::Native { archives, .. } => {
                        for row in archives.values() {
                            add(&row.path, &row.bytes)?;
                        }
                    }
                    ForeignCode::Wasm { module: row, .. } => add(&row.path, &row.bytes)?,
                }
            }
        }
        let archives: BTreeSet<_> = ws
            .members
            .values()
            .flat_map(|m| m.edges.values())
            .filter_map(|e| match e {
                Edge::Published(_, Some(SourceLocation::Archive(p))) => Some(p),
                _ => None,
            })
            .chain(ws.selections.values().filter_map(|(_, s)| match s {
                Some(SourceLocation::Archive(p)) => Some(p),
                _ => None,
            }))
            .collect();
        for path in archives {
            self.read(&ws.root, Path::new(path), format!("workspace/{path}"), None)?;
        }
        Ok(text(&ws.members[ws.selected()?].directory)?.to_owned())
    }

    pub(super) fn encode(
        self,
        checker: String,
        member: String,
        options: Vec<String>,
        goal: Option<hirsel_core_ids::CodegenProfile>,
        failed: Option<Vec<Selection>>,
        fixtures: BTreeSet<String>,
    ) -> Result<Encoded, Error> {
        let files = self
            .files
            .iter()
            .map(|(path, bytes)| Entry {
                path: path.clone(),
                bytes: bytes.len(),
                digest: ContentHash::of_bytes(bytes).to_string(),
            })
            .collect();
        let request = Input {
            version: VERSION,
            checker,
            member,
            options,
            goal,
            failed,
            fixtures,
            directories: self.directories,
            files,
        };
        request.validate()?;
        let header = serde_json::to_vec(&request)?;
        call::<Result<(), String>>((5u8, header.len() as u64))?;
        let mut body = Vec::with_capacity(4 + header.len() + self.size);
        body.extend_from_slice(&(header.len() as u32).to_be_bytes());
        body.extend_from_slice(&header);
        for bytes in self.files.into_values() {
            body.extend(bytes);
        }
        Ok(Encoded {
            body,
            id: ContentHash::of_bytes(&header).to_string(),
        })
    }
}

impl Input {
    pub(super) fn materialize(root: &Path, mut body: impl Read) -> Result<(Self, String), Error> {
        let mut length = [0; 4];
        body.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length) as usize;
        call::<Result<(), String>>((5u8, length as u64))?;
        let mut header = vec![0; length];
        body.read_exact(&mut header)?;
        let request: Self = serde_json::from_slice(&header)?;
        request.validate()?;
        let workspace = root.join("workspace");
        fs::create_dir(&workspace)?;
        for fixture in &request.fixtures {
            fs::create_dir_all(root.join("fixtures").join(fixture))?;
        }
        for directory in &request.directories {
            fs::create_dir_all(root.join(directory))?;
        }
        for entry in &request.files {
            let mut bytes = vec![0; entry.bytes];
            body.read_exact(&mut bytes)?;
            if ContentHash::of_bytes(&bytes).to_string() != entry.digest {
                return Err("remote test snapshot digest mismatch".into());
            }
            let path = root.join(&entry.path);
            fs::create_dir_all(path.parent().ok_or("invalid snapshot path")?)?;
            File::create_new(path)?.write_all(&bytes)?;
        }
        if body.read(&mut [0])? != 0 {
            return Err("remote test snapshot has trailing bytes".into());
        }
        if !workspace.join(&request.member).is_dir() {
            return Err("remote test snapshot is missing its selected member".into());
        }
        Ok((request, ContentHash::of_bytes(&header).to_string()))
    }

    pub(super) fn validate(&self) -> Result<(), Error> {
        let fixtures: Vec<&str> = self.fixtures.iter().map(String::as_str).collect();
        let directories: Vec<&str> = self.directories.iter().map(String::as_str).collect();
        let files: Vec<(&str, u64)> = self
            .files
            .iter()
            .map(|e| (e.path.as_str(), e.bytes as u64))
            .collect();
        call::<Result<(), String>>((
            3u8,
            u64::from(self.version),
            &self.checker,
            &self.member,
            fixtures,
            directories,
            files,
        ))?;
        Ok(())
    }
}

fn text(path: &Path) -> Result<&str, Error> {
    path.to_str()
        .ok_or_else(|| "remote test snapshot path must be UTF-8".into())
}

pub(super) fn relative(path: &str) -> io::Result<()> {
    call::<Result<(), String>>((0u8, path)).map_err(io::Error::other)
}

pub(super) fn binding(name: &str) -> io::Result<()> {
    call::<Result<(), String>>((1u8, name)).map_err(io::Error::other)
}

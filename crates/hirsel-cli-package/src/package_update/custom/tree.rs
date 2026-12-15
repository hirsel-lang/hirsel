use super::*;
use std::fs::{File, Permissions};
use std::io::Read;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::sync::Arc;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Blob {
    pub bytes: Arc<[u8]>,
    pub mode: u32,
}

impl Blob {
    pub fn describe(&self) -> Value {
        json!({"root":digest(&self.bytes),"mode":format!("{:o}", self.mode)})
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Tree(pub BTreeMap<String, Blob>);

impl Tree {
    pub fn read(path: &Path, limit: u64) -> Result<Self> {
        let mut tree = Self::default();
        tree.visit(path, "", &mut { limit }, 0)?;
        Ok(tree)
    }

    fn visit(&mut self, path: &Path, prefix: &str, left: &mut u64, depth: usize) -> Result<()> {
        if depth > 64 {
            return Err("The input directory is too deep.".into());
        }
        let directory = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
            .open(path)
            .map_err(|e| {
                format!(
                    "Cannot open {} ({e}). Supply complete source.",
                    path.display()
                )
            })?;
        for entry in fs::read_dir(hirsel_host_tools::fd_path(&directory)?)? {
            let entry = entry?;
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "File names must be UTF-8.")?;
            if name == ".git" && depth == 0 {
                continue;
            }
            let key = format!("{prefix}{name}");
            let kind = entry.file_type()?;
            if name.eq_ignore_ascii_case(".git") || name.starts_with(".hirsel-package-") {
                return Err(format!(
                    "Remove nested Git metadata or finish the pending package operation at {key:?}."
                )
                .into());
            }
            *left = left
                .checked_sub(128 + key.len() as u64)
                .ok_or("Input storage budget exhausted.")?;
            if kind.is_dir() {
                self.visit(&entry.path(), &format!("{key}/"), left, depth + 1)?;
            } else if kind.is_file() {
                let f = File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(entry.path())?;
                let meta = f.metadata()?;
                if !meta.is_file() {
                    return Err("Input changed during capture.".into());
                }
                let mut bytes = vec![];
                f.take(left.saturating_add(1)).read_to_end(&mut bytes)?;
                *left = left
                    .checked_sub(bytes.len() as u64)
                    .ok_or("Input storage budget exhausted.")?;
                self.0.insert(
                    key,
                    Blob {
                        bytes: bytes.into(),
                        mode: meta.permissions().mode() & 0o777,
                    },
                );
            } else {
                return Err(format!("Expected an ordinary file or directory at {key:?}.").into());
            }
        }
        Ok(())
    }

    pub fn root(&self) -> String {
        let entries: BTreeMap<_, _> = self.0.iter().map(|(k, f)| (k, f.describe())).collect();
        digest(&serde_json::to_vec(&entries).expect("file identities serialize"))
    }

    pub fn sub(&self, dir: &str) -> Self {
        let prefix = format!("{dir}/");
        Self(
            self.0
                .iter()
                .filter_map(|(k, f)| Some((k.strip_prefix(&prefix)?.to_owned(), f.clone())))
                .collect(),
        )
    }

    pub fn replace(&mut self, dir: &str, tree: &Self) {
        let prefix = format!("{dir}/");
        self.0.retain(|key, _| !key.starts_with(&prefix));
        self.0.extend(
            tree.0
                .iter()
                .map(|(k, v)| (format!("{prefix}{k}"), v.clone())),
        );
    }

    pub fn put(&mut self, name: &str, bytes: impl Into<Vec<u8>>) {
        let mode = self.0.get(name).map_or(0o644, |v| v.mode);
        self.0.insert(
            name.into(),
            Blob {
                mode,
                bytes: bytes.into().into(),
            },
        );
    }

    pub fn bytes(&self, name: &str) -> Result<&[u8]> {
        self.0.get(name).map(|v| v.bytes.as_ref()).ok_or_else(|| {
            format!("Missing {name:?}. Supply complete source and private checks.").into()
        })
    }

    pub fn write(&self, dir: &Path) -> Result<()> {
        for (key, file) in &self.0 {
            let path = dir.join(key);
            fs::create_dir_all(path.parent().ok_or("Missing parent.")?)?;
            fs::write(&path, &file.bytes)?;
            fs::set_permissions(path, Permissions::from_mode(file.mode))?;
        }
        Ok(())
    }

    pub fn publish(&self, output: &Path, inputs: &[&Path]) -> Result<()> {
        let target = std::path::absolute(output)?;
        let parent = target
            .parent()
            .ok_or("Expected a new directory.")?
            .canonicalize()?;
        for input in inputs {
            if parent.starts_with(input.canonicalize()?) {
                return Err("Choose an output outside the inputs.".into());
            }
        }
        let stage = tempfile::tempdir_in(parent)?;
        self.write(stage.path())?;
        hirsel_durable_publish::durable_publish_new(stage.path(), &target)?;
        Ok(())
    }

    pub fn changed(&self, other: &Self) -> BTreeSet<String> {
        self.0
            .keys()
            .chain(other.0.keys())
            .filter(|k| self.0.get(*k) != other.0.get(*k))
            .cloned()
            .collect()
    }

    pub fn diff(&self, other: &Self) -> Vec<Value> {
        self.changed(other).into_iter().map(|path| {
            let before = self.0.get(&path);
            let after = other.0.get(&path);
            let describe = |blob: &Blob| {
                let mut v = blob.describe();
                v["text"] = json!(std::str::from_utf8(&blob.bytes).ok());
                v
            };
            json!({"path":path,"before":before.map(describe),"after":after.map(describe),"coverage":"unproven"})
        }).collect()
    }
}

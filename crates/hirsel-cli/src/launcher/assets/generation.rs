//! Immutable asset generations and the links a start makes to them (see [`super`]).
use super::{
    LINKED, copy_hashed, generations_dir, make_tree_readonly, make_tree_writable,
    reject_symlinks_under, validate_roots, validate_workdir,
};
use crate::launcher::session::Attempt;
use hirsel_core_ids::hex;
use hirsel_host_tools::{durable_publish, durable_publish_new, sync_dir};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, symlink};
use std::path::{Path, PathBuf};

/// What a generation serves.
struct GenerationManifest {
    roots: Vec<String>,
}

/// Build the generation `files` describes and publish it, answering its digest. A
/// generation already published under that digest is the same bytes, so it stands.
pub(super) fn materialize(
    blobs_dir: &Path,
    generations_dir: &Path,
    attempt: Attempt,
    roots: &[String],
    files: &[(String, [u8; 32], u64)],
) -> Result<Vec<u8>, String> {
    let manifest = encode_manifest(roots, files);
    let digest: [u8; 32] = Sha256::digest(&manifest).into();
    let generation = generations_dir.join(hex::encode(&digest));
    if fs::symlink_metadata(&generation).is_ok_and(|meta| meta.is_dir()) {
        return Ok(digest.to_vec());
    }
    fs::create_dir_all(generations_dir)
        .map_err(|e| format!("create asset generations directory: {e}"))?;
    let stage = generations_dir.join(format!(".stage-{:016x}{:016x}", attempt.hi, attempt.lo));
    remove_tree(&stage);
    let built = build_generation(blobs_dir, &stage, roots, files, &manifest).and_then(|()| {
        step("publish")?;
        match durable_publish_new(&stage, &generation) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => {
                Err(format!("publish asset generation: {e}"))
            }
            _ => Ok(()),
        }
    });
    // Published, the stage name is gone; otherwise this drops the partial tree.
    remove_tree(&stage);
    built.map(|()| digest.to_vec())
}

fn build_generation(
    blobs_dir: &Path,
    stage: &Path,
    roots: &[String],
    files: &[(String, [u8; 32], u64)],
    manifest: &[u8],
) -> Result<(), String> {
    step("create stage")?;
    fs::DirBuilder::new()
        .mode(0o755)
        .create(stage)
        .map_err(|e| format!("create asset generation stage: {e}"))?;
    let tree = stage.join("tree");
    for root in roots {
        step("create root")?;
        fs::create_dir_all(tree.join(root)).map_err(|e| format!("create `{root}`: {e}"))?;
    }
    for (path, digest, len) in files {
        let dest = tree.join(path);
        if let Some(dir) = dest.parent() {
            step("create subdirectory")?;
            fs::create_dir_all(dir).map_err(|e| format!("create subdir for `{path}`: {e}"))?;
        }
        step("create file")?;
        let mut writer = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o644)
            .open(&dest)
            .map_err(|e| format!("create staged asset `{path}`: {e}"))?;
        if *len == 0 {
            continue;
        }
        let src = blobs_dir.join(hex::encode(digest));
        let mut reader =
            File::open(&src).map_err(|e| format!("open cached blob for `{path}`: {e}"))?;
        step("copy file")?;
        let copied = copy_hashed(&mut reader, &mut writer)
            .map_err(|e| format!("copy asset `{path}`: {e}"))?;
        if copied != (*len, *digest) {
            // A corrupt blob is never served: removing it makes the next staging attempt
            // fetch it again.
            let _ = fs::remove_file(&src);
            return Err(format!(
                "cached blob for `{path}` does not match its SHA-256 digest"
            ));
        }
    }
    step("write manifest")?;
    fs::write(stage.join("manifest"), manifest)
        .map_err(|e| format!("write asset generation manifest: {e}"))?;
    step("make read-only")?;
    make_tree_readonly(stage).map_err(|e| format!("make asset generation read-only: {e}"))
}

/// Remove `path` and everything under it, read-only or not, if it exists.
fn remove_tree(path: &Path) {
    if fs::symlink_metadata(path).is_ok() {
        make_tree_writable(path);
        let _ = fs::remove_dir_all(path);
    }
}

/// Point every root of the generation `assets` names at `<workdir>/<root>`, and remove the
/// links an earlier start made for roots it no longer serves; `None` removes them all.
/// A root that holds anything the launcher did not link is refused, never replaced.
///
/// Hirsel gap: links are repointed per start, so two starts of one group (an old and a
/// new generation during a rollout) race on the shared workdir between the repoint and
/// each child's open; a running Place keeps the tree it opened.
pub(crate) fn link(state: &Path, workdir: &Path, assets: Option<&[u8]>) -> Result<(), String> {
    let generations = generations_dir(state);
    let prior: BTreeSet<String> = match fs::read(workdir.join(LINKED)) {
        Ok(bytes) => String::from_utf8(bytes)
            .map_err(|_| format!("`{LINKED}` in `{}` is not UTF-8", workdir.display()))?
            .split('\0')
            .filter(|root| !root.is_empty())
            .map(str::to_owned)
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => BTreeSet::new(),
        Err(e) => return Err(format!("read `{LINKED}`: {e}")),
    };
    let (tree, roots) = match assets {
        None if prior.is_empty() => return Ok(()),
        None => (PathBuf::new(), BTreeSet::new()),
        Some(digest) => {
            let name = hex::encode(digest);
            let generation = generations.join(&name);
            let manifest = fs::read(generation.join("manifest"))
                .map_err(|e| format!("asset generation {name} is not staged on this host: {e}"))?;
            let parsed = decode_manifest(&manifest)
                .filter(|_| Sha256::digest(&manifest).as_slice() == digest)
                .ok_or_else(|| format!("asset generation {name} does not match its digest"))?;
            validate_roots(&parsed.roots)?;
            (generation.join("tree"), parsed.roots.into_iter().collect())
        }
    };
    let workdir_str = workdir
        .to_str()
        .ok_or_else(|| format!("workdir `{}` is not UTF-8", workdir.display()))?;
    let workdir = validate_workdir(workdir_str)?;
    let all: BTreeSet<String> = prior.union(&roots).cloned().collect();
    check_served_roots(&generations, &workdir, all.iter())?;
    // Record every root a link may stand at before making any, so a start interrupted
    // between links still finds each link it made.
    record_linked(&workdir, &all)?;
    for root in prior.difference(&roots) {
        let at = workdir.join(root);
        match fs::remove_file(&at) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => {
                return Err(format!("unlink asset target `{root}`: {e}"));
            }
            _ => {}
        }
        sync_dir(at.parent().expect("root under workdir"))
            .map_err(|e| format!("sync parent of `{root}`: {e}"))?;
    }
    for root in &roots {
        let at = workdir.join(root);
        let parent = at.parent().expect("root under workdir");
        fs::create_dir_all(parent).map_err(|e| format!("create parent for `{root}`: {e}"))?;
        if let Some(parent_rel) = Path::new(root).parent().and_then(Path::to_str)
            && !parent_rel.is_empty()
        {
            reject_symlinks_under(&workdir, parent_rel)?;
        }
        let tmp = parent.join(format!("{LINKED}-link"));
        let _ = fs::remove_file(&tmp);
        symlink(tree.join(root), &tmp).map_err(|e| format!("link asset target `{root}`: {e}"))?;
        fs::rename(&tmp, &at).map_err(|e| format!("link asset target `{root}`: {e}"))?;
        sync_dir(parent).map_err(|e| format!("sync parent of `{root}`: {e}"))?;
    }
    record_linked(&workdir, &roots)
}

/// Durably record `roots` as the linked set at `<workdir>/.hirsel-assets`.
fn record_linked(workdir: &Path, roots: &BTreeSet<String>) -> Result<(), String> {
    let record = workdir.join(LINKED);
    if roots.is_empty() {
        return match fs::remove_file(&record) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("remove `{LINKED}`: {e}")),
            _ => sync_dir(workdir).map_err(|e| format!("sync workdir: {e}")),
        };
    }
    let tmp = workdir.join(format!("{LINKED}-record"));
    let body: Vec<&str> = roots.iter().map(String::as_str).collect();
    fs::write(&tmp, body.join("\0")).map_err(|e| format!("write `{LINKED}`: {e}"))?;
    durable_publish(&tmp, &record).map_err(|e| format!("publish `{LINKED}`: {e}"))
}

/// Each of `roots` under `workdir` must be absent or a link into `generations`, under
/// parents that are real directories: anything else is not the launcher's to replace.
pub(super) fn check_served_roots<'a>(
    generations: &Path,
    workdir: &Path,
    roots: impl IntoIterator<Item = &'a String>,
) -> Result<(), String> {
    for root in roots {
        if let Some(parent_rel) = Path::new(root).parent().and_then(Path::to_str)
            && !parent_rel.is_empty()
        {
            reject_symlinks_under(workdir, parent_rel)?;
        }
        let at = workdir.join(root);
        match fs::symlink_metadata(&at) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("inspect asset target `{root}`: {e}")),
            Ok(meta) if meta.file_type().is_symlink() => {
                let to = fs::read_link(&at).map_err(|e| format!("read `{root}`: {e}"))?;
                if !to.starts_with(generations) {
                    return Err(format!(
                        "asset target `{root}` is a symbolic link the launcher did not make"
                    ));
                }
            }
            Ok(meta) => {
                let kind = if meta.is_dir() { "directory" } else { "file" };
                return Err(format!(
                    "asset target `{root}` is a {kind} the launcher does not own; remove it \
                     and redeploy"
                ));
            }
        }
    }
    Ok(())
}

/// Count down to an injected failure: generation building calls this before every
/// mutation, so the failpoint law can stop it at each step in turn.
fn step(what: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        let fire = FAIL_AT.with(|at| match at.get() {
            Some(0) => {
                at.set(None);
                true
            }
            Some(k) => {
                at.set(Some(k - 1));
                false
            }
            None => false,
        });
        if fire {
            return Err(format!("failpoint before {what}"));
        }
    }
    let _ = what;
    Ok(())
}

#[cfg(test)]
thread_local! {
    pub(super) static FAIL_AT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Domain tag that opens every generation manifest.
const MANIFEST_TAG: &[u8] = b"hirsel.assets.generation\0";

/// The canonical bytes a generation's digest is the SHA-256 of.
fn encode_manifest(roots: &[String], files: &[(String, [u8; 32], u64)]) -> Vec<u8> {
    fn put(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(bytes);
    }
    let mut out = MANIFEST_TAG.to_vec();
    out.extend_from_slice(&(roots.len() as u32).to_le_bytes());
    for root in roots {
        put(&mut out, root.as_bytes());
    }
    out.extend_from_slice(&(files.len() as u32).to_le_bytes());
    for (path, digest, len) in files {
        put(&mut out, path.as_bytes());
        out.extend_from_slice(digest);
        out.extend_from_slice(&len.to_le_bytes());
    }
    out
}

/// The roots and files of a manifest [`encode_manifest`] wrote.
fn decode_manifest(bytes: &[u8]) -> Option<GenerationManifest> {
    struct Bytes<'a>(&'a [u8]);
    impl<'a> Bytes<'a> {
        fn take(&mut self, n: usize) -> Option<&'a [u8]> {
            let (head, tail) = self.0.split_at_checked(n)?;
            self.0 = tail;
            Some(head)
        }
        fn count(&mut self) -> Option<usize> {
            Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
        }
        fn string(&mut self) -> Option<String> {
            let n = self.count()?;
            String::from_utf8(self.take(n)?.to_vec()).ok()
        }
    }
    let mut r = Bytes(bytes.strip_prefix(MANIFEST_TAG)?);
    let roots = (0..r.count()?)
        .map(|_| r.string())
        .collect::<Option<Vec<_>>>()?;
    for _ in 0..r.count()? {
        r.string()?;
        r.take(32 + 8)?;
    }
    r.0.is_empty().then_some(GenerationManifest { roots })
}

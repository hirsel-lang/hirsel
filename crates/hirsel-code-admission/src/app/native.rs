use super::distribution::{
    AppRoot, DeclarationDigest, Input, Output, Publication, ReleaseStatement, SiteBindings,
    permissions::Members,
};
use super::{CheckedPlan, Command, Diagnostic, Span};
use hirsel_core_ids::hex;
use hirsel_pkg::{package_content::ARCHIVE_LIMIT, package_store::PackageStore};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

const MAGIC: &[u8] = b"HIRAPPRV\x01";
const HEADER: usize = 8 << 20;
const PLAN_LIMIT: usize = 32 << 20;
const REVIEW: u8 = 1;
const REVALIDATE: u8 = 2;
const CHECK_RECIPE: u8 = 3;
const PUBLICATION: u8 = 4;
const PACK_DIR: u8 = 5;

pub struct Native {
    pub path: PathBuf,
    pub executable: Option<std::fs::File>,
}

impl Native {
    pub fn command(&self) -> std::process::Command {
        match &self.executable {
            Some(file) => hirsel_host_tools::release_command(file, &self.path),
            #[expect(
                clippy::disallowed_methods,
                reason = "unmanaged native CLI in the caller's session"
            )]
            None => std::process::Command::new(&self.path),
        }
    }

    pub fn config<T: hirsel_config_schema::Config>(
        &self,
        bytes: &[u8],
        path: &Path,
    ) -> io::Result<T> {
        let schema = T::schema();
        let expected = format!("{}.{}", schema.module(), schema.root());
        let dir = tempfile::tempdir()?;
        std::fs::write(dir.path().join("hirsel.hcfg"), bytes)?;
        let output = self
            .command()
            .current_dir(dir.path())
            .args(["config", "export", "hirsel.hcfg", "--json"])
            .output()?;
        let reply: serde_json::Value = serde_json::from_slice(&output.stdout).map_err(|why| {
            io::Error::other(format!(
                "{}: hirsel-native config export {}: {why}: {}",
                path.display(),
                output.status,
                String::from_utf8_lossy(&output.stderr)
            ))
        })?;
        if !output.status.success()
            || reply["exit"] != 0
            || reply["result"]["root"] != expected
            || reply["result"]["version"] != 1
        {
            return Err(io::Error::other(format!(
                "{}: {}",
                path.display(),
                reply["error"]["message"].as_str().unwrap_or(&expected)
            )));
        }
        T::from_value(&reply["result"]["value"])
            .ok_or_else(|| io::Error::other(format!("invalid native {expected} projection")))
    }

    pub fn open_workspace(
        self,
        workspace: PathBuf,
        store: PackageStore,
        offline: bool,
    ) -> Result<(ReleaseInputs, CheckedPlan), Diagnostic> {
        let (packed, lock) = self.snapshot(&workspace, &store)?;
        let mut review = self.review(&packed, offline, None, &Default::default())?;
        if review.release.is_some() {
            return Err(Diagnostic::store("unexpected signed local App"));
        }
        review.plan.workspace = workspace.clone();
        let origin = Origin::Workspace {
            root: packed.root,
            declarations: packed.declarations,
            lock,
        };
        Ok((
            ReleaseInputs {
                native: self,
                workspace,
                store,
                origin,
            },
            review.plan,
        ))
    }

    // A portable App carries its selected libraries, but no workspace lock.
    // Bind both inputs so a lock edit or a replaced store entry invalidates approval.
    fn snapshot(
        &self,
        workspace: &Path,
        store: &PackageStore,
    ) -> Result<(Packed, Option<[u8; 32]>), Diagnostic> {
        use hirsel_config_schema::pkg_v1::{Lock, LockRowKind};
        use hirsel_pkg::{package_content::Root, package_store::Entry};
        use std::os::unix::fs::OpenOptionsExt;
        let error = |why: String| Diagnostic {
            category: "APP-PACKAGE".into(),
            ..Diagnostic::store(why)
        };
        let path = workspace.join("hirsel.lock");
        let lock = match std::fs::File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&path)
        {
            Ok(file) if !file.metadata().is_ok_and(|m| m.is_file()) => {
                return Err(error("expected a regular hirsel.lock".into()));
            }
            Ok(file) => {
                let bytes = hirsel_config_schema::read_bounded(file)
                    .map_err(|e| error(format!("hirsel.lock: {e}")))?;
                let lock: Lock = self
                    .config(&bytes, &path)
                    .map_err(|e| error(e.to_string()))?;
                Some((lock, Sha256::digest(&bytes).into()))
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(error(format!("hirsel.lock: {e}"))),
        };
        let packed = self.pack(workspace, Some(store.path())).map_err(|why| {
            if let Some((lock, _)) = &lock {
                for (id, row) in &lock.packages {
                    if let LockRowKind::Published { root, .. } = &row.kind
                        && let Some(root) = Root::parse(root)
                    {
                        match store.read(root) {
                            Ok(Entry::Damaged) => {
                                return error(format!(
                                    "{id} {root} is damaged in the package store: {why}"
                                ));
                            }
                            Ok(Entry::Missing) => {
                                return error(format!(
                                    "{id} {root} is not in the package store: {why}"
                                ));
                            }
                            _ => (),
                        }
                    }
                }
            }
            why
        })?;
        Ok((packed, lock.map(|(_, digest)| digest)))
    }

    fn exchange(&self, bytes: Vec<u8>) -> io::Result<Vec<u8>> {
        let mut child = self
            .command()
            .args(["app-review", "v1"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let sent = child.stdin.take().unwrap().write_all(&bytes);
        drop(bytes);
        let output = child.wait_with_output()?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "hirsel-native app-review {}: {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        sent?;
        Ok(output.stdout)
    }

    fn request<T>(
        &self,
        op: u8,
        encode: impl FnOnce(&mut Output),
        decode: impl FnOnce(&mut Input<'_>) -> Result<T, String>,
    ) -> Result<T, Diagnostic> {
        let mut out = Output::default();
        out.fixed(MAGIC);
        out.fixed(&[op]);
        encode(&mut out);
        let bytes = self
            .exchange(out.0)
            .map_err(|e| Diagnostic::store(format!("hirsel-native: {e}")))?;
        reply(&bytes, op, decode).map_err(Diagnostic::store)?
    }

    pub fn pack(&self, workspace: &Path, store: Option<&Path>) -> Result<Packed, Diagnostic> {
        let path = |p: &Path| {
            p.to_str()
                .map(str::to_owned)
                .ok_or_else(|| Diagnostic::store("expected UTF-8 App path"))
        };
        let workspace = path(workspace)?;
        let store = store.map(path).transpose()?;
        self.request(
            PACK_DIR,
            |out| {
                out.text(&workspace);
                out.number(0);
                out.number(store.is_some() as u64);
                if let Some(store) = store {
                    out.text(&store);
                }
            },
            |input| {
                Ok(Packed {
                    archive: input.bytes(ARCHIVE_LIMIT)?.to_owned(),
                    root: AppRoot(input.array()?),
                    declarations: DeclarationDigest(input.array()?),
                })
            },
        )
    }

    pub fn review(
        &self,
        packed: &Packed,
        offline: bool,
        expected: Option<&ReleaseStatement>,
        bindings: &SiteBindings,
    ) -> Result<Reviewed, Diagnostic> {
        let expected = expected
            .map(ReleaseStatement::encode)
            .transpose()
            .map_err(Diagnostic::store)?;
        self.request(
            REVIEW,
            |out| {
                out.bytes(&packed.archive);
                out.fixed(&[3, 0, 0, 0, offline as u8, 1]);
                out.fixed(&packed.root.0);
                out.number(expected.is_some() as u64);
                if let Some(expected) = expected {
                    out.bytes(&expected);
                }
                out.bytes(&bindings.encode());
            },
            |input| {
                if AppRoot(input.array()?) != packed.root
                    || DeclarationDigest(input.array()?) != packed.declarations
                {
                    return Err("App root or declarations changed during review".into());
                }
                let release = if input.count(1)? == 1 {
                    Some(ReleaseStatement::decode(input.bytes(HEADER)?)?)
                } else {
                    None
                };
                let mut permissions: Members =
                    serde_json::from_slice(input.bytes(PLAN_LIMIT)?).map_err(|e| e.to_string())?;
                let publications =
                    serde_json::from_slice(input.bytes(PLAN_LIMIT)?).map_err(|e| e.to_string())?;
                let raw = input.bytes(PLAN_LIMIT)?;
                let plan: CheckedPlan = serde_json::from_slice(raw).map_err(|e| e.to_string())?;
                if input.text()? != format!("sha256:{}", hex::encode(&Sha256::digest(raw)))
                    || plan.selection.command != Command::Deploy
                    || plan.selection.offline != offline
                    || plan.selection.disconnected
                    || !plan.selection.members.is_empty()
                    || !plan.selection.attached.is_empty()
                    || plan.source != Path::new("app.hirsel")
                    || plan.workspace != Path::new(".")
                    || input.count(65536)? != plan.unresolved.len()
                {
                    return Err("invalid native App review identity".into());
                }
                for item in &plan.unresolved {
                    if item != input.text()? {
                        return Err("inconsistent unresolved App facts".into());
                    }
                }
                if input.count(1)? == 1 {
                    input.text()?;
                }
                for key in plan.release.roots.iter().chain(&plan.release.jobs) {
                    permissions.entry(key.clone()).or_default();
                }
                Ok(Reviewed {
                    plan,
                    release,
                    permissions,
                    publications,
                })
            },
        )
    }

    pub fn check_recipe(
        &self,
        packed: &Packed,
        plan: &CheckedPlan,
        key: &str,
        recipe: &[u8],
    ) -> Result<(), Diagnostic> {
        let plan = encode_plan(plan)?;
        self.request(
            CHECK_RECIPE,
            |out| {
                out.bytes(&plan);
                out.text(key);
                out.bytes(recipe);
                out.number(1);
                out.bytes(&packed.archive);
            },
            |_| Ok(()),
        )
    }

    pub fn publication(
        &self,
        packed: &Packed,
        plan: &CheckedPlan,
        hub: &str,
        param: &str,
    ) -> Result<(), Diagnostic> {
        let plan = encode_plan(plan)?;
        self.request(
            PUBLICATION,
            |out| {
                out.bytes(&packed.archive);
                out.bytes(&plan);
                out.text(hub);
                out.text(param);
            },
            |input| {
                if input.bytes(ARCHIVE_LIMIT)?.is_empty() {
                    return Err("empty App publication".into());
                }
                Ok(())
            },
        )
    }
}

fn encode_plan(plan: &CheckedPlan) -> Result<Vec<u8>, Diagnostic> {
    serde_json::to_vec(plan).map_err(|e| Diagnostic::store(e.to_string()))
}

fn reply<T>(
    bytes: &[u8],
    op: u8,
    decode: impl FnOnce(&mut Input<'_>) -> Result<T, String>,
) -> Result<Result<T, Diagnostic>, String> {
    let mut input = Input(bytes);
    if input.take(MAGIC.len())? != MAGIC || input.array::<1>()? != [op] {
        return Err("unexpected app-review response".into());
    }
    let result = if input.count(1)? == 1 {
        let mut diag = Diagnostic {
            category: input.text()?.into(),
            message: input.text()?.into(),
            key: input.text()?.into(),
            slot: input.text()?.into(),
            sites: Vec::new(),
        };
        for _ in 0..input.count(4096)? {
            diag.sites.push(Span {
                source: input.text()?.into(),
                line: input.count(u32::MAX as usize)? as u32,
                column: input.count(u32::MAX as usize)? as u32,
                start: input.count(u32::MAX as usize)? as u32,
                end: input.count(u32::MAX as usize)? as u32,
            });
        }
        Err(diag)
    } else {
        Ok(decode(&mut input)?)
    };
    if !input.0.is_empty() {
        return Err("trailing app-review bytes".into());
    }
    Ok(result)
}

pub struct Packed {
    pub archive: Vec<u8>,
    pub root: AppRoot,
    pub declarations: DeclarationDigest,
}

pub struct Reviewed {
    pub plan: CheckedPlan,
    pub release: Option<ReleaseStatement>,
    pub permissions: Members,
    pub publications: Vec<Publication>,
}

pub struct ReleaseInputs {
    pub native: Native,
    pub workspace: PathBuf,
    pub store: PackageStore,
    pub(super) origin: Origin,
}

pub(super) enum Origin {
    Workspace {
        root: AppRoot,
        declarations: DeclarationDigest,
        lock: Option<[u8; 32]>,
    },
    Archive(Packed),
}

pub struct Capture {
    pub root: PathBuf,
    pub store: PackageStore,
    manifests: BTreeMap<String, Vec<u8>>,
}

pub trait Manifests {
    fn manifest(&self, selector: &str) -> Result<std::borrow::Cow<'_, [u8]>, String>;
}

impl<T: Manifests> Manifests for Box<T> {
    fn manifest(&self, selector: &str) -> Result<std::borrow::Cow<'_, [u8]>, String> {
        (**self).manifest(selector)
    }
}

impl Manifests for Capture {
    fn manifest(&self, selector: &str) -> Result<std::borrow::Cow<'_, [u8]>, String> {
        self.manifests
            .get(selector)
            .map(|b| std::borrow::Cow::Borrowed(b.as_slice()))
            .ok_or_else(|| format!("missing captured manifest for {selector}"))
    }
}

impl ReleaseInputs {
    pub fn revalidate(&self, plan: &CheckedPlan) -> Result<Capture, Diagnostic> {
        let current;
        let packed = match &self.origin {
            Origin::Archive(packed) => packed,
            Origin::Workspace {
                root,
                declarations,
                lock,
            } => {
                let stale = |why: String| Diagnostic {
                    category: "APP-STALE".into(),
                    ..Diagnostic::store(why)
                };
                let (fresh, now) = self
                    .native
                    .snapshot(&self.workspace, &self.store)
                    .map_err(|why| stale(why.to_string()))?;
                if fresh.root != *root || fresh.declarations != *declarations || now != *lock {
                    return Err(stale("reviewed App inputs changed".into()));
                }
                current = fresh;
                &current
            }
        };
        let raw = encode_plan(plan)?;
        self.native.request(
            REVALIDATE,
            |out| {
                out.bytes(&raw);
                out.number(1);
                out.bytes(&packed.archive);
            },
            |input| {
                if input.text()? != plan.capture_digest {
                    return Err("APP-STALE: capture fingerprint mismatch".into());
                }
                let mut manifests = BTreeMap::new();
                for _ in 0..input.count(4096)? {
                    let key = input.text()?;
                    if key.is_empty()
                        || manifests
                            .last_key_value()
                            .is_some_and(|(k, _): (&String, _)| k.as_str() >= key)
                    {
                        return Err("duplicate or unordered captured manifest".into());
                    }
                    manifests.insert(key.to_owned(), input.bytes(HEADER)?.to_owned());
                }
                Ok(Capture {
                    root: self.workspace.clone(),
                    store: self.store.clone(),
                    manifests,
                })
            },
        )
    }
}

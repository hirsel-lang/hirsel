use super::{AppRoot, ReleaseStatement, SiteBindings, archive, registry};
use crate::app::native::{Native, Origin, Packed, ReleaseInputs, Reviewed};
use crate::app::{CheckedPlan, Diagnostic};
use hirsel_core_ids::hex;
use hirsel_pkg::{
    package_content::Root,
    package_manifest::{GitSource, git_dir_rule},
    package_store::Transport,
};
use hirsel_pkg_registry::{package_git, package_sources::PackageSources};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Delivery {
    _scratch: tempfile::TempDir,
    pub inputs: ReleaseInputs,
    pub app: Reviewed,
    pub provenance: &'static str,
    pub evidence: [u8; 32],
    expected: Option<ReleaseStatement>,
    prefix: Option<Value>,
    inventory: archive::Inventory,
    libraries: Vec<String>,
}

fn github(native: &Native, store: &PackageSources, reference: &str) -> Result<Vec<u8>> {
    let (path, rev) = reference
        .split_once('@')
        .ok_or("expected full lowercase Git commit ID")?;
    let mut parts = path.splitn(3, '/');
    let owner = parts.next().unwrap();
    let repo = parts.next().ok_or("expected GitHub repository")?;
    if owner.is_empty()
        || !owner
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        || matches!(repo, "" | "." | "..")
        || !repo
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
    {
        return Err("invalid GitHub repository".into());
    }
    let dir = parts.next();
    if let Some(dir) = dir {
        git_dir_rule(dir)?;
    }
    let git = GitSource {
        url: format!("https://github.com/{owner}/{repo}"),
        rev: rev.to_owned(),
        dir: dir.map(str::to_owned),
        reference: None,
    };
    let temp = tempfile::tempdir()?;
    package_git::visit_app(store, &git, |name, bytes| stage(temp.path(), name, bytes))?;
    Ok(native.pack(temp.path(), Some(store.cache.path()))?.archive)
}

impl Delivery {
    pub fn open(
        native: Native,
        reference: &str,
        pin: Option<&str>,
        cache: Option<&Path>,
        offline: bool,
    ) -> Result<Self> {
        let store = PackageSources::with_transport(
            cache.map(Path::to_owned),
            if offline {
                Transport::offline()
            } else {
                Transport::online()
            },
        )?;
        let pin = pin
            .map(|s| {
                Root::parse(s)
                    .map(|p| AppRoot(p.0))
                    .ok_or("expected --root sha256:HEX")
            })
            .transpose()?;
        let mut logged = None;
        let bytes = if let Some(path) = reference.strip_prefix("github:") {
            if pin.is_none() {
                return Err("Git App requires --root sha256:HEX".into());
            }
            if offline {
                return Err("offline delivery requires a local App file".into());
            }
            github(&native, &store, path)?
        } else if reference.ends_with(".hpkg") {
            file(Path::new(reference))?
        } else {
            if offline {
                return Err("offline delivery requires a local App file".into());
            }
            let (statement, bytes, status) = registry::resolve(&store, reference)?;
            logged = Some((statement, status));
            bytes
        };
        let mut proof = None;
        let staged = archive::open(&bytes, pin, |s, wire, raw| {
            if logged.is_some() {
                return Err("registry App closure must be unsigned".into());
            }
            let client = store
                .registry()
                .package(&s.scoped_name, Some(&s.lineage.origin))
                .map_err(|e| e.to_string())?;
            proof =
                Some(registry::verify(client, offline, s, wire, raw).map_err(|e| e.to_string())?);
            Ok(())
        })?;
        let expected = if let Some((statement, status)) = logged {
            registry::check_libraries(&status, staged.roots.iter().copied())?;
            Some(statement)
        } else {
            None
        };
        let prefix = proof
            .map(|p| p.finish(staged.roots.iter().copied()))
            .transpose()?;
        let release = expected.as_ref().or(staged.release.as_ref());
        if release.is_none() && pin.is_none() {
            return Err("unsigned App requires --root sha256:HEX".into());
        }
        let evidence = Sha256::digest(&bytes).into();
        let packed = Packed {
            archive: bytes,
            root: staged.root,
            declarations: staged.inventory.declarations,
        };
        let app = native.review(
            &packed,
            offline,
            expected.as_ref(),
            &SiteBindings::default(),
        )?;
        if app.release.as_ref() != release {
            return Err("App release differs from authenticated statement".into());
        }
        let provenance = match (release, offline, expected.is_some()) {
            (None, _, _) => "publisher, version and revocation unverified",
            (Some(_), true, _) if prefix.as_ref().is_some_and(|p| p["inclusion"].is_string()) => {
                "signed offline, registry inclusion verified, current freshness and revocation unknown"
            }
            (Some(_), false, false)
                if prefix.as_ref().is_some_and(|p| p["inclusion"].is_string()) =>
            {
                "signed file, registry inclusion verified"
            }
            (Some(_), true, _) => "signed offline, current freshness and revocation unknown",
            (Some(_), false, true) => "registry inclusion verified",
            (Some(_), false, false) => "signed file, no registry inclusion claim",
        };
        Ok(Self {
            _scratch: staged.scratch,
            inputs: ReleaseInputs {
                native,
                workspace: staged.directory,
                store: staged.store.cache,
                origin: Origin::Archive(packed),
            },
            app,
            provenance,
            evidence,
            expected,
            prefix,
            inventory: staged.inventory,
            libraries: staged.roots.iter().map(ToString::to_string).collect(),
        })
    }

    pub fn packed(&self) -> &Packed {
        let Origin::Archive(packed) = &self.inputs.origin else {
            unreachable!("delivery has an archive")
        };
        packed
    }

    pub fn bind(&self, bindings: &SiteBindings) -> std::result::Result<CheckedPlan, Diagnostic> {
        let reviewed = self.inputs.native.review(
            self.packed(),
            self.app.plan.selection.offline,
            self.expected.as_ref(),
            bindings,
        )?;
        if reviewed.release != self.app.release
            || reviewed.permissions != self.app.permissions
            || reviewed.publications != self.app.publications
            || reviewed.plan.capture_digest != self.app.plan.capture_digest
        {
            return Err(Diagnostic::store(
                "App declarations changed while binding sites",
            ));
        }
        Ok(reviewed.plan)
    }

    pub fn report(&self) -> Value {
        let p = self.packed();
        json!({
            "root":format!("sha256:{}",hex::encode(&p.root.0)),
            "declarations":hex::encode(&p.declarations.0),
            "requirements":hex::encode(&self.inventory.requirements.encode()),
            "verified_file_prefix":self.prefix,
            "evidence":hex::encode(&self.evidence),
            "files":self.inventory.names,
            "libraries":self.libraries,
            "members":self.inventory.members.iter().map(|(k,r)|(k,r.map(|p|p.to_string()))).collect::<std::collections::BTreeMap<_,_>>(),
            "provenance":self.provenance,
            "release":self.app.release.as_ref().map(|s|json!({"name":s.scoped_name,"version":s.version,"lineage":hex::encode(&s.lineage.digest())})),
            "sites":self.app.plan.release.sites,
            "permissions":self.app.permissions,
            "publications":self.app.publications,
            "unresolved":self.app.plan.unresolved,
            "effects":"none",
        })
    }
}

pub fn file(path: &Path) -> Result<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    let input = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    if !input.metadata()?.is_file() {
        return Err("expected regular App archive".into());
    }
    let mut bytes = Vec::new();
    input
        .take(hirsel_pkg::package_content::ARCHIVE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > hirsel_pkg::package_content::ARCHIVE_LIMIT {
        return Err("App archive exceeds 512 MiB".into());
    }
    Ok(bytes)
}

/// Write one supplied App file below `dir`. A repeated or colliding destination refuses.
pub fn stage(dir: &Path, name: &str, bytes: &[u8]) -> std::result::Result<(), String> {
    let p = dir.join(name);
    std::fs::create_dir_all(p.parent().unwrap())
        .and_then(|()| File::create_new(p)?.write_all(bytes))
        .map_err(|e| format!("{name}: {e}"))
}

use crate::registry_publish::apps as registry_apps;
use hirsel_core_driver::app::{
    Discovery, Evaluator, Selection, discover_with_sources,
    distribution::{AppRoot, Portable, ReleaseStatement, Reopened},
};
use hirsel_core_ids::hex;
use hirsel_pkg::{
    package_content::{ARCHIVE_LIMIT, Root},
    package_manifest::{GitSource, git_rev_rule},
    package_store::Transport,
};
use hirsel_pkg_registry::{
    package_git, package_sources::PackageSources, registry_verify::status::StatusReplay,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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
        .take(ARCHIVE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > ARCHIVE_LIMIT {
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

pub fn capture(e: &mut Evaluator, dir: &Path, sources: PackageSources) -> Result<Portable> {
    let Discovery::Composition(c) = discover_with_sources(dir, Path::new("app.hirsel"), sources)?
    else {
        return Err("expected an App composition".into());
    };
    Ok(e.portable(&c, &Selection::default())?.0)
}

pub struct Resolved {
    pub(crate) archive: Vec<u8>,
    pub app: Reopened,
    pub prefix: Option<Value>,
    pub evidence: [u8; 32],
    pub provenance: &'static str,
}

impl Resolved {
    pub fn archive(&self) -> &[u8] {
        &self.archive
    }
    pub fn report(&self) -> Value {
        let p = &self.app.content;
        json!({
            "root":format!("sha256:{}",hex::encode(&p.root().0)),
            "declarations":hex::encode(&p.declarations().0),
            "requirements":hex::encode(&p.requirements().encode()),
            "verified_file_prefix":self.prefix,
            "evidence":hex::encode(&self.evidence),
            "files":p.paths().collect::<Vec<_>>(),
            "libraries":p.libraries().map(|(r,_)|r.to_string()).collect::<Vec<_>>(),
            "members":p.members().iter().map(|(k,r)|(k,r.map(|p|p.to_string()))).collect::<std::collections::BTreeMap<_,_>>(),
            "provenance":self.provenance,
            "release":self.app.release.as_ref().map(|s|json!({"name":s.scoped_name,"version":s.version,"lineage":hex::encode(&s.lineage.digest())})),
            "sites":self.app.plan.release.sites,
            "permissions":p.permissions(),
            "publications":p.publications(),
            "unresolved":self.app.plan.unresolved,
            "effects":"none",
        })
    }
}

pub(crate) fn snapshot(
    e: &mut Evaluator,
    store: &PackageSources,
    git: &GitSource,
    pin: AppRoot,
) -> Result<Vec<u8>> {
    let dir = tempfile::tempdir()?;
    package_git::visit_app(store, git, |name, bytes| stage(dir.path(), name, bytes))?;
    let content = capture(e, dir.path(), store.clone())?;
    if content.root() != pin {
        return Err("Git App root mismatch".into());
    }
    Ok(content.archive(None)?)
}

pub fn resolve(
    e: &mut Evaluator,
    reference: &str,
    pin: Option<&str>,
    selection: &Selection,
    cache: Option<&Path>,
    offline: bool,
) -> Result<Resolved> {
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
    let mut registry = None;
    let bytes = if reference.starts_with("github:") {
        let pin = pin.ok_or("Git App requires --root sha256:HEX")?;
        if offline {
            return Err("offline delivery requires a local App file".into());
        }
        let request = crate::package_add::git::Request::parse_github(reference)?;
        let rev = request
            .reference
            .filter(|r| git_rev_rule(r))
            .ok_or("expected full lowercase Git commit ID")?;
        snapshot(
            e,
            &store,
            &GitSource {
                url: request.url,
                rev,
                dir: request.dir,
                reference: None,
            },
            pin,
        )?
    } else if reference.ends_with(".hpkg") {
        file(Path::new(reference))?
    } else {
        if offline {
            return Err("offline delivery requires a local App file".into());
        }
        let (statement, bytes, status) = registry_apps::resolve(&store, reference)?;
        registry = Some((statement, status));
        bytes
    };
    let (app, prefix) = if let Some((expected, status)) = &registry {
        (
            reopen_logged(e, &bytes, selection, pin, expected, status)?,
            None,
        )
    } else {
        reopen_file(e, &bytes, selection, pin, &store)?
    };
    if app.release.is_none()
        && pin.is_none()
        && selection.command != hirsel_core_driver::app::Command::Inspect
    {
        return Err("unsigned App requires --root sha256:HEX".into());
    }
    let provenance = match (&app.release, offline, registry) {
        (None, _, _) => "publisher, version and revocation unverified",
        (Some(_), true, _) if prefix.as_ref().is_some_and(|p| p["inclusion"].is_string()) => {
            "signed offline, registry inclusion verified, current freshness and revocation unknown"
        }
        (Some(_), false, None) if prefix.as_ref().is_some_and(|p| p["inclusion"].is_string()) => {
            "signed file, registry inclusion verified"
        }
        (Some(_), true, _) => "signed offline, current freshness and revocation unknown",
        (Some(_), false, Some(_)) => "registry inclusion verified",
        (Some(_), false, None) => "signed file, no registry inclusion claim",
    };
    Ok(Resolved {
        prefix,
        app,
        evidence: Sha256::digest(&bytes).into(),
        archive: bytes,
        provenance,
    })
}

pub fn reopen_file(
    e: &mut Evaluator,
    bytes: &[u8],
    selection: &Selection,
    pin: Option<AppRoot>,
    store: &PackageSources,
) -> Result<(Reopened, Option<Value>)> {
    reopen_file_at(e, bytes, selection, pin, |s, wire, proof| {
        let client = store
            .registry()
            .package(&s.scoped_name, Some(&s.lineage.origin))?;
        registry_apps::verify(client, store.transport.is_offline(), s, wire, proof)
    })
}

pub(crate) fn reopen_file_at(
    e: &mut Evaluator,
    bytes: &[u8],
    selection: &Selection,
    pin: Option<AppRoot>,
    verify: impl FnOnce(&ReleaseStatement, [u8; 32], &[u8]) -> Result<registry_apps::FileProof>,
) -> Result<(Reopened, Option<Value>)> {
    let mut file = None;
    let app = e.reopen(bytes, pin, selection, |s, wire, proof| {
        file = Some(verify(s, wire, proof).map_err(|e| e.to_string())?);
        Ok(())
    })?;
    let prefix = file.map(|f| f.finish(&app.content)).transpose()?;
    Ok((app, prefix))
}

/// Only a verified log selection may supply the detached release statement.
pub(crate) fn reopen_logged(
    e: &mut Evaluator,
    bytes: &[u8],
    selection: &Selection,
    pin: Option<AppRoot>,
    expected: &ReleaseStatement,
    status: &StatusReplay,
) -> Result<Reopened> {
    if pin.is_some_and(|p| p != expected.root) {
        return Err("registry App root differs from trusted pin".into());
    }
    let mut app = e.reopen(bytes, Some(expected.root), selection, |_, _, _| {
        Err("registry App closure must be unsigned".into())
    })?;
    if app.content.declarations() != expected.declarations
        || app.content.requirements() != &expected.requirements
    {
        return Err("App archive differs from logged release".into());
    }
    registry_apps::check_libraries(status, &app.content)?;
    app.release = Some(expected.clone());
    Ok(app)
}

mod review;
pub use review::{Floor, Previous};

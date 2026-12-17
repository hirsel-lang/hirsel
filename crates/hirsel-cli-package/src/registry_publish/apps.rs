use super::signer::{self, Signers, ssh};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use hirsel_core_driver::app::distribution::{
    Lineage, Portable, ReleaseStatement, Signing, precedence,
};
use hirsel_core_ids::hex;
use hirsel_pkg::{package_content::Root, package_manifest::name};
use hirsel_pkg_registry::{
    package_sources::PackageSources,
    registry_fetch::{AppEvidence, Client, now},
    registry_verify::{
        Action, ScopeBinding, ScopeHistory, decimal,
        notes::{Checkpoint, Log},
        status::{Disposition, StatusReplay},
        valid_subject,
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn decode(v: &Value) -> Result<Vec<u8>> {
    Ok(B64.decode(v.as_str().ok_or("expected canonical base64")?)?)
}
fn number(v: &Value) -> Result<u64> {
    v.as_str()
        .and_then(decimal)
        .ok_or_else(|| "invalid App integer".into())
}

fn verify_ssh(key: &[u8], message: &[u8], proof: &[u8]) -> bool {
    let mut r = ssh::Reader(proof);
    if r.take(6) != Some(b"SSHSIG")
        || r.u32() != Some(1)
        || r.string() != Some(ssh::ed25519_blob(key).as_slice())
        || r.string() != Some(ssh::NAMESPACE.as_bytes())
        || r.string() != Some(&[])
        || r.string() != Some(b"sha512")
    {
        return false;
    }
    let Some(sig) = r.string() else { return false };
    if !r.done() {
        return false;
    }
    let mut r = ssh::Reader(sig);
    r.string() == Some(ssh::ED25519.as_bytes())
        && r.string().is_some_and(|s| {
            hirsel_core_net::verify_ed25519(key, &ssh::signed_data(ssh::NAMESPACE, message), s)
        })
        && r.done()
}

fn verify_signature(subject: &Value, message: &[u8], signature: &Value) -> Result<()> {
    if !valid_subject(subject) {
        return Err("invalid App signer".into());
    }
    let proof = decode(signature)?;
    let key = decode(&subject[1])?;
    let ok = match subject[0].as_str() {
        Some("ed25519") if proof.len() == 64 => {
            hirsel_core_net::verify_ed25519(&key, message, &proof)
        }
        Some("ed25519") => verify_ssh(&key, message, &proof),
        Some("ml-dsa-65") => hirsel_core_net::mldsa65::verify_mldsa65(&key, message, &proof),
        _ => false,
    };
    if !ok {
        return Err("invalid App signature".into());
    }
    Ok(())
}

struct Publisher<'a> {
    client: Client<'a>,
    head: Checkpoint,
    history: ScopeHistory,
    lineage: Lineage,
}
impl<'a> Publisher<'a> {
    fn load(store: &'a PackageSources, name: &str, selecting: bool) -> Result<Self> {
        if !name::scoped(name) {
            return Err("expected scoped App name".into());
        }
        let client = store
            .registry()
            .package(name, None)
            .map_err(|e| e.to_string())?;
        Self::from_client(client, name, selecting)
    }

    fn from_client(client: Client<'a>, name: &str, selecting: bool) -> Result<Self> {
        let (scope, _) = name.rsplit_once('/').ok_or("missing publisher scope")?;
        let head = client
            .release_head(now().map_err(|e| e.to_string())?, selecting)
            .map_err(|e| e.to_string())?;
        let history = client
            .scope_history(&head, scope)
            .map_err(|e| e.to_string())?;
        let first = history
            .changes
            .first()
            .ok_or("publisher scope not enrolled")?;
        let genesis = client
            .release_entry(&head, first.index)
            .map_err(|e| e.to_string())?;
        if genesis[0] != "scope-bind" || genesis[1] != scope {
            return Err("wrong publisher genesis".into());
        }
        let lineage = Lineage {
            origin: client.route().origin().clone(),
            scope: scope.into(),
            genesis: Sha256::digest(serde_json::to_vec(&genesis)?).into(),
        };
        for pair in history.changes.windows(2) {
            let owner = &pair[0].binding;
            let row = client
                .release_entry(&head, pair[1].index)
                .map_err(|e| e.to_string())?;
            verify_rotation(&lineage, owner, &row)?;
        }
        Ok(Self {
            client,
            head,
            history,
            lineage,
        })
    }

    fn binding(&self) -> &ScopeBinding {
        &self.history.changes.last().unwrap().binding
    }
    fn check(&self, s: &ReleaseStatement, proof: &Value, index: Option<u64>) -> Result<()> {
        if s.lineage != self.lineage {
            return Err("App lineage mismatch".into());
        }
        let binding = match index {
            None => self.binding(),
            Some(i) => {
                &self
                    .history
                    .changes
                    .iter()
                    .rev()
                    .find(|c| c.index < i)
                    .ok_or("App release predates scope")?
                    .binding
            }
        };
        check_proof(s, binding, proof)
    }
}

fn verify_rotation(lineage: &Lineage, previous: &ScopeBinding, row: &Value) -> Result<()> {
    if row[0] != "scope-rebind"
        || row[1] != lineage.scope
        || number(&row[2])? != previous.generation
    {
        return Err("wrong App scope transition".into());
    }
    let intent = signer::Intent {
        origin: &lineage.origin.to_string(),
        scope: &lineage.scope,
        action: "scope-rebind",
        generation: previous.generation,
        root: None,
        body: row[3].clone(),
    };
    let bytes = serde_json::to_vec(&intent.value())?;
    let auth = &row[5];
    if auth[1] != hex::encode(&Sha256::digest(&bytes))
        || !previous
            .grants
            .iter()
            .any(|g| g.subject == auth[0] && g.permits(Action::Rebind))
    {
        return Err("unauthorized App publisher rotation".into());
    }
    verify_signature(&auth[0], &bytes, &auth[3])
}

fn check_proof(s: &ReleaseStatement, binding: &ScopeBinding, proof: &Value) -> Result<()> {
    let Some([subject, generation, signature, _]) = proof.as_array().map(Vec::as_slice) else {
        return Err("invalid App proof".into());
    };
    let package = s.scoped_name.rsplit_once('/').ok_or("missing scope")?.1;
    let generation = number(generation)?;
    if generation != binding.generation
        || !binding
            .grants
            .iter()
            .any(|g| g.subject == *subject && g.permits(Action::Publish(package)))
    {
        return Err("App signer not authorized at this scope and generation".into());
    }
    let digest = s.proof_digest(&serde_json::to_string(subject)?, generation)?;
    verify_signature(subject, &digest, signature)
}

pub(crate) fn check_libraries(status: &StatusReplay, content: &Portable) -> Result<()> {
    for (root, _) in content.libraries() {
        if status
            .state(root)
            .is_some_and(|s| s.disposition != Disposition::Active)
        {
            return Err(format!("inactive App library {root}").into());
        }
    }
    Ok(())
}

// The signature covers the inventory before expansion. Only after reopening
// do we have the exact verified closure, including tested and selected roots.
#[derive(Debug)]
pub(crate) struct FileProof {
    pub(crate) proof: Value,
    pub(crate) report: Value,
    status: StatusReplay,
    current: Option<StatusReplay>,
}

impl FileProof {
    pub(crate) fn finish(self, content: &Portable) -> Result<Value> {
        check_libraries(&self.status, content)?;
        if let Some(current) = &self.current {
            check_libraries(current, content)?;
        }
        Ok(self.report)
    }
}

pub(crate) fn verify(
    client: Client<'_>,
    offline: bool,
    s: &ReleaseStatement,
    wire: [u8; 32],
    bytes: &[u8],
) -> Result<FileProof> {
    let mut file = verify_file(&client, s, wire, bytes)?;
    if !offline {
        let publisher = Publisher::from_client(client, &s.scoped_name, false)?;
        publisher.check(s, &file.proof, None)?;
        let status = publisher
            .client
            .status_replay(now().map_err(|e| e.to_string())?, None)
            .map_err(|e| e.to_string())?;
        if status
            .state(Root(s.mapping()?))
            .is_some_and(|state| state.disposition != Disposition::Active)
        {
            return Err("inactive App release".into());
        }
        file.current = Some(status);
    }
    Ok(file)
}

pub(crate) fn verify_file(
    client: &Client<'_>,
    s: &ReleaseStatement,
    wire: [u8; 32],
    bytes: &[u8],
) -> Result<FileProof> {
    let (proof, evidence): (Value, AppEvidence) = serde_json::from_slice(bytes)?;
    if serde_json::to_vec(&(&proof, &evidence))? != bytes {
        return Err("noncanonical App file proof".into());
    }
    if client.route().origin() != &s.lineage.origin {
        return Err("App registry origin mismatch".into());
    }
    verify_signature(&proof[0], &wire, &proof[3])?;
    let prefix = client
        .app_prefix(
            &evidence,
            &s.lineage.scope,
            now().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    let genesis = prefix.transitions.first().ok_or("missing scope genesis")?;
    if genesis[0] != "scope-bind"
        || genesis[1] != s.lineage.scope
        || <[u8; 32]>::from(Sha256::digest(serde_json::to_vec(genesis)?)) != s.lineage.genesis
    {
        return Err("wrong App scope genesis".into());
    }
    for (prior, row) in prefix
        .history
        .changes
        .iter()
        .zip(prefix.transitions.iter().skip(1))
    {
        verify_rotation(&s.lineage, &prior.binding, row)?;
    }
    let current = prefix.history.changes.last().ok_or("missing publisher")?;
    check_proof(s, &current.binding, &proof)?;
    if prefix
        .status
        .state(Root(s.mapping()?))
        .is_some_and(|state| state.disposition != Disposition::Active)
    {
        return Err("inactive App release".into());
    }
    let status = prefix
        .status
        .checkpoint()
        .ok_or("missing status checkpoint")?;
    let trust = if client.route().preview() {
        "Preview, unwitnessed, no freshness promise or independent anti-equivocation guarantee"
    } else {
        "witnessed"
    };
    if let Some((index, row)) = &prefix.inclusion {
        if row[0] != "app-release-v1" || row[1] != B64.encode(s.encode()?) {
            return Err("wrong App inclusion proof".into());
        }
        let binding = prefix
            .history
            .changes
            .iter()
            .rev()
            .find(|c| c.index < *index)
            .ok_or("release predates publisher")?;
        check_proof(s, &binding.binding, &row[4])?;
        let digest = hex::decode_lower_32(row[2].as_str().ok_or("missing archive hash")?)
            .ok_or("invalid archive hash")?;
        let intent = publication_intent(s, number(&row[4][1])?, digest, number(&row[3])?)?;
        verify_signature(&row[4][0], &serde_json::to_vec(&intent)?, &row[4][3])?;
    }
    let report = json!({
        "trust":trust,
        "inclusion":prefix.inclusion.as_ref().map(|(i,_)|i.to_string()),
        "subject":proof[0],
        "generation":proof[1],
        "release_prefix":prefix.release.size().to_string(),
        "release_head":hex::encode(&prefix.release.root()),
        "status_prefix":status.size().to_string(),
        "status_head":hex::encode(&status.root()),
    });
    Ok(FileProof {
        proof,
        report,
        status: prefix.status,
        current: None,
    })
}

pub fn sign(
    store: &PackageSources,
    content: &Portable,
    name: String,
    version: String,
    key: Option<String>,
    agent: Option<String>,
) -> Result<Vec<u8>> {
    let publisher = Publisher::load(store, &name, false)?;
    let s = ReleaseStatement {
        lineage: publisher.lineage.clone(),
        scoped_name: name,
        version,
        root: content.root(),
        declarations: content.declarations(),
        requirements: content.requirements().clone(),
    };
    s.encode()?;
    let evidence = publisher
        .client
        .app_evidence(
            &publisher.head,
            &s.lineage.scope,
            now().map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
    let mut signers = Signers::discover(key, agent)?;
    let mut sign = |wire: [u8; 32]| {
        let proof = signers
            .app(&s, publisher.binding(), &wire, None)
            .map_err(|e| e.to_string())?;
        serde_json::to_vec(&(proof, &evidence)).map_err(|e| e.to_string())
    };
    Ok(content.archive(Some(Signing {
        statement: &s,
        sign: &mut sign,
    }))?)
}

fn publication_intent(
    s: &ReleaseStatement,
    generation: u64,
    digest: [u8; 32],
    length: u64,
) -> Result<Value> {
    Ok(signer::Intent {
        origin: &s.lineage.origin.to_string(),
        scope: &s.lineage.scope,
        action: "publish-app",
        generation,
        root: Some(&hex::encode(&s.mapping()?)),
        body: json!(["app-v1", hex::encode(&digest), length.to_string()]),
    }
    .value())
}

/// The registry checks a complete unsigned closure. The file proof covers
/// different bytes and must never be replayed as an upload signature.
pub fn publication_plan(item: &crate::apps::Resolved) -> Result<Value> {
    let statement = item
        .app
        .release
        .as_ref()
        .ok_or("App publication requires a signed archive")?;
    let proof = item
        .prefix
        .as_ref()
        .ok_or("missing verified App file proof")?;
    let archive = item.app.content.archive(None)?;
    let intent = publication_intent(
        statement,
        number(&proof["generation"])?,
        Sha256::digest(&archive).into(),
        archive.len() as u64,
    )?;
    let mut report = item.report();
    report["mapping"] = intent[5].clone();
    report["submission"] = json!({
        "method":"POST", "path":"/v1/submit", "kind":"publish-app-v1",
        "statement":B64.encode(statement.encode()?),
        "intent":intent, "intent_sha256":hex::encode(&Sha256::digest(serde_json::to_vec(&intent)?)),
    });
    Ok(report)
}

pub(crate) fn resolve(
    store: &PackageSources,
    reference: &str,
) -> Result<(ReleaseStatement, Vec<u8>, StatusReplay)> {
    let name = reference.rsplit_once('@').ok_or("missing App version")?.0;
    if !name::scoped(name) {
        return Err("expected scoped App name".into());
    }
    resolve_at(store.registry().package(name, None)?, reference)
}

pub(crate) fn resolve_at(
    client: Client<'_>,
    reference: &str,
) -> Result<(ReleaseStatement, Vec<u8>, StatusReplay)> {
    let (name, selector) = reference
        .rsplit_once('@')
        .ok_or("expected scoped App@MAJOR or App@VERSION")?;
    let major = selector
        .parse::<u32>()
        .ok()
        .filter(|v| v.to_string() == selector);
    if major.is_none() {
        precedence(selector)?;
    }
    let publisher = Publisher::from_client(client, name, true)?;
    let client = &publisher.client;
    let rows = client
        .log_entries(&publisher.head, Log::Release, 0, |v| {
            v[0] == "app-release-v1"
        })
        .map_err(|e| e.to_string())?;
    let time = now().map_err(|e| e.to_string())?;
    let statuses = client
        .status_replay(time, None)
        .map_err(|e| e.to_string())?;
    let mut seen = BTreeMap::new();
    let mut chosen = BTreeMap::new();
    for (index, row) in rows {
        let Some([_, encoded, digest, length, proof, when]) = row.as_array().map(Vec::as_slice)
        else {
            return Err("invalid App leaf".into());
        };
        let s = ReleaseStatement::decode(&decode(encoded)?)?;
        if s.scoped_name != name {
            continue;
        }
        let version = precedence(&s.version)?;
        let mapping = s.mapping()?;
        if seen
            .insert(version.clone(), mapping)
            .is_some_and(|prior| prior != mapping)
        {
            return Err("conflicting App releases at same precedence".into());
        }
        publisher.check(&s, proof, Some(index))?;
        let digest = hex::decode_lower_32(digest.as_str().ok_or("invalid archive hash")?)
            .ok_or("invalid App archive hash")?;
        let length = number(length)?;
        let intent = publication_intent(&s, number(&proof[1])?, digest, length)?;
        verify_signature(&proof[0], &serde_json::to_vec(&intent)?, &proof[3])?;
        let age = time
            .checked_sub(number(when)?)
            .ok_or("future App publication")?;
        if statuses
            .state(Root(mapping))
            .is_some_and(|state| state.disposition != Disposition::Active)
        {
            continue;
        }
        if major.map_or(s.version == selector, |m| {
            m == version.major && version.pre.is_empty() && age >= client.app_minimum_age()
        }) {
            chosen.insert(version, (s, digest, length));
        }
    }
    let (_, (statement, digest, length)) = chosen.pop_last().ok_or("no eligible App release")?;
    let bytes = client
        .app_archive(statement.mapping()?, length)
        .map_err(|e| e.to_string())?;
    if <[u8; 32]>::from(Sha256::digest(&bytes)) != digest {
        return Err("registry App wire hash mismatch".into());
    }
    Ok((statement, bytes, statuses))
}

mod submit;
pub use submit::publish;

#[test]
fn signed_registry_release_requires_generation_and_name_authority() {
    use hirsel_pkg_registry::registry_verify::{Grant, Role};
    let row:Value=serde_json::from_str(r#"["app-release-v1","ARNodHRwczovL3BrZy5leGFtcGxlCGFjbWUuZGV26oVuZEVyBbpGLj+hX9SEv0cSLrCEuh/sxframi5TtrcNYWNtZS5kZXYvaXRlbQcxLjIuMCth68qHpHxx1qWkmxJWpqAuhGOxpsgR4VL7uOFGy7uAJ7e0rdH/OfD0ulFtXolFY5lnctRyV9tGga6NDP3N7vx/PQUwLjYuMAUwLjYuMDMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzMzAQdzdG9yZUAxREREREREREREREREREREREREREREREREREREREREREQBCGRlc2NyaWJl","0eb3e36bfb24dcd9bb1d1bece1531216b59539a8fde17ee80224af0653c92aa3","7",[["ed25519","11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo="],"1","fxK3kbX0GxhiT3f+AsPm9nZpYnUOND3pajM9a+TMvE/Em3ML4PWCT5JrSla0Yueb9QaBtVkQHt5JDhECq39CAA==","DGDEKNpq02UrU7a2GhL0tWmC+NPffc5mLZoMHc+s16p+OVivme0tE+C8/dGhKziJ3eCdhXZh97UXyH87o4UNBA=="],"1730002001"]"#).unwrap();
    let statement = ReleaseStatement::decode(&decode(&row[1]).unwrap()).unwrap();
    let proof = &row[4];
    let mut binding = ScopeBinding {
        generation: 1,
        grants: vec![Grant {
            subject: proof[0].clone(),
            role: Role::Publisher {
                packages: Some(vec!["item".into()]),
                advise: false,
            },
        }],
    };
    check_proof(&statement, &binding, proof).unwrap();
    let rotation:Value=serde_json::from_str(r#"["scope-rebind","acme.dev","1",[["owner",["ed25519","PUAXw+hDiVqStwqnTRt+vJyYLM8uxJaMwM1V8Sr0Zgw="]]],"1730002002",[["ed25519","11qYAYKxCrfVS/7TyWQHOg7hcvPapiMlrwIaaPcHURo="],"757d9f293f60e39f2f812db01db063103e243ce374deff68fc4ca295238382aa",null,"9vi8hfD5cWpwFpFipgmWHsYOpUZF/p8rl/hSmFIBR56mfmf+V0YTprk9pWM1GrqzuE/StFToD4f9G9+hpTt2CQ=="]]"#).unwrap();
    let owner = ScopeBinding {
        generation: 1,
        grants: vec![Grant {
            subject: proof[0].clone(),
            role: Role::Owner,
        }],
    };
    verify_rotation(&statement.lineage, &owner, &rotation).unwrap();
    assert_eq!(
        verify_rotation(&statement.lineage, &binding, &rotation)
            .unwrap_err()
            .to_string(),
        "unauthorized App publisher rotation"
    );
    let mut raw = proof.clone();
    raw[2] =
        "7ybdjsLMmv3wsPe1x0cCFkylMDh1y5qDYvRkN6u99bYov02Y2Kr2pH65b5bR7ZAdemiT/LIgzu56S16ShKHOCg=="
            .into();
    assert_eq!(
        check_proof(&statement, &binding, &raw)
            .unwrap_err()
            .to_string(),
        "invalid App signature"
    );
    binding.generation = 2;
    assert_eq!(
        check_proof(&statement, &binding, proof)
            .unwrap_err()
            .to_string(),
        "App signer not authorized at this scope and generation"
    );
    binding.generation = 1;
    binding.grants[0].role = Role::Publisher {
        packages: Some(vec!["another".into()]),
        advise: false,
    };
    assert_eq!(
        check_proof(&statement, &binding, proof)
            .unwrap_err()
            .to_string(),
        "App signer not authorized at this scope and generation"
    );
}

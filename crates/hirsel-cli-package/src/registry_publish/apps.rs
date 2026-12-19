use super::signer::Signers;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use hirsel_code_admission::app::distribution::{
    ReleaseStatement,
    registry::{
        Publisher, check_libraries, check_proof, number, publication_intent, resolve_at,
        verify_file, verify_signature,
    },
};
use hirsel_core_driver::app::distribution::{Portable, Signing};
use hirsel_core_ids::hex;
use hirsel_pkg::package_content::Root;
use hirsel_pkg_registry::{package_sources::PackageSources, registry_fetch::now};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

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

mod submit;
pub use submit::publish;

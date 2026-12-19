use super::super::{
    contract::{self, Outcome, Refusal},
    wire,
};
use super::*;

pub fn publish(
    store: &PackageSources,
    item: &crate::apps::Resolved,
    key: Option<String>,
    agent: Option<String>,
    output: Option<&std::path::Path>,
    dry: bool,
) -> contract::Result<Outcome> {
    let mut submitted = false;
    let result = if dry {
        if output.is_some() || key.is_some() || agent.is_some() {
            return Err(Refusal::usage(
                "App dry run takes no export path or signing key",
            ));
        }
        publication_plan(item)
    } else {
        submit(&mut submitted, store, item, key, agent, output)
    };
    match result {
        Ok(value) => {
            let text = serde_json::to_string_pretty(&value).map_err(Refusal::internal)?;
            Ok(Outcome::new(value, Vec::new(), vec![text]).dry_run(dry))
        }
        Err(e) if submitted => Err(Refusal::retry(
            hirsel_envelope::RefusalCode::RegistryTrust,
            format!(
                "Registry receipt received, verification or export incomplete. Retry the identical App submission. {e}"
            ),
            1,
        )),
        Err(e) => Err(match e.downcast::<Refusal>() {
            Ok(failure) => *failure,
            Err(e) => Refusal::trust(e),
        }),
    }
}

fn loopback(statement: &ReleaseStatement) -> Result<()> {
    let authority = statement.lineage.origin.authority();
    let address = authority
        .parse::<std::net::SocketAddr>()
        .map_err(|_| "App submission requires a disposable loopback registry")?;
    if !address.ip().is_loopback() {
        return Err("App submission requires a disposable loopback registry".into());
    }
    Ok(())
}

fn submit(
    submitted: &mut bool,
    store: &PackageSources,
    item: &crate::apps::Resolved,
    key: Option<String>,
    agent: Option<String>,
    output: Option<&std::path::Path>,
) -> Result<Value> {
    let statement = item
        .app
        .release
        .as_ref()
        .ok_or("App publication requires a signed archive")?;
    loopback(statement)?;
    let mut staged = output
        .map(|p| -> Result<_> {
            if p.try_exists()? || p.is_symlink() {
                return Err("App export output already exists".into());
            }
            let dir = p
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(std::path::Path::new("."));
            Ok((tempfile::NamedTempFile::new_in(dir)?, p))
        })
        .transpose()?;
    let mut report = publication_plan(item)?;
    let publisher = Publisher::load(store, &statement.scoped_name, false)?;
    let prefix = item.prefix.as_ref().ok_or("missing verified App proof")?;
    if publisher.lineage != statement.lineage
        || publisher.binding().generation != number(&prefix["generation"])?
    {
        return Err("App publisher changed after file verification".into());
    }
    let archive = item.app.content.archive(None)?;
    let intent = &report["submission"]["intent"];
    let bytes = serde_json::to_vec(intent)?;
    let mut signers = Signers::discover(key, agent)?;
    let proof = signers.app(
        statement,
        publisher.binding(),
        &bytes,
        Some(&prefix["subject"]),
    )?;
    check_proof(statement, publisher.binding(), &proof)?;
    verify_signature(&proof[0], &bytes, &proof[3])?;
    let mapping = statement.mapping()?;
    let metadata = json!([
        "publish-app-v1",
        report["submission"]["statement"],
        intent[6][1],
        intent[6][2],
        proof
    ]);
    let client = &publisher.client;
    let receipt = wire::submit_app(
        store,
        client,
        Root(mapping),
        &metadata,
        &archive,
        &proof.to_string(),
    )?;
    *submitted = true;
    let head = receipt.covering_head(client)?;
    let leaf = client
        .release_entry(&head, receipt.index)
        .map_err(|e| e.to_string())?;
    if leaf[0] != "app-release-v1"
        || leaf[1] != metadata[1]
        || leaf[2] != metadata[2]
        || leaf[3] != metadata[3]
    {
        return Err("App registry receipt names another release".into());
    }
    let reference = format!("{}@{}", statement.scoped_name, statement.version);
    let (observed, content, status) = resolve_at(client.after_submit(), &reference)?;
    if &observed != statement || content != archive {
        return Err("App registry inclusion differs from the reviewed submission".into());
    }
    check_libraries(&status, item.app.content.libraries().map(|(root, _)| root))?;
    if let Some((mut temp, target)) = staged.take() {
        let evidence = client
            .after_submit()
            .app_export(
                &head,
                &statement.lineage.scope,
                now().map_err(|e| e.to_string())?,
                Some(receipt.index),
            )
            .map_err(|e| e.to_string())?;
        let mut sign = |wire: [u8; 32]| {
            let proof = signers
                .app(
                    statement,
                    publisher.binding(),
                    &wire,
                    Some(&prefix["subject"]),
                )
                .map_err(|e| e.to_string())?;
            let proof = serde_json::to_vec(&(proof, &evidence)).map_err(|e| e.to_string())?;
            verify_file(client, statement, wire, &proof)
                .and_then(|file| file.finish(item.app.content.libraries().map(|(root, _)| root)))
                .map_err(|e| e.to_string())?;
            Ok(proof)
        };
        let export = item.app.content.archive(Some(Signing {
            statement,
            sign: &mut sign,
        }))?;
        std::io::Write::write_all(&mut temp, &export)?;
        temp.persist_noclobber(target)?;
        report["output"] = json!(target);
    }
    report["effects"] = "registry".into();
    report["inclusion"] = json!({"index":receipt.index.to_string(),"size":head.size().to_string(),"head":hex::encode(&head.root())});
    Ok(report)
}

use super::{Bindings, Envelope, Failure, Inputs, Install, Target, hex};
use crate::operator_cli::{finite::ContractMode, request_id, revision, wait::Wait};
use hirsel_cli_args::{DecideOption, Request};
use hirsel_cli_launcher::operator_cli::receipt::{operations_dir, persist};
use hirsel_core_ids::CompilerIdentity;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Frozen {
    previous: Option<super::Previous>,
    context: Option<String>,
    package_store: Option<PathBuf>,
    code: Option<PathBuf>,
    settings: Vec<String>,
    offline: bool,
    registry: Option<String>,
    target: Value,
    result: Value,
}

pub(super) fn stale() -> Failure {
    Failure::input(
        "approve",
        "APP-STALE: installation differs from its reviewed plan",
    )
}

pub(in crate::operator_cli) fn limits(bounds: &crate::operator::Bounds) -> Value {
    json!({
        "recipe_bytes":bounds.recipe_bytes, "closure_objects":bounds.closure_objects,
        "object_bytes":bounds.object_bytes, "decoded_bytes":bounds.decoded_bytes,
        "members":bounds.members, "edges":bounds.edges, "source_bytes":bounds.source_bytes,
        "manifest_bytes":bounds.manifest_bytes, "reply_bytes":bounds.reply_bytes,
    })
}

fn file(authority: u128, id: &[u8]) -> Result<PathBuf, Failure> {
    Ok(operations_dir()?.join(format!("app-{authority:032x}-{}.json", hex::encode(id))))
}

fn load(path: &Path) -> Result<Frozen, Failure> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let f = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)
        .map_err(Failure::io)?;
    let m = f.metadata().map_err(Failure::io)?;
    if !m.is_file() || m.uid() != crate::operator::operator_uid() || m.mode() & 0o077 != 0 {
        return Err(stale());
    }
    serde_json::from_reader(f).map_err(|_| stale())
}

pub(super) fn save(
    plan: &Install<'_>,
    inputs: &Inputs,
    resolved: &hirsel_cli_package::apps::Resolved,
    previous: Option<super::Previous>,
    host: &Target,
    id: &[u8],
    env: &mut Envelope,
) -> Result<(), Failure> {
    let authority = host.authority()?;
    let path = file(authority, id)?;
    let registry = if !plan.reference.ends_with(".hpkg") && !plan.reference.starts_with("github:") {
        let s = resolved.app.release.as_ref().ok_or_else(stale)?;
        Some(format!("{}@{}", s.scoped_name, s.version))
    } else {
        None
    };
    let frozen = Frozen {
        previous,
        context: plan.context.map(str::to_owned),
        package_store: plan.cache.map(Path::to_owned),
        code: inputs.code.clone(),
        settings: inputs.settings.clone(),
        offline: plan.offline,
        registry,
        target: json!(host),
        result: env.result_ref().clone(),
    };
    match persist(&path, &frozen) {
        Ok(()) => (),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists && load(&path)?.result == frozen.result => {
        }
        Err(e) => return Err(Failure::io(e)),
    }
    if frozen.registry.is_none() {
        publish_archive(&path.with_extension("hpkg"), resolved.archive())?;
    }
    env.operation_mut()["id"] = format!("app/{authority:032x}/{}", hex::encode(id)).into();
    Ok(())
}

/// Publish the reviewed archive once. A replay with the same bytes is accepted; different
/// bytes under the same name are refused and the existing archive stays as it was.
fn publish_archive(archive: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let dir = archive.parent().ok_or_else(stale)?;
    let mut f = tempfile::NamedTempFile::new_in(dir).map_err(Failure::io)?;
    f.write_all(bytes).map_err(Failure::io)?;
    let (_, staged) = f.into_parts();
    match hirsel_durable_publish::durable_publish_new(&staged, archive) {
        Ok(()) => staged.keep().map(drop).map_err(|e| Failure::io(e.error)),
        Err(e)
            if e.kind() == io::ErrorKind::AlreadyExists
                && hirsel_cli_package::apps::file(archive).is_ok_and(|old| old == bytes) =>
        {
            Ok(())
        }
        Err(e) => Err(Failure::io(e)),
    }
}

pub(in crate::operator_cli) fn decide(
    compiler: CompilerIdentity,
    req: Request<DecideOption>,
    reply: Value,
    env: &mut Envelope,
) -> Result<(), Failure> {
    let mut context = None;
    let mut wait = None;
    for opt in req.options {
        match opt {
            DecideOption::Context(v) => context = Some(v),
            DecideOption::Wait(v) => {
                wait = Some(Wait::start_deploy(v)?);
                env.contract = ContractMode::Wait
            }
            DecideOption::Json => (),
            _ => {
                return Err(Failure::input(
                    "approve",
                    "installation decision requires only the exact @PLAN file",
                ));
            }
        }
    }
    if reply["contract"] != "plan"
        || reply["exit"] != 0
        || reply["outcome"]["effect"] != "none"
        || reply["outcome"]["kind"] != "Planned"
    {
        return Err(stale());
    }
    let operation = &reply["operation"];
    let request = operation["request_id"].as_str().ok_or_else(stale)?;
    let id = request_id(Some(request.into())).map_err(|_| stale())?;
    let authority = reply["target"]["authority"]
        .as_str()
        .and_then(hirsel_cli_args::catalog_id)
        .ok_or_else(stale)?;
    if operation["id"] != format!("app/{authority:032x}/{}", hex::encode(&id)) {
        return Err(stale());
    }
    if reply["command"] == "rollback" && operation["kind"] == "deployment_rollback" {
        let host = Target::resolve(context.as_deref())?;
        if json!(host) != reply["target"] {
            return Err(stale());
        }
        return revision::rollback(
            compiler,
            operation["rolled_back_revision"]
                .as_str()
                .ok_or_else(stale)?,
            &host,
            &id,
            revision::Rollback::Decide(&reply),
            wait.as_ref(),
            env,
        );
    }
    let path = file(authority, &id)?;
    let frozen = load(&path)?;
    let report = &frozen.result["distribution"];
    let updating = report["action"] == "update";
    if frozen.result != reply["result"]
        || frozen.target != reply["target"]
        || report["operation"] != request
        || report["reviewable"] != true
        || reply["command"] != if updating { "update" } else { "deploy" }
    {
        return Err(stale());
    }
    let archive = path.with_extension("hpkg");
    let reference = frozen
        .registry
        .as_deref()
        .or_else(|| archive.to_str())
        .ok_or_else(stale)?;
    let bindings =
        Bindings::Keyed(serde_json::from_value(report["recipes"].clone()).map_err(|_| stale())?);
    Install {
        alias: report["alias"].as_str().ok_or_else(stale)?,
        update: updating,
        reference,
        pin: report["root"].as_str(),
        cache: frozen.package_store.as_deref(),
        offline: frozen.offline,
        context: context.as_deref().or(frozen.context.as_deref()),
        request: Some(request.into()),
        recipes: &bindings,
        approval: Some(&reply),
        wait: wait.as_ref(),
        static_only: false,
    }
    .review(
        compiler,
        Inputs {
            code: frozen.code,
            settings: frozen.settings,
            ..Default::default()
        },
        env,
    )
}

pub(super) fn archive(host: &Target, id: &[u8]) -> Result<PathBuf, Failure> {
    Ok(file(host.authority()?, id)?.with_extension("hpkg"))
}

// A member can resume independently of the original deployment revision decision. Check the
// saved rows against the archive on both paths, including offers on publications.
pub(super) fn check_declarations(
    report: &Value,
    resolved: &hirsel_cli_package::apps::Resolved,
) -> Result<(), Failure> {
    let content = &resolved.app.content;
    if report["evidence"] != hex::encode(&resolved.evidence)
        || report["declarations"] != hex::encode(&content.declarations().0)
        || report["permissions"] != json!(content.permissions())
        || report["publications"] != json!(content.publications())
    {
        return Err(stale());
    }
    Ok(())
}

pub(in crate::operator_cli) fn reopen(
    compiler: CompilerIdentity,
    inputs: &Inputs,
) -> Result<
    (
        hirsel_cli_package::apps::Resolved,
        hirsel_cli_launcher::operator_cli::config::GroupPlan,
    ),
    Failure,
> {
    use super::super::Evaluator;
    use hirsel_cli_launcher::operator_cli::config;
    use hirsel_code_admission::app::{Command, Selection, distribution::SiteBindings};
    let frozen = load(&inputs.manifest.with_extension("json"))?;
    let report = &frozen.result["distribution"];
    let store = hirsel_config_schema::user_config::compiler_store().map_err(Failure::io)?;
    let mut evaluator = Evaluator::new(compiler, &store).map_err(Failure::io)?;
    let selection = Selection {
        command: Command::Deploy,
        offline: frozen.offline,
        ..Default::default()
    };
    let reference = frozen
        .registry
        .as_deref()
        .or_else(|| inputs.manifest.to_str())
        .ok_or_else(stale)?;
    let bad = |why: String| Failure::input("app", why);
    let resolved = hirsel_cli_package::apps::resolve(
        &mut evaluator,
        reference,
        report["root"].as_str(),
        &selection,
        frozen.package_store.as_deref(),
        frozen.offline,
    )
    .map_err(|e| bad(e.to_string()))?;
    check_declarations(report, &resolved)?;
    if report["recipes"] != json!(inputs.recipes) || inputs.code != frozen.code {
        return Err(stale());
    }
    let sites: Vec<String> =
        serde_json::from_value(report["bindings"].clone()).map_err(|_| stale())?;
    let bindings = SiteBindings::parse(&sites).map_err(bad)?;
    let capture = evaluator
        .revalidate(&resolved.app.plan)
        .map_err(super::refusal)?;
    let mut plan = evaluator
        .check_at(&capture, &selection, &bindings)
        .map_err(super::refusal)?;
    let mut fronts = frozen
        .settings
        .iter()
        .filter(|s| s.starts_with(super::super::FRONT))
        .cloned()
        .collect::<Vec<_>>();
    super::super::bind_fronts(&mut plan, &mut fronts)?;
    super::bind(&mut plan, &Bindings::Keyed(inputs.recipes.clone()))?;
    config::settle(&mut plan).map_err(bad)?;
    let declaration = config::Declaration::from_plan(&plan, &capture, &inputs.settings)
        .map_err(|e| bad(e.to_string()))?;
    let member = inputs.member.as_deref().ok_or_else(stale)?;
    let group = declaration.group(member).map_err(|e| bad(e.to_string()))?;
    Ok((resolved, group))
}

pub(super) fn check(
    saved: &Value,
    host: &Target,
    update: bool,
    alias: &str,
    offline: bool,
    inputs: &Inputs,
) -> Result<Option<super::Previous>, Failure> {
    let report = &saved["result"]["distribution"];
    let id = request_id(Some(
        report["operation"].as_str().ok_or_else(stale)?.to_owned(),
    ))
    .map_err(|_| stale())?;
    let authority = host.authority()?;
    let frozen = load(&file(authority, &id)?)?;
    if frozen.offline != offline
        || frozen.settings != inputs.settings
        || frozen.code != inputs.code
        || frozen.previous.is_some() != update
        || saved["operation"]["request_id"] != report["operation"]
        || saved["operation"]["kind"] != "deployment"
        || saved["operation"]["id"] != format!("app/{authority:032x}/{}", hex::encode(&id))
        || saved["outcome"]["effect"] != "none"
        || saved["outcome"]["kind"] != "Planned"
        || saved["target"] != json!(host)
        || saved["target"] != frozen.target
        || saved["result"] != frozen.result
        || report["reviewable"] != true
        || report["alias"] != alias
        || saved["command"] != if update { "update" } else { "deploy" }
    {
        return Err(stale());
    }
    Ok(frozen.previous)
}

#[test]
fn resumed_member_refuses_permissions_outside_the_checked_declarations() {
    use super::super::Evaluator;
    use hirsel_code_admission::app::{Command, Selection};
    use hirsel_core_driver::app::{Discovery, discover};
    use std::fs;
    use std::os::unix::fs::DirBuilderExt;

    let project = crate::operator_cli::app_deploy_law::project();
    let Discovery::Composition(capture) =
        discover(project.path(), Path::new("app.hirsel")).unwrap()
    else {
        panic!("expected an App");
    };
    let dir = tempfile::tempdir().unwrap();
    let compiler = crate::TEST_COMPILER;
    let mut evaluator = Evaluator::new(compiler, dir.path()).unwrap();
    let selection = Selection {
        command: Command::Deploy,
        offline: true,
        ..Default::default()
    };
    let (content, _) = evaluator.portable(&capture, &selection).unwrap();
    let inputs = Inputs {
        manifest: dir.path().join("operations/app.hpkg"),
        member: Some("api".into()),
        ..Default::default()
    };
    fs::DirBuilder::new()
        .mode(0o700)
        .create(dir.path().join("operations"))
        .unwrap();
    fs::write(&inputs.manifest, content.archive(None).unwrap()).unwrap();
    let resolved = hirsel_cli_package::apps::resolve(
        &mut evaluator,
        inputs.manifest.to_str().unwrap(),
        Some(&format!("sha256:{}", hex::encode(&content.root().0))),
        &selection,
        None,
        true,
    )
    .unwrap();
    let (_, mut report) = resolved.review("example", false, None, None, &[]).unwrap();
    report["recipes"] = json!(inputs.recipes);
    assert_eq!(
        report["declarations"],
        hex::encode(&content.declarations().0)
    );
    assert_eq!(report["permissions"]["api"], json!([]));
    let mut frozen = Frozen {
        previous: None,
        context: None,
        package_store: None,
        code: None,
        settings: vec![],
        offline: true,
        registry: None,
        target: Value::Null,
        result: json!({"distribution":report}),
    };
    let path = inputs.manifest.with_extension("json");
    persist(&path, &frozen).unwrap();
    reopen(compiler, &inputs).unwrap();

    // Keep the original archive, evidence and D. Only the saved offer map changes.
    frozen.result["distribution"]["permissions"]["api"] = json!([{
        "member":"api", "key":"double", "interface":"numbers", "identity":[3, 1],
        "kind":"Compute", "recovery":null, "args_fp":10214084778917392428u64,
        "result_fp":10214084778917392428u64, "args_max":8, "reply_max":8192,
        "review":"Double a number"
    }]);
    fs::write(path, serde_json::to_vec(&frozen).unwrap()).unwrap();
    let failure = reopen(compiler, &inputs)
        .err()
        .expect("unreviewed offer accepted");
    assert_eq!(failure.to_string(), stale().to_string());
}

/// An approval names one archive. Saving the same review again must not fail, but no later
/// save may replace the bytes the operator approved, and a failed publish must not look saved.
#[test]
fn approved_archive_replays_identically_and_never_changes() {
    use std::fs;

    let dir = tempfile::tempdir().unwrap();
    let archive = dir.path().join("app-01-02.hpkg");
    let approved = b"approved archive bytes".as_slice();
    publish_archive(&archive, approved).unwrap();
    assert_eq!(fs::read(&archive).unwrap(), approved);

    publish_archive(&archive, approved).expect("identical replay refused");
    assert_eq!(fs::read(&archive).unwrap(), approved);

    publish_archive(&archive, b"substituted archive bytes").expect_err("changed archive accepted");
    assert_eq!(fs::read(&archive).unwrap(), approved);
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(
        names,
        [archive.file_name().unwrap()],
        "staged copy left behind"
    );

    let missing = dir.path().join("gone/app-01-02.hpkg");
    publish_archive(&missing, approved).expect_err("failed publish reported as saved");
    assert!(!missing.exists());
}

//! `deploy --plan --offline`: lower and check a release with local evidence and no host.
use super::{
    Approvals, config,
    finite::{Envelope, Failure},
    receipt::Inputs,
    submit::intent,
    template_audit::TemplateAudit,
};
use crate::operator::{Input, Registration, StackCondition};
use hirsel_cli_launcher::toolchain::OfflinePreflight;
use hirsel_core_ids::hex;
use serde_json::{Value, json};
use std::path::Path;

/// The parent operation this machine recorded for `request`, read from its private
/// operations directory without any Catalog. A dispatch marker without its parent map is
/// an unresolved operation, never a fresh start.
pub(super) fn recorded(request: &[u8], env: &mut Envelope) -> Result<(), Failure> {
    let id = hex::encode(request);
    let Some(parent) = super::receipt::fleet::Parent::load(request)? else {
        env.set_operation(json!({"kind": "stack", "request_id": id, "recorded": false}));
        return Ok(());
    };
    let dispatch = if parent.issued()? { "possible" } else { "none" };
    env.set_operation(json!({
        "kind": "stack",
        "request_id": id,
        "recorded": true,
        "review_digest": parent.review_digest,
        "children": parent.children(),
        "dispatch": dispatch,
    }));
    Ok(())
}

fn registration_json(g: &Registration, spread: Option<&[String]>) -> Value {
    json!({
        "name": g.name,
        "tenant": g.tenant,
        "listen": g.listen,
        "stream_listen": g.stream_listen,
        "trusted": g.trusted,
        "memory_bytes": g.memory.map(|v| v.to_string()),
        "args": g.args,
        "package_roots": g.packages.iter().map(|v| hex::encode(v)).collect::<Vec<_>>(),
        "recording": g.record.as_ref().map(|r| json!({
            "retention_seconds": r.retention_s.to_string(),
        })),
        "pitr_days": g.pitr_days,
        "spread": spread,
        "places": super::plan_render::classes_json(&g.classes, &g.tenant, &g.name, true),
        "fronts": super::plan_render::fronts_json(&g.fronts),
        "assets": g.assets.as_ref().map(|a| json!({
            "roots": a.roots,
            "files": a.files.len(),
        })),
    })
}

fn offline_resolve_member(
    preflight: &mut OfflinePreflight,
    inputs: &Inputs,
    bounds: &crate::operator::Bounds,
    group: config::GroupPlan,
    plan: &mut Value,
    text: &mut Vec<String>,
) -> Result<(Registration, Option<(Input, Approvals)>), Failure> {
    let recipe = inputs.recipe_for(&group)?;
    plan["recipe"] = json!(recipe);
    plan["recipe_resolved"] = json!(false);
    let resolve_locally = recipe.is_some()
        || inputs.source.is_some()
        || inputs
            .manifest
            .file_name()
            .is_some_and(|name| name == "hirsel.hcfg");
    if !resolve_locally {
        plan["recipe_unresolved"] =
            json!("the member declares no recipe; pass --source ROOT to check its package");
        return Ok((group.registration, None));
    }
    match inputs.resolve_submission(&group, bounds, None) {
        Ok(submission) => {
            let prepared = inputs.prepare_registration(
                TemplateAudit::Offline(preflight),
                bounds,
                group,
                submission,
            )?;
            plan["recipe_resolved"] = json!(prepared.upload.is_some());
            if let Some(raw) = prepared
                .upload
                .as_ref()
                .and_then(|upload| upload.recipe.launch.sizing.as_deref())
            {
                let proof = crate::sizing::read(raw).map_err(Failure::damaged)?;
                plan["sizing"] = proof.json;
                text.extend(proof.lines);
            }
            Ok((
                prepared.registration,
                Some((prepared.input, prepared.approvals)),
            ))
        }
        Err(error) if error.is_recipe_not_local() => {
            plan["recipe_unresolved"] = json!(error.to_string());
            Ok((group.registration, None))
        }
        Err(error) => Err(error),
    }
}

/// The first thing an operator can fix locally before planning online.
fn local_blocker(member: &str, root: &Value) -> Option<String> {
    if let Some(why) = root["recipe_unresolved"].as_str() {
        return Some(format!("{member}: {why}"));
    }
    let unbound = root["unbound_templates"].as_array()?;
    Some(format!(
        "{member}: bind a recipe for templates {}",
        unbound
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

fn mark_unchecked(env: &mut Envelope, unchecked: &[String], revision: bool) {
    env.result_mut()["unchecked"] = json!(unchecked);
    if unchecked.is_empty() {
        return;
    }
    let frame = if revision {
        ", sizing and the StackSave frame"
    } else {
        " and sizing"
    };
    env.outcome.phase = Some(format!(
        "unchecked {}: no local input, so templates, grants{frame} were not checked (see recipe_unresolved)",
        unchecked.join(", ")
    ));
}

/// Sealed Secret bindings by name and policy. The host resolves their bytes; a plan never holds them.
fn sealed_json(sealed: &[(String, String)]) -> Value {
    sealed
        .iter()
        .map(|(source, policy)| {
            json!({"name": source.strip_prefix("sealed:").unwrap_or(source), "policy": policy})
        })
        .collect()
}

/// A live precondition with every optional field present at its widest, so an offline
/// frame is never smaller than the live one.
fn widest_subject(name: &str) -> crate::operator::Precondition {
    crate::operator::Precondition {
        name: name.to_owned(),
        generation: u64::MAX,
        predecessor: Some(u64::MAX),
        assembly: vec![0; 32],
        store_id: Some(crate::operator::CatalogStore {
            hi: u64::MAX,
            lo: u64::MAX,
        }),
        policy_digest: vec![0; 32],
    }
}

pub(super) fn offline_plan(
    compiler: hirsel_core_ids::CompilerIdentity,
    mut inputs: Inputs,
    declaration: config::Declaration,
    selected: Option<&str>,
    env: &mut Envelope,
) -> Result<(), Failure> {
    let offline_state = Path::new(crate::launcher::up::STATE);
    let policy = crate::launch_settings::HostPolicy::resolve(
        &mut hirsel_config_schema::launch::Assignments::default(),
        None,
    )
    .map_err(Failure::damaged)?;
    let bounds = super::bounds::to_wire(
        &hirsel_core_driver::code_admission::limits::control_limits(),
        policy,
        offline_state,
    )
    .map_err(Failure::io)?;
    env.set_target(json!({
        "mode": "offline",
        "state": offline_state,
        "target": bounds.target,
    }));
    env.set_outcome("Planned", super::finite::Effect::None);
    let mut preflight = OfflinePreflight::new(compiler);
    let mut unchecked = Vec::new();
    if declaration.saves_revision() {
        if selected.is_some() {
            return Err(Failure::input(
                "group",
                "an App release deploys every member and requires a whole-host context",
            ));
        }
        let mut roots = Vec::new();
        let mut unresolved = Vec::new();
        let mut revision_roots = Some(Vec::new());
        let mut topology = Vec::new();
        let mut blocker = None;
        let mut desired = None;
        for member in declaration.members() {
            let group = declaration
                .preview_group(member)
                .map_err(|why| Failure::input("manifest", why))?;
            let unbound = group.unbound.clone();
            let job = group.job;
            let member_dependencies = group.dependencies.clone();
            let secrets = sealed_json(&group.sealed);
            desired = Some(hex::encode(&group.desired_digest));
            let spread = group.spread.clone();
            let dependencies = group
                .dependencies
                .iter()
                .map(|dep| {
                    let condition = match dep.condition {
                        StackCondition::StackStarted => "started",
                        StackCondition::StackHealthy => "healthy",
                        StackCondition::StackCompletedJob => "completed_job",
                    };
                    json!({
                        "group": dep.group,
                        "condition": condition,
                        "optional": dep.optional,
                    })
                })
                .collect::<Vec<_>>();
            let mut member_inputs = inputs.clone();
            member_inputs.member = Some(member.to_owned());
            let mut root = json!({
                "group": member,
                "role": if job { "Job" } else { "Root" },
                "dependencies": dependencies.clone(),
                "secrets": secrets,
            });
            let (registration, input) = offline_resolve_member(
                &mut preflight,
                &member_inputs,
                &bounds,
                group,
                &mut root,
                &mut env.text,
            )?;
            if !unbound.is_empty() {
                root["unbound_templates"] = json!(unbound);
            }
            let input = input.filter(|_| unbound.is_empty());
            if root.get("recipe_unresolved").is_some() || !unbound.is_empty() {
                unresolved.push(member.to_owned());
            }
            super::pitr::offline_retention_refusal(member, &registration)?;
            topology.push(super::topology::offline_root(
                member,
                &registration,
                spread.as_deref(),
                &bounds.target,
                &json!(dependencies),
                &root,
            ));
            if blocker.is_none() {
                blocker = local_blocker(member, &root);
            }
            root["create"] = registration_json(&registration, spread.as_deref());
            roots.push(root);
            if input.is_none() {
                unchecked.push(member.to_owned());
            }
            revision_roots = match (revision_roots, input) {
                (Some(mut revision_roots), Some((input, approvals))) => {
                    let ask = intent(
                        &[0; 16],
                        widest_subject(&registration.name),
                        registration,
                        input,
                        approvals,
                        true,
                    )?;
                    revision_roots.push(super::revision::member_root(
                        &ask,
                        member_dependencies,
                        job,
                    ));
                    Some(revision_roots)
                }
                _ => None,
            };
        }
        let revision_name = declaration
            .installation
            .as_ref()
            .map(|i| i.revision_name())
            .or_else(|| declaration.revision.clone())
            .expect("a release names its revision");
        if let Some(revision_roots) = revision_roots {
            super::revision::fits_frame(&crate::operator::StackPlan {
                installation: declaration.installation.clone(),
                name: revision_name.clone(),
                previous: Some(vec![0; 32]),
                parallel: revision_roots.len() as u64,
                roots: revision_roots,
            })?;
        }
        env.set_result(json!({
            "mode": "offline",
            "stack": revision_name,
            "desired_digest": desired,
            "roots": roots,
            "unresolved": unresolved,
        }));
        super::topology::offline(topology, blocker, env);
        mark_unchecked(env, &unchecked, true);
        return Ok(());
    }
    inputs.member = super::observe::selection(selected)?.map(|(name, _)| name.to_owned());
    let names = declaration.members();
    let single = match (inputs.member.as_deref(), names.as_slice()) {
        (Some(name), _) => name,
        (None, [only]) => only,
        _ => return Err(Failure::input("group", "select a root")),
    };
    let group = declaration
        .preview_group(single)
        .map_err(|why| Failure::input("manifest", why))?;
    let desired = hex::encode(&group.desired_digest);
    let spread = group.spread.clone();
    let mut result = json!({
        "mode": "offline",
        "desired_digest": desired,
        "secrets": sealed_json(&group.sealed),
    });
    if !group.unbound.is_empty() {
        result["unbound_templates"] = json!(group.unbound);
    }
    let (registration, input) = offline_resolve_member(
        &mut preflight,
        &inputs,
        &bounds,
        group,
        &mut result,
        &mut env.text,
    )?;
    super::pitr::offline_retention_refusal(single, &registration)?;
    let root = super::topology::offline_root(
        single,
        &registration,
        spread.as_deref(),
        &bounds.target,
        &json!([]),
        &result,
    );
    let blocker = local_blocker(single, &result);
    result["create"] = registration_json(&registration, spread.as_deref());
    env.set_result(result);
    super::topology::offline(vec![root], blocker, env);
    if input.is_none() {
        unchecked.push(single.to_owned());
    }
    mark_unchecked(env, &unchecked, false);
    Ok(())
}

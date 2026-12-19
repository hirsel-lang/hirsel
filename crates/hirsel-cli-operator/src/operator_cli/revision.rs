use super::{
    Approvals, Upload,
    config::Declaration,
    context::Target,
    conversation::{Exchange, locate},
    decision::{self, DeployApprove},
    finite::{Effect, Envelope, Failure},
    receipt::{
        Inputs, Location, Receipt, digest,
        fleet::{self, Parent, Review},
    },
    submit::save_intent,
    topology::Reason,
    wait::Wait,
};
use crate::{
    launcher::session::Wire,
    operator::{
        Answer, Ask, DeploymentDependency, DeploymentMember, DeploymentPlan,
        DeploymentRollbackAction, Disposal, Input,
    },
};
use hirsel_core_ids::hex;
use serde_json::json;
use sha2::{Digest, Sha256};

pub(super) fn fits_frame(revision: &DeploymentPlan) -> Result<(), Failure> {
    let ask = Ask::Pinned(0, 0, Ask::DeploymentSave(revision.clone()).encode());
    let (name, count) = (&revision.name, revision.roots.len());
    let object = format!("the DeploymentSave of deployment revision `{name}` ({count} members)");
    crate::operator::fits_frame(&object, ask.encode().len()).map_err(Failure::io)
}

pub(super) fn member(begin: &Ask, deps: Vec<DeploymentDependency>, job: bool) -> DeploymentMember {
    let begin = begin.encode();
    DeploymentMember {
        intent_digest: Sha256::digest(&begin).to_vec(),
        begin,
        dependencies: deps,
        job,
    }
}

fn query(
    target: &Target,
    authority: u128,
    ask: &Ask,
    wait: Option<&Wait>,
    effect: Effect,
) -> Result<Answer, Failure> {
    target
        .query(authority, ask, wait)
        .map_err(|e| fleet::catalog(e, effect))
}

fn refused(class: crate::operator::Class, detail: String) -> Failure {
    fleet::catalog(Failure::authority(class, detail), Effect::None)
}

fn retained_members(
    declaration: &Declaration,
    target: &Target,
    authority: u128,
    wait: Option<&Wait>,
) -> Result<std::collections::BTreeMap<String, (Vec<u8>, DeploymentMember)>, Failure> {
    let mut retained = std::collections::BTreeMap::new();
    let (Some(next), Some(previous)) = (&declaration.installation, &declaration.previous) else {
        return Ok(retained);
    };
    let saved = match query(
        target,
        authority,
        &Ask::InstallationIntent(previous.clone()),
        wait,
        Effect::None,
    )? {
        Answer::InstallationIntent(saved) => saved,
        Answer::Error(c, v) => return Err(refused(c, v)),
        _ => {
            return Err(Failure::damaged(
                "OutcomeUnknown: expected saved installation intents",
            ));
        }
    };
    let prior = saved
        .installation
        .ok_or_else(|| Failure::damaged("OutcomeUnknown: missing installation"))?;
    if prior.rollback.is_some()
        || next.release != prior.release
        || next.install_id != prior.install_id
        || next.root != prior.root
        || next.declarations != prior.declarations
        || next.bindings != prior.bindings
    {
        return Ok(retained);
    }
    let status = match query(
        target,
        authority,
        &Ask::DeploymentStatus(previous.clone()),
        wait,
        Effect::None,
    )? {
        Answer::DeploymentStatus(hash, _, rows)
            if hash == *previous && rows.len() == saved.roots.len() =>
        {
            rows
        }
        Answer::Error(c, v) => return Err(refused(c, v)),
        _ => {
            return Err(Failure::damaged(
                "OutcomeUnknown: expected saved installation receipts",
            ));
        }
    };
    for (row, root) in status.into_iter().zip(saved.roots) {
        if row.intent_digest != root.intent_digest
            || row.intent_digest != Sha256::digest(&root.begin).as_slice()
        {
            return Err(Failure::damaged(
                "OutcomeUnknown: installation receipt differs from the saved intent",
            ));
        }
        if matches!(row.phase, Some(crate::operator::Phase::Installed(..))) {
            retained.insert(row.name, (row.request, root));
        }
    }
    Ok(retained)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn submit(
    compiler: hirsel_core_ids::CompilerIdentity,
    inputs: Inputs,
    declaration: Declaration,
    revision_name: String,
    target: &Target,
    request: &[u8],
    plan: bool,
    approve: Option<&DeployApprove>,
    wait: Option<&Wait>,
    env: &mut Envelope,
    before_effects: &dyn Fn() -> Result<(), Failure>,
) -> Result<(), Failure> {
    let authority = target.authority()?;
    let bounds = target
        .bounds(authority, wait.map(Wait::observer))
        .map_err(|e| fleet::catalog(e, Effect::None))?;
    let distributed = declaration.installation.is_some();
    let mut revision_name = revision_name;
    if let Some(install) = &declaration.installation {
        if install.operation != request
            || install.members != declaration.members()
            || approve.is_some()
        {
            return Err(Failure::input(
                "installation",
                "StalePlan: expected the reviewed operation and complete member set without automatic approvals",
            ));
        }
        revision_name = install.revision_name();
    }
    let prior_parent = Parent::load(request)?;
    let approved = fleet::approval(approve)?;
    let issued = prior_parent
        .as_ref()
        .map(Parent::issued)
        .transpose()?
        .unwrap_or(false);
    if approved.is_some() && prior_parent.is_none() {
        return Err(Failure::input(
            "request-id",
            "OutcomeUnknown: missing reviewed parent operation",
        ));
    }
    let mut retained = retained_members(&declaration, target, authority, wait)?;
    let mut children = Vec::new();
    let mut roots = Vec::new();
    let mut desired = None;
    let mut prepared_roots = Vec::new();
    let mut preflight = hirsel_cli_launcher::toolchain::TemplatePreflight::new(compiler);
    for name in declaration.members() {
        let group = declaration
            .group(name)
            .map_err(|why| Failure::input("manifest", why))?;
        let physical = group.registration.name.clone();
        let job = group.job;
        desired = Some(hex::encode(&group.desired_digest));
        let dependencies = group.dependencies.clone();
        let id = match &prior_parent {
            Some(parent) => parent.child_id(authority, prepared_roots.len(), &physical)?,
            None => super::request_id(None).map_err(|e| Failure::input("request-id", e))?,
        };
        let loc = Location::new(authority, &id)?;
        let prior = loc.read()?;
        if prior_parent.is_some() && prior.is_none() && !retained.contains_key(&physical) {
            return Err(Failure::input(
                "receipt",
                "OutcomeUnknown: missing original child receipt",
            ));
        }
        let mut inputs = inputs.clone();
        inputs.member = Some(name.into());
        let prepared = inputs.prepare(
            &mut preflight,
            &bounds,
            prior.as_ref().map(|r| r.input_digest.as_str()),
            group,
        )?;
        prepared_roots.push((
            physical,
            prior,
            inputs,
            prepared,
            loc,
            id,
            dependencies,
            job,
        ));
    }
    // Recipe verification and capture are local work. No host reply is pending.
    wait.map(Wait::restart).transpose()?;
    let mut receipts = Vec::new();
    for (name, prior, inputs, prepared, loc, id, dependencies, job) in prepared_roots {
        let subject = match prior {
            Some(r) if issued || distributed => r.precondition()?,
            _ => match query(
                target,
                authority,
                &Ask::ObserveGroup(name.clone()),
                wait,
                Effect::None,
            )? {
                Answer::Precondition(p) if p.name == name => p,
                Answer::Error(c, v) => return Err(refused(c, v)),
                _ => {
                    return Err(Failure::damaged(
                        "StalePlan: expected matching group precondition",
                    ));
                }
            },
        };
        if subject.predecessor.is_none()
            && prepared.upload.is_some()
            && !prepared.registration.trusted
        {
            return Err(super::repair::untrusted_author());
        }
        if let Some((request, root)) = retained.remove(&name) {
            let loc = Location::new(authority, &request)?;
            let ask = Ask::decode(&root.begin).map_err(Failure::io)?;
            roots.push(root);
            children.push((name, request, loc, ask, None, None));
            continue;
        }
        let pre = hex::encode(&subject.encode());
        let input_digest = digest(&prepared.input);
        let ask = super::submit::intent(
            &id,
            subject,
            prepared.registration,
            prepared.input,
            prepared.approvals,
            false,
        )?;
        let root = member(&ask, dependencies, job);
        receipts.push((
            children.len(),
            Receipt {
                id: loc.id.clone(),
                intent_digest: hex::encode(&root.intent_digest),
                input_digest,
                subject: pre,
                inputs,
            },
        ));
        roots.push(root);
        children.push((
            name.to_owned(),
            id,
            loc,
            ask,
            prepared.upload,
            prepared.assets,
        ));
    }
    let revision = DeploymentPlan {
        installation: declaration.installation,
        name: revision_name,
        previous: declaration.previous,
        parallel: roots.len() as u64,
        roots,
    };
    env.set_target(json!(target));
    env.set_operation(json!({"kind":"deployment","request_id":hex::encode(request)}));
    fits_frame(&revision)?;
    let mut review = Review::new(request);
    review.revision(authority, &bounds, &revision)?;
    let parent = review.finish();
    if let Some(reply) = &approved {
        parent.approve(reply, &revision.name, desired.as_deref())?;
    }
    if prior_parent.as_ref().is_some_and(|p| p != &parent) {
        return Err(Failure::input(
            "request-id",
            "StalePlan: parent already names a different release",
        ));
    }
    env.operation_mut()["children"] = json!(parent.children());
    env.operation_mut()["review_digest"] = json!(parent.review_digest);
    before_effects().map_err(|e| {
        if e.field() == Some("app") {
            fleet::with_reason(e, Reason::StalePlan)
        } else {
            e
        }
    })?;
    for (index, receipt) in receipts {
        children[index].2.save(&receipt)?;
    }
    if plan {
        parent.record(true)?;
        env.set_outcome("Planned", super::finite::Effect::None);
        env.set_result(json!({"review_digest":parent.review_digest,"desired_digest":desired,"app_key":revision.name}));
        if !distributed {
            return Ok(());
        }
    }
    if let Some(decision) =
        revision.installation_decision((authority >> 64) as u64, authority as u64)
    {
        let install = revision.installation.as_ref().unwrap();
        if plan {
            env.set_outcome("Planned", super::finite::Effect::None);
            env.set_result(json!({"review_digest":parent.review_digest,"installation_decision":hex::encode(&decision), "install_id":hex::encode(&install.install_id), "previous":revision.previous.as_deref().map(hex::encode), "members":install.members,"app_key":revision.name,"desired_digest":desired}));
            return Ok(());
        }
        let stage = hirsel_code_admission::app::distribution::review_digest(
            decision
                .try_into()
                .map_err(|_| Failure::damaged("StalePlan: invalid installation digest"))?,
            compiler,
            &bounds.target,
        );
        if install.decision != stage {
            return Err(Failure::input(
                "installation",
                "StalePlan: the installation differs from its reviewed plan",
            ));
        }
    }
    let expected = fleet::revision(authority, &revision);
    let resume = parent.record(false)?;
    // The deploy idle window starts after the local durability barrier.
    wait.map(Wait::restart).transpose()?;
    if resume {
        env.outcome.effect = Effect::Possible;
    }
    eprintln!("deployment revision request {}", hex::encode(request));
    env.operation_mut()["revision"] = json!(hex::encode(&expected));
    env.operation_mut()["reconciling"] = json!(resume);
    let reconciled = if resume {
        match query(
            target,
            authority,
            &Ask::DeploymentStatus(expected.clone()),
            wait,
            Effect::Possible,
        )? {
            Answer::DeploymentStatus(hash, true, rows)
                if hash == expected && rows.len() == children.len() =>
            {
                Some(rows)
            }
            Answer::Error(crate::operator::Class::UnknownRequest, _) => None,
            Answer::Error(c, v) => return Err(refused(c, v)),
            _ => {
                return Err(Failure::damaged(
                    "OutcomeUnknown: expected the original current deployment revision",
                ));
            }
        }
    } else {
        None
    };
    let (digest, status) = if let Some(rows) = reconciled {
        (expected, rows)
    } else {
        let answer = {
            if let Some(wait) = wait {
                wait.remaining()?;
            }
            let mut connection = target
                .open(authority, wait.map(Wait::observer))
                .map_err(|e| fleet::catalog(e, env.outcome.effect))?;
            env.outcome.effect = Effect::Possible;
            target
                .send(&mut connection, authority, &Ask::DeploymentSave(revision))
                .map_err(|e| fleet::catalog(e, Effect::Possible))?;
            connection
                .recv()
                .map_err(Failure::io)
                .and_then(|a| a.ok_or_else(Failure::disconnected))
                .map_err(|e| fleet::catalog(e, Effect::Possible))?
        };
        let digest = match answer {
            Answer::AlreadyAt {
                recipe,
                desired_digest,
            } => {
                let desired_hex = hex::encode(&desired_digest);
                let recipe_hex = hex::encode(&recipe);
                let mut results = Vec::with_capacity(children.len());
                for (name, _, loc, ask, _, _) in children {
                    let member_recipe = match &ask {
                        Ask::Begin(_, _, crate::operator::BeginInput::Attested(r), ..)
                        | Ask::Begin(_, _, crate::operator::BeginInput::Publication(r), ..) => {
                            hex::encode(r)
                        }
                        _ => recipe_hex.clone(),
                    };
                    env.text
                        .push(format!("{name}: already at recipe {member_recipe}"));
                    results.push(json!({
                        "group": name,
                        "operation": loc.id,
                        "outcome": {"kind": "AlreadyAt", "effect": "none"},
                        "result": {
                            "already_at": true,
                            "recipe": member_recipe,
                        },
                    }));
                }
                env.exit = 0;
                env.exit_class = super::finite::ExitClass::Ok;
                env.error = None;
                env.set_outcome("AlreadyAt", super::finite::Effect::None);
                env.set_result(json!({
                    "already_at": true,
                    "desired_digest": desired_hex,
                    "recipe": (!recipe.is_empty()).then_some(recipe_hex),
                    "roots": results,
                }));
                return Ok(());
            }
            Answer::DeploymentSaved(hash) if hash == expected => hash,
            Answer::Error(c, v) => {
                env.outcome.effect = super::finite::Effect::None;
                return Err(refused(c, v));
            }
            _ => {
                return Err(Failure::damaged(
                    "OutcomeUnknown: expected deployment revision digest",
                ));
            }
        };

        let status = match query(
            target,
            authority,
            &Ask::DeploymentStatus(digest.clone()),
            wait,
            Effect::Possible,
        )? {
            Answer::DeploymentStatus(hash, true, rows)
                if hash == digest && rows.len() == children.len() =>
            {
                rows
            }
            Answer::Error(c, v) => return Err(refused(c, v)),
            _ => {
                return Err(Failure::damaged(
                    "OutcomeUnknown: expected the current deployment revision",
                ));
            }
        };
        (digest, status)
    };
    // Validate the entire answer before any root can be submitted.
    for (intent, row) in parent.children().iter().zip(&status) {
        if row.name != intent.group
            || hex::encode(&row.request) != intent.request
            || hex::encode(&row.intent_digest) != intent.intent_digest
        {
            return Err(Failure::damaged(
                "OutcomeUnknown: deployment revision receipt differs from the saved intent",
            ));
        }
    }
    env.set_result(json!({"desired_digest":desired,"revision":hex::encode(&digest),"roots":[]}));
    for ((_, id, loc, ask, upload, assets), row) in children.into_iter().zip(status) {
        if let Some(crate::operator::Phase::Installed(activation, assembly, report)) = &row.phase {
            let failed = matches!(report.pause, crate::operator::Pause::StartFailed(_));
            if failed {
                env.exit = 1;
            }
            env.result_mut()["roots"].as_array_mut().unwrap().push(json!({
                "group":row.name,"operation":loc.id,
                "outcome":{"kind":if failed {"Failed"} else {"Installed"},"effect":"none"},
                "result":{"phase":"installed","activation":activation.to_string(),"assembly":hex::encode(assembly),"report":super::report_json(report)}
            }));
            continue;
        }
        loc.announce()?;
        if !row.blocked.is_empty() && row.phase.is_none() {
            env.result_mut()["roots"].as_array_mut().unwrap().push(json!({"group":row.name,"operation":loc.id,"blocked":row.blocked.iter().map(|d|&d.group).collect::<Vec<_>>()}));
            if env.exit == 0 {
                env.exit = 75;
            }
            continue;
        }
        let mut child = Envelope::read("deploy");
        locate(&mut child, target, &loc, authority, &id);
        Exchange {
            target,
            authority,
            d: &id,
            upload: upload.as_ref(),
            source: None,
            assets: assets.as_ref(),
            location: &loc,
            wait,
            plan,
        }
        .run(&ask, &mut child)
        .map_err(|e| fleet::catalog(e, child.outcome.effect))?;
        if let Some(approve) = approve.filter(|_| approved.is_none()) {
            decision::auto_approve(
                target,
                authority,
                &id,
                &loc,
                upload.as_ref(),
                None,
                assets.as_ref(),
                wait,
                approve,
                &mut child,
            )?;
        }
        env.exit = match (env.exit, child.exit) {
            (1, _) | (_, 1) => 1,
            (n, m) => n.max(m),
        };
        if child.outcome.kind == "AlreadyAt" {
            for line in &child.text {
                env.text.push(format!("{}: {line}", row.name));
            }
        }
        env.diagnostics.extend(child.inner.diagnostics);
        env.next.extend(child.inner.next);
        env.result_mut()["roots"].as_array_mut().unwrap().push(json!({"group":row.name,"operation":loc.id,"outcome":child.inner.outcome,"result":child.inner.result}));
    }
    env.set_outcome(
        "DeploymentSaved",
        if env.exit == 0 {
            super::finite::Effect::Committed
        } else {
            super::finite::Effect::Partial
        },
    );
    Ok(())
}

pub(super) enum Rollback<'a> {
    Plan,
    Submit(Option<&'a DeployApprove>),
    Decide(&'a serde_json::Value),
}

pub(super) fn rollback(
    compiler: hirsel_core_ids::CompilerIdentity,
    revision_hex: &str,
    target: &Target,
    request: &[u8],
    mode: Rollback<'_>,
    wait: Option<&Wait>,
    env: &mut Envelope,
) -> Result<(), Failure> {
    let rev_digest = hex::decode(revision_hex)
        .filter(|b| b.len() == 32)
        .ok_or_else(|| {
            Failure::input(
                "revision",
                "deployment revision must be 64 hexadecimal characters",
            )
        })?;
    let authority = target.authority()?;
    let ask = Ask::DeploymentRollback(rev_digest.clone());
    let rb_plan = match target.query(authority, &ask, wait)? {
        Answer::DeploymentRollback(plan) if plan.revision == rev_digest => plan,
        Answer::Error(c, v) => return Err(Failure::authority(c, v)),
        _ => return Err(Failure::damaged("expected deployment rollback plan")),
    };
    let distributed = rb_plan.installation.is_some();
    let plan = matches!(mode, Rollback::Plan);
    let approve = match mode {
        Rollback::Submit(_) if distributed => {
            return Err(Failure::input(
                "approve",
                "installation rollback requires --plan followed by hirsel op decide @PLAN.json",
            ));
        }
        Rollback::Decide(_) if !distributed => {
            return Err(Failure::input(
                "revision",
                "expected a reviewed installation rollback",
            ));
        }
        Rollback::Submit(approve) => approve,
        _ => None,
    };
    let rev_out = hex::encode(&rb_plan.revision);
    env.set_target(json!(target));
    env.set_operation(json!({
        "kind": "deployment_rollback",
        "request_id": hex::encode(request),
        "rolled_back_revision": rev_out,
    }));
    if distributed {
        env.operation_mut()["id"] = format!("app/{authority:032x}/{}", hex::encode(request)).into();
    } else {
        env.outcome.effect = super::finite::Effect::Possible;
    }

    let mut cached_bounds: Option<crate::operator::Bounds> = None;
    let total = rb_plan.roots.len();
    let mut results: Vec<Option<serde_json::Value>> = vec![None; total];
    let mut revision_roots = Vec::new();
    let mut release_children = Vec::new();
    let mut retire_children = Vec::new();

    for (idx, root_entry) in rb_plan.roots.into_iter().enumerate() {
        let name = root_entry.name;
        match root_entry.action {
            DeploymentRollbackAction::RollbackUnchanged(reason) => {
                env.text.push(format!("{name}: unchanged ({reason})"));
                results[idx] = Some(json!({
                    "group": name,
                    "action": "unchanged",
                    "job": root_entry.job,
                    "reason": reason,
                    "outcome": {"kind": "AlreadyAt", "effect": "none"},
                    "result": {"already_at": true},
                }));
            }
            DeploymentRollbackAction::RollbackRelease(
                subject,
                registration,
                activation,
                root_assembly,
                recipe,
            ) => {
                let mut hasher = Sha256::new();
                hasher.update(b"hirsel.deployment.rollback.v1");
                hasher.update(request);
                hasher.update(&name);
                let id = hasher.finalize()[..16].to_vec();
                let loc = Location::new(authority, &id)?;
                let (input, upload) = if recipe.len() == 32 {
                    (Input::Publication(recipe), None)
                } else {
                    if cached_bounds.is_none() {
                        cached_bounds = Some(target.bounds(authority, wait.map(Wait::observer))?);
                    }
                    let bounds = cached_bounds.as_ref().expect("bounds initialized");
                    let root_hash = hirsel_core_ids::ContentHash(
                        root_assembly
                            .try_into()
                            .map_err(|_| Failure::damaged("invalid assembly identity"))?,
                    );
                    let state = target.state()?;
                    let records =
                        crate::launcher::objects::Records::read_only(&state.join("objects"))
                            .map_err(Failure::io)?;
                    let record = records.assembly(root_hash).map_err(|e| match e.kind() {
                        std::io::ErrorKind::NotFound => Failure::negative(
                            super::finite::RefusalCode::ImageGone,
                            "historical assembly is unavailable",
                        ),
                        _ => Failure::io(e),
                    })?;
                    let upload = Upload::open(
                        Some(&record.recipe.to_string()),
                        Some(state.join("code")),
                        bounds,
                    )
                    .map_err(|e| Failure::input("input", e))?;
                    let input = Input::Attested(upload.root.0.to_vec());
                    (input, Some(upload))
                };
                if registration.name != name || subject.name != name {
                    return Err(Failure::damaged("historical release names another group"));
                }
                if let Some(manifest) = &registration.assets {
                    super::assets::validate_saved(manifest, upload.as_ref().map(|u| &u.recipe))?;
                }
                let inputs = Inputs {
                    rollback: Some(activation),
                    member: Some(name.clone()),
                    ..Inputs::default()
                };
                let ask = save_intent(
                    &loc,
                    &id,
                    subject,
                    inputs,
                    *registration,
                    input,
                    Approvals {
                        foreign: Vec::new(),
                        exec: Vec::new(),
                    },
                    plan && !distributed,
                )?;
                revision_roots.push(member(&ask, Vec::new(), false));
                release_children.push((idx, name, activation, id, loc, ask, upload));
            }
            DeploymentRollbackAction::RollbackRetire(subject) => {
                if distributed {
                    return Err(Failure::input(
                        "revision",
                        "installation retirement requires a separate review",
                    ));
                }
                let mut hasher = Sha256::new();
                hasher.update(b"hirsel.deployment.rollback.v1");
                hasher.update(request);
                hasher.update(&name);
                let id = hasher.finalize()[..16].to_vec();
                let loc = Location::new(authority, &id)?;
                let input_digest = digest(&Input::Publication(subject.assembly.clone()));
                let precondition = hex::encode(&subject.encode());
                let ask = Ask::Retire(id.clone(), subject, Disposal::Keep);
                loc.save(&Receipt {
                    id: loc.id.clone(),
                    intent_digest: digest(&ask),
                    input_digest,
                    subject: precondition,
                    inputs: Inputs {
                        member: Some(name.clone()),
                        ..Inputs::default()
                    },
                })?;
                retire_children.push((idx, name, id, loc, ask));
            }
        }
    }

    if release_children.is_empty() && retire_children.is_empty() {
        env.exit = 0;
        env.exit_class = super::finite::ExitClass::Ok;
        env.error = None;
        env.set_outcome("AlreadyAt", super::finite::Effect::None);
        env.set_result(json!({
            "already_at": true,
            "app_key": rb_plan.app_key,
            "rolled_back_revision": rev_out,
            "is_current": rb_plan.is_current,
            "roots": results.into_iter().flatten().collect::<Vec<_>>(),
        }));
        return Ok(());
    }

    eprintln!("deployment rollback request {}", hex::encode(request));
    let mut new_revision_hex: Option<String> = None;

    if !revision_roots.is_empty() {
        let mut installation = rb_plan.installation;
        if let Some(install) = &mut installation {
            install.operation = request.to_vec();
        }
        let mut revision = DeploymentPlan {
            installation,
            name: rb_plan.app_key.clone(),
            previous: Some(rb_plan.current_head),
            parallel: revision_roots.len() as u64,
            roots: revision_roots,
        };
        if let Some(decision) =
            revision.installation_decision((authority >> 64) as u64, authority as u64)
        {
            let install = revision.installation.as_mut().unwrap();
            let bounds = target.bounds(authority, wait.map(Wait::observer))?;
            let stage = hirsel_code_admission::app::distribution::review_digest(
                decision
                    .as_slice()
                    .try_into()
                    .map_err(|_| Failure::damaged("invalid installation digest"))?,
                compiler,
                &bounds.target,
            );
            let review = json!({
                "installation_decision": hex::encode(&decision),
                "stage_digest": hex::encode(&stage),
                "target": bounds.target,
                "host_bounds": super::app_deploy::distribution::approval::limits(&bounds),
                "install_id": hex::encode(&install.install_id),
                "revision": rev_out,
                "previous": revision.previous.as_deref().map(hex::encode),
                "members": install.members,
                "root": hex::encode(&install.root),
                "declarations": hex::encode(&install.declarations),
                "bindings": hex::encode(&install.bindings),
                "site_reviews": super::app_deploy::distribution::site::report(&install.sites),
            });
            if plan {
                env.set_outcome("Planned", super::finite::Effect::None);
                env.set_result(review);
                return Ok(());
            }
            if !matches!(mode, Rollback::Decide(saved) if saved["result"] == review && env.operation.as_ref() == Some(&saved["operation"]))
            {
                return Err(Failure::input(
                    "approve",
                    "installation rollback plan changed",
                ));
            }
            install.decision = stage.to_vec();
        }
        fits_frame(&revision)?;
        env.outcome.effect = super::finite::Effect::Possible;
        let saved = match target.query(authority, &Ask::DeploymentSave(revision), wait)? {
            Answer::AlreadyAt {
                recipe,
                desired_digest,
            } => {
                let desired_hex = hex::encode(&desired_digest);
                let recipe_hex = hex::encode(&recipe);
                for (idx, name, activation, _, loc, _, _) in &release_children {
                    env.text.push(format!(
                        "{name}: already at activation {activation} (desired_digest {desired_hex})"
                    ));
                    results[*idx] = Some(json!({
                        "group": name,
                        "action": "rollback",
                        "target_activation": activation,
                        "operation": loc.id,
                        "outcome": {"kind": "AlreadyAt", "effect": "none"},
                        "result": {
                            "already_at": true,
                            "recipe": recipe_hex,
                            "desired_digest": desired_hex,
                        },
                    }));
                }
                None
            }
            Answer::DeploymentSaved(hash) if hash.len() == 32 => Some(hash),
            Answer::Error(c, v) => {
                env.outcome.effect = super::finite::Effect::None;
                return Err(Failure::authority(c, v));
            }
            _ => return Err(Failure::damaged("expected deployment revision digest")),
        };
        if let Some(new_digest) = saved {
            let new_hex = hex::encode(&new_digest);
            env.operation_mut()["revision"] = json!(&new_hex);
            new_revision_hex = Some(new_hex);
            let status =
                match target.query(authority, &Ask::DeploymentStatus(new_digest.clone()), wait)? {
                    Answer::DeploymentStatus(hash, true, rows)
                        if hash == new_digest && rows.len() == release_children.len() =>
                    {
                        rows
                    }
                    Answer::Error(c, v) => return Err(Failure::authority(c, v)),
                    _ => return Err(Failure::damaged("expected the current deployment revision")),
                };
            for ((idx, name, activation, id, loc, ask, upload), row) in
                release_children.into_iter().zip(status)
            {
                if row.request != id || row.intent_digest != Sha256::digest(ask.encode()).as_slice()
                {
                    return Err(Failure::damaged(
                        "deployment revision receipt differs from the saved intent",
                    ));
                }
                loc.announce()?;
                if !row.blocked.is_empty() && row.phase.is_none() {
                    results[idx] = Some(json!({
                        "group": name,
                        "action": "rollback",
                        "target_activation": activation,
                        "operation": loc.id,
                        "blocked": row.blocked.iter().map(|d| &d.group).collect::<Vec<_>>(),
                    }));
                    if !plan {
                        env.exit = 75;
                    }
                    continue;
                }
                let mut child = Envelope::read("rollback");
                locate(&mut child, target, &loc, authority, &id);
                Exchange {
                    target,
                    authority,
                    d: &id,
                    upload: upload.as_ref(),
                    source: None,
                    assets: None,
                    location: &loc,
                    wait,
                    plan,
                }
                .run(&ask, &mut child)?;
                if let Some(approve) = approve.filter(|_| !distributed) {
                    decision::auto_approve(
                        target,
                        authority,
                        &id,
                        &loc,
                        upload.as_ref(),
                        None,
                        None,
                        wait,
                        approve,
                        &mut child,
                    )?;
                }
                env.exit = match (env.exit, child.exit) {
                    (1, _) | (_, 1) => 1,
                    (n, m) => n.max(m),
                };
                if child.outcome.kind == "AlreadyAt" {
                    for line in &child.text {
                        env.text.push(format!("{name}: {line}"));
                    }
                }
                env.diagnostics.extend(child.inner.diagnostics);
                env.next.extend(child.inner.next);
                results[idx] = Some(json!({
                    "group": name,
                    "action": "rollback",
                    "target_activation": activation,
                    "operation": loc.id,
                    "outcome": child.inner.outcome,
                    "result": child.inner.result,
                }));
            }
        }
    }

    for (idx, name, id, loc, ask) in retire_children {
        loc.announce()?;
        let mut child = Envelope::read("host retire");
        locate(&mut child, target, &loc, authority, &id);
        Exchange {
            target,
            authority,
            d: &id,
            upload: None,
            source: None,
            assets: None,
            location: &loc,
            wait,
            plan,
        }
        .run(&ask, &mut child)?;
        if let Some(approve) = approve.filter(|_| !distributed) {
            decision::auto_approve(
                target, authority, &id, &loc, None, None, None, wait, approve, &mut child,
            )?;
        }
        env.exit = match (env.exit, child.exit) {
            (1, _) | (_, 1) => 1,
            (n, m) => n.max(m),
        };
        env.diagnostics.extend(child.inner.diagnostics);
        env.next.extend(child.inner.next);
        results[idx] = Some(json!({
            "group": name,
            "action": "retire",
            "operation": loc.id,
            "outcome": child.inner.outcome,
            "result": child.inner.result,
        }));
    }

    let flat_results: Vec<serde_json::Value> = results.into_iter().flatten().collect();
    let all_already_at = !flat_results.is_empty()
        && flat_results
            .iter()
            .all(|row| row["outcome"]["kind"] == "AlreadyAt");
    env.set_result(json!({
        "app_key": rb_plan.app_key,
        "rolled_back_revision": rev_out,
        "is_current": rb_plan.is_current,
        "revision": new_revision_hex,
        "roots": flat_results,
    }));
    if all_already_at {
        env.result_mut()["already_at"] = json!(true);
        env.set_outcome("AlreadyAt", super::finite::Effect::None);
    } else {
        env.set_outcome("DeploymentSaved", super::finite::Effect::Committed);
    }
    Ok(())
}

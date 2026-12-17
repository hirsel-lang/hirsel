use super::super::context::Target;
use super::{Bindings, Envelope, Failure, Inputs, bind, config, refusal};
use crate::operator::{Answer, Ask, InstallPlan, InstallRelease, InstallationReceipt};
use hirsel_cli_package::apps;
use hirsel_cli_package::apps::{Floor, Previous};
use hirsel_core_driver::app::distribution::ReleaseStatement;
use hirsel_core_driver::app::{Command, Evaluator, Selection};
use hirsel_core_ids::{CompilerIdentity, hex};
use serde_json::json;
use std::path::Path;

fn install_publications(
    rows: &[hirsel_core_driver::app::distribution::Publication],
) -> Vec<crate::operator::InstallPublication> {
    rows.iter()
        .map(|row| crate::operator::InstallPublication {
            hub: row.hub.clone(),
            param: row.param.clone(),
            tree: row.tree.to_vec(),
            assets: row.assets.map(|id| id.to_vec()),
            member_key: row.member_key.clone(),
            permissions: row.permissions.clone(),
        })
        .collect()
}

pub(in crate::operator_cli) mod approval;
mod attachment;
pub(in crate::operator_cli) mod site;

pub(in crate::operator_cli) struct Install<'a> {
    pub approval: Option<&'a serde_json::Value>,
    pub wait: Option<&'a super::Wait>,
    pub static_only: bool,
    pub alias: &'a str,
    pub update: bool,
    pub reference: &'a str,
    pub pin: Option<&'a str>,
    pub cache: Option<&'a Path>,
    pub offline: bool,
    pub context: Option<&'a str>,
    pub request: Option<String>,
    pub recipes: &'a Bindings,
}

impl Install<'_> {
    pub(in crate::operator_cli) fn review(
        self,
        compiler: CompilerIdentity,
        mut inputs: Inputs,
        env: &mut Envelope,
    ) -> Result<(), Failure> {
        let bad = |why: String| Failure::input("app", why);
        let store = hirsel_config_schema::user_config::compiler_store().map_err(Failure::io)?;
        let mut evaluator = Evaluator::new(compiler, &store).map_err(Failure::io)?;
        let selection = Selection {
            command: Command::Deploy,
            offline: self.offline,
            ..Default::default()
        };
        let resolved = apps::resolve(
            &mut evaluator,
            self.reference,
            self.pin,
            &selection,
            self.cache,
            self.offline,
        )
        .map_err(|e| bad(e.to_string()))?;
        let original = inputs.clone();
        let (sites, settings): (Vec<_>, Vec<_>) = inputs.settings.into_iter().partition(|s| {
            ["deploy.origin.", "deploy.suffix.", "deploy.region."]
                .iter()
                .any(|prefix| s.starts_with(prefix))
        });
        inputs.settings = settings;
        let attachment = attachment::Request::parse(&mut inputs.settings, self.update)?;
        if attachment.is_some() && (self.static_only || resolved.app.release.is_none()) {
            return Err(bad(
                "Hub attachment requires an authenticated release and a live owner context".into(),
            ));
        }
        let guard = inputs
            .settings
            .iter()
            .find_map(|s| s.strip_prefix("deploy.stack.previous="))
            .map(|s| hex::decode_lower_32(s).ok_or_else(|| bad("invalid previous revision".into())))
            .transpose()?;
        let tenant = installation_tenant(&inputs.settings)?;
        let mut reviewed_previous = None;
        let target = if self.static_only {
            None
        } else {
            let target = Target::resolve(self.context)?;
            if self.offline && !target.is_local() {
                return Err(bad("offline installation requires a local host".into()));
            }
            if let Some(saved) = self.approval {
                reviewed_previous = approval::check(
                    saved,
                    &target,
                    self.update,
                    self.alias,
                    self.offline,
                    &original,
                )?;
                if saved["result"]["distribution"]["evidence"] != hex::encode(&resolved.evidence) {
                    return Err(approval::stale());
                }
            }
            Some(target)
        };
        // Do not look up a new head on replay. StackSave checks the recorded
        // operation before enforcing this exact predecessor atomically.
        let previous = if self.approval.is_some() {
            reviewed_previous
        } else if let Some(host) = &target {
            let authority = host.authority()?;
            let receipt = match host.exchange(
                authority,
                &Ask::Installation(tenant.clone(), self.alias.to_owned()),
            )? {
                Answer::Installation(r) => r,
                Answer::Error(c, v) => return Err(Failure::authority(c, v)),
                _ => return Err(Failure::damaged("expected an installation receipt")),
            };
            match (self.update, receipt) {
                (true, None) => {
                    return Err(bad("no installation under this tenant and alias".into()));
                }
                (false, Some(_)) => return Err(bad("installation alias already occupied".into())),
                (false, None) => None,
                (true, Some(receipt)) => {
                    if receipt.plan.tenant != tenant || receipt.plan.alias != self.alias {
                        return Err(Failure::damaged(
                            "installation receipt does not match lookup",
                        ));
                    }
                    if receipt.plan.attachment.is_some() != attachment.is_some() {
                        return Err(bad("installation kind cannot change".into()));
                    }
                    if attachment.is_some() && !receipt.settled {
                        return Err(bad("resume the unresolved Hub operation first".into()));
                    }
                    let prior = previous(receipt)?;
                    let saved = match host
                        .exchange(authority, &Ask::InstallationIntent(prior.revision.to_vec()))?
                    {
                        Answer::InstallationIntent(plan) => plan,
                        Answer::Error(c, v) => return Err(Failure::authority(c, v)),
                        _ => return Err(Failure::damaged("expected prior installation intents")),
                    };
                    let prior_install = saved
                        .installation
                        .ok_or_else(|| Failure::damaged("missing prior installation"))?;
                    if prior_install.install_id != prior.id
                        || prior_install.members != prior.members
                        || saved.roots.len() != prior.members.len()
                    {
                        return Err(Failure::damaged("prior installation intent mismatch"));
                    }
                    for (member, root) in prior.members.iter().zip(saved.roots) {
                        if root.job != resolved.app.plan.release.jobs.contains(member) {
                            return Err(bad(
                                "member role change requires reviewed retirement".into()
                            ));
                        }
                    }
                    Some(prior)
                }
            }
        } else {
            None
        };
        let (bindings, mut report) = if attachment.as_ref().is_some_and(|a| a.retire) {
            resolved.review_retirement(
                self.alias,
                previous.as_ref().ok_or_else(approval::stale)?,
                guard,
                &sites,
            )
        } else {
            resolved.review(self.alias, self.update, previous.as_ref(), guard, &sites)
        }
        .map_err(bad)?;
        let capture = evaluator.revalidate(&resolved.app.plan).map_err(refusal)?;
        let mut plan = evaluator
            .check_at(&capture, &selection, &bindings)
            .map_err(refusal)?;
        super::bind_fronts(&mut plan, &mut inputs.settings)?;
        let reviews = site::reviews(&plan, &mut inputs.settings)?;
        report["site_reviews"] = site::report(&reviews);
        bind(&mut plan, self.recipes)?;
        config::settle(&mut plan).map_err(bad)?;
        inputs.manifest = plan.workspace.clone();
        inputs.recipes = plan
            .release
            .recipes
            .iter()
            .filter_map(|(key, value)| Some((key.clone(), value.clone()?)))
            .collect();
        report["unresolved"] = json!(plan.unresolved);
        report["requested_grants"] = json!(plan.requested_grants);
        report["effective_grants"] = json!(plan.effective_grants);
        report["configuration"] = json!(plan.release.configuration);
        report["class_fronts"] = json!(&plan.release)["class_fronts"].clone();
        report["classes"] = json!(plan.class_ceilings);
        report["limits"] = json!(plan.root_limits);
        report["recipes"] = json!(inputs.recipes);
        report["reviewable"] = false.into();
        let approved = self.approval.map(|s| &s["result"]["distribution"]);
        let request = approved
            .and_then(|s| s["operation"].as_str())
            .map(str::to_owned);
        if self.request.is_some() && approved.is_some() && self.request != request {
            return Err(approval::stale());
        }
        let operation = super::super::request_id(self.request.clone().or(request))
            .map_err(|e| Failure::input("request-id", e))?;
        report["operation"] = hex::encode(&operation).into();
        env.text.push(format!(
            "{} {} {} ({})",
            if self.update { "Update" } else { "Deploy" },
            self.alias,
            report["root"],
            resolved.provenance
        ));
        if plan
            .unresolved
            .iter()
            .any(|s| s.starts_with("deploy.") || s.starts_with("class Front "))
        {
            if self.approval.is_some() {
                return Err(approval::stale());
            }
            env.text
                .push(format!("Unresolved site bindings {}", report["unresolved"]));
            env.set_result(json!({"distribution":report}));
            return Ok(());
        }
        let mut declaration = config::Declaration::from_plan(&plan, &capture, &inputs.settings)
            .map_err(|why| Failure::input("manifest", why))?;
        if let Some(prior) = &previous {
            declaration.previous = Some(prior.revision.to_vec());
        }
        if !self.update || previous.is_some() {
            let id = match &previous {
                Some(p) => p.id.to_vec(),
                None => super::super::request_id(
                    approved
                        .and_then(|s| s["installation"].as_str())
                        .map(str::to_owned),
                )
                .map_err(|why| Failure::input("install-id", why))?,
            };
            let install = InstallPlan {
                tenant,
                alias: self.alias.to_owned(),
                install_id: id,
                operation: operation.clone(),
                root: resolved.app.content.root().0.to_vec(),
                declarations: resolved.app.content.declarations().0.to_vec(),
                release: resolved
                    .app
                    .release
                    .as_ref()
                    .map(install_release)
                    .transpose()
                    .map_err(bad)?,
                evidence: resolved.evidence.to_vec(),
                bindings: bindings.encode(),
                members: declaration
                    .members()
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                permissions: declaration
                    .members()
                    .into_iter()
                    .filter_map(|member| resolved.app.content.permissions().get(member))
                    .flatten()
                    .cloned()
                    .collect(),
                transfer: None,
                rollback: None,
                publications: install_publications(resolved.app.content.publications()),
                sites: reviews,
                attachment: None,
                decision: Vec::new(),
            };
            report["tenant"] = json!(install.tenant);
            report["installation"] = hex::encode(&install.install_id).into();
            report["physical_groups"] = json!(
                install
                    .members
                    .iter()
                    .map(|m| install.group_name(m))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| bad(e.into()))?
            );
            declaration.installation = Some(install);
        }
        if let Some(host) = &target {
            env.set_target(json!(host));
            if let Some(attachment) = attachment {
                let mut install = declaration
                    .installation
                    .clone()
                    .ok_or_else(approval::stale)?;
                let [row] = install.publications.as_slice() else {
                    return Err(bad("expected one checked publication".into()));
                };
                if !inputs.recipes.is_empty()
                    || !install.sites.is_empty()
                    || install.members != [row.hub.clone()]
                    || !plan.release.jobs.is_empty()
                    || plan
                        .unresolved
                        .iter()
                        .any(|u| u != &format!("missing required recipe {}", row.hub))
                {
                    return Err(bad(
                        "an attachment uses one existing manager, no new roots, recipes or sites"
                            .into(),
                    ));
                }
                resolved
                    .app
                    .content
                    .publication_input(&capture, &plan, &row.hub, &row.param)
                    .map_err(|why| bad(why.to_string()))?;
                let group = declaration
                    .plan_group(&row.hub)
                    .map_err(|why| bad(why.to_string()))?;
                if group.registration.tenant != install.tenant {
                    return Err(bad(
                        "attachment tenant differs from the checked class".into()
                    ));
                }
                install.members.clear();
                for field in ["added", "physical_groups", "unresolved"] {
                    report[field] = json!([]);
                }
                report["effective_grants"] = json!({});
                let decision = attachment.review(
                    host,
                    &group.registration.classes,
                    install,
                    previous.as_ref(),
                    approved,
                    &mut report,
                )?;
                evaluator.revalidate(&plan).map_err(refusal)?;
                decision.apply(host, compiler, report, self.approval, env)?;
                if self.approval.is_none() {
                    approval::save(&self, &original, &resolved, previous, host, &operation, env)?;
                }
                return Ok(());
            }
            let bounds = host.bounds(host.authority()?, None)?;
            report["target"] = json!(bounds.target);
            report["host_bounds"] = json!({
                "recipe_bytes":bounds.recipe_bytes, "closure_objects":bounds.closure_objects,
                "object_bytes":bounds.object_bytes, "decoded_bytes":bounds.decoded_bytes,
                "members":bounds.members, "edges":bounds.edges, "source_bytes":bounds.source_bytes,
                "manifest_bytes":bounds.manifest_bytes, "reply_bytes":bounds.reply_bytes,
            });
            let mut verified = Vec::new();
            for (key, recipe) in &inputs.recipes {
                let (_, upload, _, _) = inputs.attested_submission(recipe, &[], &bounds)?;
                let upload = upload.ok_or_else(|| bad(format!("missing recipe for {key}")))?;
                capture
                    .check_app_recipe(&mut evaluator, &plan, key, &upload.recipe)
                    .map_err(bad)?;
                if upload.recipe.launch.target != bounds.target {
                    return Err(bad(format!("wrong recipe target for {key}")));
                }
                verified.push(key.clone());
            }
            plan.verify_recipes(&verified).map_err(bad)?;
            report["unresolved"] = json!(plan.unresolved);
            if plan.unresolved.is_empty() {
                inputs.manifest = approval::archive(host, &operation)?;
                let planning = self.approval.is_none();
                if let Some(saved) = self.approval {
                    let digest = saved["result"]["installation_decision"]
                        .as_str()
                        .and_then(hex::decode_lower_32)
                        .ok_or_else(approval::stale)?;
                    report["stage_digest"] =
                        hex::encode(&hirsel_core_driver::app::distribution::review_digest(
                            digest,
                            compiler,
                            &bounds.target,
                        ))
                        .into();
                    report["reviewable"] = true.into();
                    if saved["result"]["distribution"] != report {
                        return Err(approval::stale());
                    }
                    declaration
                        .installation
                        .as_mut()
                        .ok_or_else(approval::stale)?
                        .decision = digest.to_vec();
                    self.wait.map(super::Wait::restart).transpose()?;
                }
                super::super::stack::submit(
                    compiler,
                    inputs,
                    declaration,
                    plan.key.clone(),
                    host,
                    &operation,
                    planning,
                    None,
                    self.wait,
                    env,
                    &|| evaluator.revalidate(&plan).map(drop).map_err(refusal),
                )?;
                if !planning {
                    report["reviewable"] = false.into();
                    report["effects"] = env.outcome.effect.as_str().into();
                    env.result_mut()["distribution"] = report;
                    return Ok(());
                }
                let digest = env.result_mut()["installation_decision"]
                    .as_str()
                    .and_then(hex::decode_lower_32)
                    .ok_or_else(|| Failure::damaged("missing host installation review"))?;
                report["stage_digest"] =
                    hex::encode(&hirsel_core_driver::app::distribution::review_digest(
                        digest,
                        compiler,
                        &bounds.target,
                    ))
                    .into();
                report["reviewable"] = true.into();
                env.result_mut()["distribution"] = report;
                approval::save(&self, &original, &resolved, previous, host, &operation, env)?;
                return Ok(());
            } else {
                if self.approval.is_some() {
                    return Err(approval::stale());
                }
                env.set_outcome("Planned", super::super::finite::Effect::None);
                env.set_result(json!({"mode":"static"}));
            }
        } else {
            super::super::offline::offline_plan(compiler, inputs, declaration, None, env)?;
        }
        env.result_mut()["distribution"] = report;
        Ok(())
    }
}

fn installation_tenant(settings: &[String]) -> Result<String, Failure> {
    let mut tenants = settings.iter().filter_map(|s| {
        s.strip_prefix("deploy.tenant.")
            .and_then(|v| v.split_once('='))
            .map(|(_, value)| value)
    });
    let tenant = tenants.next().unwrap_or("default");
    if tenant.is_empty() || tenants.any(|other| other != tenant) {
        return Err(Failure::input(
            "tenant",
            "an installation requires a single tenant",
        ));
    }
    Ok(tenant.to_owned())
}

fn install_release(s: &ReleaseStatement) -> Result<InstallRelease, String> {
    Ok(InstallRelease {
        lineage: s.lineage.digest().to_vec(),
        scoped_name: s.scoped_name.clone(),
        version: s.version.clone(),
        mapping: s.mapping()?.to_vec(),
    })
}
fn previous(receipt: InstallationReceipt) -> Result<Previous, Failure> {
    let fixed = |b: Vec<u8>| {
        <[u8; 32]>::try_from(b).map_err(|_| Failure::damaged("invalid installation digest"))
    };
    let floor = receipt
        .floor
        .map(|r| {
            Ok::<_, Failure>(Floor {
                lineage: fixed(r.lineage)?,
                mapping: fixed(r.mapping)?,
                name: r.scoped_name,
                version: r.version,
            })
        })
        .transpose()?;
    Ok(Previous {
        repair: !receipt.settled || receipt.plan.rollback.is_some(),
        revision: fixed(receipt.revision)?,
        id: receipt
            .plan
            .install_id
            .try_into()
            .map_err(|_| Failure::damaged("invalid installation ID"))?,
        floor,
        bindings: receipt.plan.bindings,
        members: receipt.plan.members,
    })
}

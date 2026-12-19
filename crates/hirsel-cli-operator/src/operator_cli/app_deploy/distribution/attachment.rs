//! Review one signed published member against a running manager. Only the
//! manager can stage the payload, publish a template and operate its children.
use super::{
    Answer, Ask, CompilerIdentity, Envelope, Failure, InstallPlan, Previous, Target, approval, hex,
    json,
};
use crate::launcher::session::Wire;
use crate::operator::{
    AppPermissions, AppSelection, ClassLine, ClassRoom, Code, DeploymentPlan, Fates, HeldFate,
    HubAttachment, HubTarget, Phase, Precondition,
};
use crate::operator_cli::{finite::Effect, plan_render, revision};
use hirsel_code_admission::app::distribution::{
    PermissionKind, PermissionOffer, PermissionRecovery, review_digest,
};
use serde_json::Value;

fn bad(why: &str) -> Failure {
    Failure::input("attach", why.to_owned())
}

pub(super) struct Request {
    hub: String,
    param: String,
    manager: String,
    key: Vec<u8>,
    interface: String,
    fates: Option<Fates>,
    pub(super) retire: bool,
}

impl Request {
    pub(super) fn parse(settings: &mut Vec<String>, update: bool) -> Result<Option<Self>, Failure> {
        let mut rows = settings
            .iter()
            .filter_map(|s| s.strip_prefix("deploy.attach."));
        let mut managers = settings
            .iter()
            .filter_map(|s| s.strip_prefix("deploy.manager="));
        let (row, interface) = match (rows.next(), managers.next()) {
            (None, None) => return Ok(None),
            (Some(row), Some(interface))
                if rows.next().is_none() && managers.next().is_none() && !interface.is_empty() =>
            {
                (row, interface)
            }
            _ => {
                return Err(bad(
                    "supply one attachment and its exact recovered deploy.manager selection",
                ));
            }
        };
        let ((hub, param), value) = row
            .split_once('=')
            .and_then(|(name, rest)| Some((name.rsplit_once('.')?, rest)))
            .ok_or_else(|| bad("expected deploy.attach.HUB.PARAM=MANAGER,KEY_HEX,ACTION"))?;
        let parts = value.split(',').collect::<Vec<_>>();
        let [manager, key, action, rest @ ..] = parts.as_slice() else {
            return Err(bad("expected manager alias, child key and action"));
        };
        let key = hex::decode(key)
            .filter(|k| !k.is_empty() && hex::encode(k) == *key)
            .ok_or_else(|| bad("expected a nonempty lowercase hex child key"))?;
        if hub.is_empty() || param.is_empty() || manager.is_empty() {
            return Err(bad("missing Hub, parameter or manager alias"));
        }
        let fates = match (update, *action, rest) {
            (false, "create", []) | (true, "retire", []) => None,
            (true, "upgrade", [fate]) => Some(Fates {
                all: match *fate {
                    "empty" => None,
                    "cancel" => Some(HeldFate::Cancel),
                    "release" => Some(HeldFate::Release),
                    _ => return Err(bad("expected empty, cancel or release for held entries")),
                },
                entries: Vec::new(),
            }),
            _ => {
                return Err(bad(
                    "use deploy for create or update for retire or upgrade with explicit fates",
                ));
            }
        };
        let request = Self {
            hub: hub.into(),
            param: param.into(),
            manager: (*manager).into(),
            key,
            interface: interface.into(),
            fates,
            retire: *action == "retire",
        };
        settings.retain(|s| !s.starts_with("deploy.attach.") && !s.starts_with("deploy.manager="));
        Ok(Some(request))
    }

    // The operator identifies an application-specific inbox. Its full checked
    // declaration must agree with the live manager. Listing is read-only and
    // never grants consent or invokes the selected operation.
    fn offer<'a>(
        &self,
        authority: u128,
        tenant: &str,
        target: &HubTarget,
        page: &'a AppPermissions,
        declared: &[PermissionOffer],
    ) -> Result<&'a PermissionOffer, Failure> {
        let scope = &page.scope;
        let projection = &page.projection;
        let refuse = || bad("expected the current reviewed recovered manager interface");
        if page.version != 1
            || projection.version != 1
            || scope.tenant != tenant
            || scope.alias != self.manager
            || scope.member != self.hub
            || scope.revision != target.revision
            || scope.birth != target.birth
            || scope.activation != target.activation
            || scope.install_id.len() != 16
            || target.group != format!("app-{}-{}", hex::encode(&scope.install_id), self.hub)
            || scope.digest.len() != 32
            || scope.digest != projection.digest
            || projection.member.member != self.hub
        {
            return Err(refuse());
        }
        let mut matching = projection.offers.iter().filter(|o| {
            let selection = AppSelection {
                scope: scope.clone(),
                key: o.key.clone(),
                interface: o.interface.clone(),
                identity: o.identity.clone(),
            };
            self.interface == format!("{authority:032x}/{}", hex::encode(&selection.encode()))
        });
        let offer = matching.next().ok_or_else(refuse)?;
        if matching.next().is_some()
            || offer.member != self.hub
            || offer.kind != PermissionKind::Transact
            || offer.recovery != Some(PermissionRecovery::Recovered)
            || !declared.contains(offer)
        {
            return Err(refuse());
        }
        Ok(offer)
    }

    pub(super) fn review(
        self,
        host: &Target,
        classes: &[ClassLine],
        install: InstallPlan,
        previous: Option<&Previous>,
        approved: Option<&Value>,
        report: &mut Value,
    ) -> Result<Decision, Failure> {
        let authority = host.authority()?;
        self.prepare(
            authority,
            |request| exchange(host, authority, request),
            classes,
            install,
            previous,
            approved,
            report,
        )
    }

    fn prepare(
        self,
        authority: u128,
        ask: impl Fn(Ask) -> Result<Answer, Failure>,
        classes: &[ClassLine],
        mut install: InstallPlan,
        previous: Option<&Previous>,
        approved: Option<&Value>,
        report: &mut Value,
    ) -> Result<Decision, Failure> {
        let [publication] = install.publications.as_slice() else {
            return Err(bad("expected one publication"));
        };
        if publication.hub != self.hub
            || publication.param != self.param
            || install.alias == self.manager
            || install.release.is_none()
        {
            return Err(bad(
                "attachment differs from the signed publication or would replace its manager",
            ));
        }
        let Answer::HubTarget(target) = ask(Ask::HubTarget(
            install.tenant.clone(),
            self.manager.clone(),
            self.hub.clone(),
            self.param.clone(),
        ))?
        else {
            return Err(Failure::damaged("expected a current Hub target"));
        };
        if target.manager_alias != self.manager
            || target.revision.len() != 32
            || target.ceiling.len() != 32
            || target.line.param != self.param
            || classes != std::slice::from_ref(&target.line)
            || !matches!(target.line.code, Code::Published(..))
            || matches!(target.line.room, Some(ClassRoom::ScopedPool(_)))
        {
            return Err(bad(
                "the live Hub class differs from the checked Published class or requires a partition",
            ));
        }
        let Answer::AppPermissions(Some(page)) = ask(Ask::AppPermissions(
            install.tenant.clone(),
            self.manager.clone(),
            self.hub.clone(),
        ))?
        else {
            return Err(bad("no available manager interface"));
        };
        let offer = self.offer(
            authority,
            &install.tenant,
            &target,
            &page,
            &install.permissions,
        )?;
        report["manager_interface"] = json!({"selection":self.interface,"offer":offer});
        install.permissions.clear();
        let expected = if let Some(prior) = previous {
            let Answer::InstallationIntent(saved) =
                ask(Ask::InstallationIntent(prior.revision.to_vec()))?
            else {
                return Err(approval::stale());
            };
            let old = saved.installation.ok_or_else(approval::stale)?;
            let binding = old.attachment.as_ref().ok_or_else(approval::stale)?;
            if old.install_id != install.install_id
                || old.tenant != install.tenant
                || old.alias != install.alias
                || binding.target != target
                || binding.retire
                || binding.key != self.key
                || !matches!(old.publications.as_slice(), [p] if p.member_key==publication.member_key && p.hub==publication.hub && p.param==publication.param)
            {
                return Err(bad("the reviewed child or manager changed"));
            }
            if self.retire
                && (old.release != install.release
                    || old.root != install.root
                    || old.declarations != install.declarations
                    || old.evidence != install.evidence
                    || old.bindings != install.bindings
                    || old.publications != install.publications)
            {
                return Err(bad("retirement changed the accepted release"));
            }
            Some(match approved {
                None => child(&ask, &old, &prior.revision)?,
                Some(frozen) => {
                    // A successor may already have activated or retired. Use the
                    // immutable predecessor approved before that transition.
                    let bytes = frozen["attachment"]["guard"]
                        .as_str()
                        .and_then(hex::decode)
                        .ok_or_else(approval::stale)?;
                    Precondition::decode(&bytes).map_err(|_| approval::stale())?
                }
            })
        } else {
            None
        };
        let binding = HubAttachment {
            target,
            key: self.key,
            expected,
            fates: self.fates,
            retire: self.retire,
        };
        report["attachment"] = describe(&install.tenant, &binding);
        install.attachment = Some(binding);
        let name = install.revision_name();
        let plan = DeploymentPlan {
            name,
            previous: previous.map(|p| p.revision.to_vec()),
            parallel: 0,
            roots: Vec::new(),
            installation: Some(install),
        };
        Ok(Decision { authority, plan })
    }
}

fn describe(tenant: &str, b: &HubAttachment) -> Value {
    let t = &b.target;
    json!({
        "manager":t.manager_alias,"revision":hex::encode(&t.revision),"group":t.group,"birth":t.birth,"activation":t.activation,
        "store":format!("{:016x}{:016x}",t.store_id.hi,t.store_id.lo),"class_birth":t.class_birth,"retirement_revision":t.retirement_revision,
        "ceiling":hex::encode(&t.ceiling),"class":plan_render::classes_json(std::slice::from_ref(&t.line),tenant,&t.group,true),
        "key":hex::encode(&b.key),"retire":b.retire,"fates":b.fates.as_ref().map(|f| f.all.map_or("empty",HeldFate::name)),
        "expected":b.expected.as_ref().map(subject),"guard":b.expected.as_ref().map(|p|hex::encode(&p.encode())),
    })
}

fn subject(p: &Precondition) -> Value {
    json!({"name":p.name,"birth":p.generation,"activation":p.predecessor,"assembly":hex::encode(&p.assembly),
        "store":p.store_id.as_ref().map(|s|format!("{:016x}{:016x}",s.hi,s.lo)),"policy":hex::encode(&p.policy_digest)})
}

fn exchange(host: &Target, authority: u128, request: Ask) -> Result<Answer, Failure> {
    match host.exchange(authority, &request)? {
        Answer::Error(c, v) => Err(Failure::authority(c, v)),
        other => Ok(other),
    }
}

fn child(
    ask: &impl Fn(Ask) -> Result<Answer, Failure>,
    install: &InstallPlan,
    revision: &[u8],
) -> Result<Precondition, Failure> {
    let binding = install.attachment.as_ref().ok_or_else(approval::stale)?;
    let target = &binding.target;
    let [publication] = install.publications.as_slice() else {
        return Err(approval::stale());
    };
    let Answer::DeploymentChild(Some(receipt), phase, Some(actual)) =
        ask(Ask::DeploymentChild(revision.to_vec(), None))?
    else {
        return Err(bad("missing the attached child or its live selection"));
    };
    // At birth the first handoff fills in the receipt. An upgrade records
    // its predecessor there and its committed selection in the request phase.
    let committed = match (&binding.expected, &receipt.fates, phase) {
        (None, None, None) => receipt.activation == actual.activation,
        (Some(prior), Some(_), Some(Phase::Installed(activation, assembly, _))) => {
            prior.name == receipt.child.name
                && prior.generation == receipt.child.incarnation
                && prior.predecessor == Some(receipt.activation)
                && activation == actual.activation
                && assembly == actual.assembly
        }
        _ => false,
    };
    if !committed
        || receipt.revision != revision
        || receipt.hub != target.group
        || receipt.hub_birth != target.birth
        || receipt.hub_activation != target.activation
        || receipt.param != publication.param
        || receipt.class_birth != target.class_birth
        || receipt.ceiling != target.ceiling
        || receipt.key != binding.key
        || receipt.member_key != publication.member_key
        || receipt.assets != publication.assets
        || receipt.publication.as_ref() != Some(&install.operation)
        || receipt.fates != binding.fates
        || receipt.child.incarnation != actual.incarnation
        || actual.activation == 0
    {
        return Err(bad("the live child differs from the reviewed publication"));
    }
    let Answer::Precondition(p) = ask(Ask::ObserveGroup(receipt.child.name.clone()))? else {
        return Err(approval::stale());
    };
    if p.name != receipt.child.name
        || p.generation != actual.incarnation
        || p.predecessor != Some(actual.activation)
        || p.assembly != actual.assembly
        || p.store_id.is_none()
        || binding
            .expected
            .as_ref()
            .is_some_and(|prior| prior.store_id != p.store_id)
    {
        return Err(bad("the attached Store or activation changed"));
    }
    Ok(p)
}

pub(super) struct Decision {
    authority: u128,
    plan: DeploymentPlan,
}

impl Decision {
    pub(super) fn apply(
        mut self,
        host: &Target,
        compiler: CompilerIdentity,
        mut report: Value,
        saved: Option<&Value>,
        env: &mut Envelope,
    ) -> Result<(), Failure> {
        let authority = self.authority;
        let digest: [u8; 32] = self
            .plan
            .installation_decision((authority >> 64) as u64, authority as u64)
            .and_then(|b| b.try_into().ok())
            .ok_or_else(approval::stale)?;
        let install = self
            .plan
            .installation
            .as_mut()
            .ok_or_else(approval::stale)?;
        let request = hex::encode(&install.operation);
        env.set_operation(json!({"kind":"deployment","request_id":request}));
        let bounds = host.bounds(authority, None)?;
        report["target"] = json!(bounds.target);
        report["host_bounds"] = approval::limits(&bounds);
        install.decision = review_digest(digest, compiler, &bounds.target).to_vec();
        report["stage_digest"] = hex::encode(&install.decision).into();
        report["reviewable"] = true.into();
        let result = json!({"installation_decision":hex::encode(&digest),"install_id":hex::encode(&install.install_id),
            "previous":self.plan.previous.as_deref().map(hex::encode),"members":[],"app_key":self.plan.name,"distribution":report});
        revision::fits_frame(&self.plan)?;
        let Some(saved) = saved else {
            env.set_outcome("Planned", Effect::None);
            env.set_result(result);
            env.text
                .push(format!("Review Hub attachment {}", report["attachment"]));
            return Ok(());
        };
        if saved["result"] != result {
            return Err(approval::stale());
        }
        env.operation_mut()["id"] = format!("app/{authority:032x}/{request}").into();
        self.reconcile(|request| host.exchange(authority, &request), report, env)
    }

    fn reconcile(
        &self,
        send: impl Fn(Ask) -> Result<Answer, Failure>,
        mut report: Value,
        env: &mut Envelope,
    ) -> Result<(), Failure> {
        let ask = |request| match send(request)? {
            Answer::Error(c, v) => Err(Failure::authority(c, v)),
            answer => Ok(answer),
        };
        let install = self
            .plan
            .installation
            .as_ref()
            .ok_or_else(approval::stale)?;
        let request = hex::encode(&install.operation);
        let lookup = || {
            ask(Ask::Installation(
                install.tenant.clone(),
                install.alias.clone(),
            ))
        };
        // A lost save reply can be recovered by observation alone. Never
        // submit a second operation, or advance over an unrelated head.
        let current = match lookup()? {
            Answer::Installation(current) => current,
            _ => return Err(Failure::damaged("expected an installation receipt")),
        };
        let receipt = match current {
            Some(r) if r.plan == *install => r,
            other => {
                if other.as_ref().map(|r| &r.revision) != self.plan.previous.as_ref() {
                    return Err(approval::stale());
                }
                env.outcome.effect = Effect::Possible;
                let revision = match send(Ask::HubInstall(self.plan.clone()))? {
                    Answer::DeploymentSaved(id) if id.len() == 32 => id,
                    Answer::Error(c, v) => {
                        env.outcome.effect = Effect::None;
                        return Err(Failure::authority(c, v));
                    }
                    _ => return Err(Failure::damaged("expected the attachment revision")),
                };
                env.operation_mut()["revision"] = hex::encode(&revision).into();
                let Answer::Installation(Some(r)) = lookup()? else {
                    return Err(Failure::damaged("missing attachment receipt"));
                };
                if r.plan != *install || r.revision != revision {
                    return Err(Failure::damaged(
                        "attachment receipt differs from the decision",
                    ));
                }
                r
            }
        };
        if receipt.revision.len() != 32 {
            return Err(Failure::damaged("malformed attachment revision"));
        }
        let revision = hex::encode(&receipt.revision);
        env.operation_mut()["revision"] = revision.clone().into();
        report["reviewable"] = false.into();
        let mut output =
            json!({"distribution":report,"revision":revision,"settled":receipt.settled});
        let binding = install.attachment.as_ref().ok_or_else(approval::stale)?;
        if !receipt.settled {
            env.exit = 75;
            env.set_outcome("AwaitManager", Effect::Partial);
            env.text.push(format!(
                "Manager action pending for operation {request} and revision {revision}"
            ));
        } else if binding.retire {
            env.set_outcome("Retired", Effect::Retired);
        } else {
            output["child"] = subject(&child(&ask, install, &receipt.revision)?);
            // Only the manager can resolve a live binding. A reviewed front
            // or an issued address alone cannot establish one for the CLI.
            let line = &binding.target.line;
            let endpoint = if line.ceiling.front.is_none() || line.origin.is_none() {
                "Private"
            } else {
                "Unavailable"
            };
            output["endpoint"] = endpoint.into();
            env.text
                .push(format!("Attached child endpoint: {endpoint}"));
            env.set_outcome("Installed", Effect::Committed);
        }
        env.set_result(output);
        Ok(())
    }
}

#[cfg(test)]
mod tests;

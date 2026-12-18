//! An operator operation outlives the connection that submitted it. The review
//! excludes fresh request IDs. The durable map binds them to the exact asks.
use super::{operations_dir, persist, private_file};
use crate::{
    launcher::session::{Wire, Writer},
    operator::{Ask, Bounds, DeploymentPlan},
    operator_cli::{
        decision::DeployApprove,
        finite::{Effect, Failure, RefusalCode},
        request_id,
        topology::Reason,
    },
};
use hirsel_core_ids::hex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io, path::PathBuf};

pub fn with_reason(mut failure: Failure, reason: Reason) -> Failure {
    let refusal = &mut failure.refusal;
    if Reason::of(&refusal.message).is_none() {
        let message = format!("{}: {}", reason.code(), refusal.message);
        for diagnostic in &mut failure.diagnostics {
            if diagnostic.code == refusal.code && diagnostic.message == refusal.message {
                diagnostic.message.clone_from(&message);
            }
        }
        refusal.message = message;
    }
    failure
}

pub fn catalog(failure: Failure, effect: Effect) -> Failure {
    let reason = match failure.refusal.code {
        RefusalCode::Conflict | RefusalCode::InvalidInput
            if failure.refusal.message == "catalog identity changed" =>
        {
            Reason::CatalogChanged
        }
        RefusalCode::Conflict | RefusalCode::RegistrationMismatch => Reason::StalePlan,
        RefusalCode::Denied if failure.refusal.message == "operator key is not enrolled" => {
            Reason::OperatorRequired
        }
        RefusalCode::Unavailable | RefusalCode::Deadline | RefusalCode::Network => {
            if effect == Effect::None {
                Reason::NoPermittedPath
            } else {
                Reason::OutcomeUnknown
            }
        }
        RefusalCode::InvalidReply | RefusalCode::Interrupted if effect != Effect::None => {
            Reason::OutcomeUnknown
        }
        RefusalCode::ObjectStoreUnavailable => Reason::StoreUnreachable,
        _ => return failure,
    };
    with_reason(failure, reason)
}

fn stale() -> Failure {
    Failure::input(
        "approve",
        "StalePlan: review the current release and Catalog before submitting",
    )
}

fn unresolved() -> Failure {
    Failure::blocked(
        RefusalCode::Unavailable,
        "OutcomeUnknown: restore the original parent operation and child receipts",
    )
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Child {
    pub catalog: String,
    pub request: String,
    pub group: String,
    pub role: String,
    pub operation: String,
    pub predecessor: String,
    pub input_digest: String,
    pub intent_digest: String,
}

#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Parent {
    request: String,
    pub review_digest: String,
    children: Vec<Child>,
}

#[cfg(test)]
thread_local! {
    pub(crate) static PERSISTED: std::cell::OnceCell<std::sync::mpsc::Sender<Value>> =
        const { std::cell::OnceCell::new() };
}

impl Parent {
    pub fn children(&self) -> &[Child] {
        &self.children
    }

    fn path(request: &str) -> Result<PathBuf, Failure> {
        Ok(operations_dir()?.join(format!("deployment-{request}.json")))
    }

    pub fn load(request: &[u8]) -> Result<Option<Self>, Failure> {
        let request = hex::encode(request);
        let path = Self::path(&request)?;
        let Some(file) = private_file(&path)? else {
            if path
                .with_extension("issued")
                .try_exists()
                .map_err(Failure::io)?
            {
                return Err(unresolved());
            }
            return Ok(None);
        };
        let parent: Self = serde_json::from_reader(file).map_err(|_| unresolved())?;
        if parent.request != request || parent.children.is_empty() {
            return Err(unresolved());
        }
        Ok(Some(parent))
    }

    pub fn issued(&self) -> Result<bool, Failure> {
        Self::path(&self.request)?
            .with_extension("issued")
            .try_exists()
            .map_err(Failure::io)
    }

    pub fn child_id(&self, authority: u128, index: usize, name: &str) -> Result<Vec<u8>, Failure> {
        let child = self.children.get(index).ok_or_else(stale)?;
        if child.catalog != format!("{authority:032x}") {
            return Err(Failure::input(
                "approve",
                "CatalogChanged: child belongs to a different Catalog",
            ));
        }
        if child.group != name {
            return Err(stale());
        }
        request_id(Some(child.request.clone())).map_err(|_| unresolved())
    }

    /// The second no-replace publication marks the first possible dispatch.
    /// A preview has a review map but no such marker. Missing or substituted
    /// recovery data after dispatch must never cause new child IDs to be sent.
    pub fn record(&self, preview: bool) -> Result<bool, Failure> {
        let path = Self::path(&self.request)?;
        match persist(&path, self) {
            Ok(()) => {
                #[cfg(test)]
                PERSISTED.with(|observer| {
                    if let Some(tx) = observer.get() {
                        tx.send(serde_json::to_value(self).unwrap()).unwrap();
                    }
                });
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let key = hex::decode(&self.request).ok_or_else(unresolved)?;
                if Self::load(&key)?.as_ref() != Some(self) {
                    return Err(stale());
                }
            }
            Err(e) => return Err(Failure::io(e)),
        }
        if preview {
            return Ok(false);
        }
        let issued = path.with_extension("issued");
        let digest = hex::encode(&Sha256::digest(
            serde_json::to_vec(self).map_err(Failure::damaged)?,
        ));
        match persist(&issued, &digest) {
            Ok(()) => Ok(false),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let file = private_file(&issued)?.ok_or_else(unresolved)?;
                let saved: String = serde_json::from_reader(file).map_err(|_| unresolved())?;
                if saved != digest {
                    return Err(unresolved());
                }
                Ok(true)
            }
            Err(e) => Err(Failure::io(e)),
        }
    }

    pub fn approve(
        &self,
        reply: &Value,
        app_key: &str,
        desired: Option<&str>,
    ) -> Result<(), Failure> {
        if reply["target"]["authority"] != self.children[0].catalog {
            return Err(Failure::input(
                "approve",
                "CatalogChanged: review belongs to a different Catalog",
            ));
        }
        if reply["v"] != hirsel_envelope::SCHEMA_VERSION
            || reply["command"] != "deploy"
            || reply["result"]["app_key"] != app_key
            || reply["result"]["desired_digest"].as_str() != desired
            || reply["contract"] != "plan"
            || reply["exit"] != 0
            || reply["outcome"]["kind"] != "Planned"
            || reply["outcome"]["effect"] != "none"
            || reply["operation"]["kind"] != "deployment"
            || reply["operation"]["request_id"] != self.request
            || reply["operation"]["review_digest"] != self.review_digest
            || reply["operation"]["children"]
                != serde_json::to_value(self.children()).map_err(Failure::damaged)?
            || reply["result"]["review_digest"] != self.review_digest
        {
            return Err(stale());
        }
        Ok(())
    }
}

pub fn approval(approve: Option<&DeployApprove>) -> Result<Option<Value>, Failure> {
    let Some(DeployApprove::File(path)) = approve else {
        return Ok(None);
    };
    let file =
        std::fs::File::open(path).map_err(|e| with_reason(Failure::io(e), Reason::StalePlan))?;
    let value: Value = serde_json::from_reader(file).map_err(|_| stale())?;
    Ok(Some(value))
}

pub fn approved_request(
    approve: Option<&DeployApprove>,
    explicit: Option<String>,
) -> Result<Vec<u8>, Failure> {
    let Some(reply) = approval(approve)? else {
        return request_id(explicit).map_err(|e| Failure::input("request-id", e));
    };
    let id = reply["operation"]["request_id"]
        .as_str()
        .ok_or_else(stale)?;
    if explicit.as_deref().is_some_and(|s| s != id) {
        return Err(stale());
    }
    request_id(Some(id.to_owned())).map_err(|_| stale())
}

pub struct Review {
    bytes: Writer,
    parent: Parent,
}

impl Review {
    pub fn new(request: &[u8]) -> Self {
        let mut bytes = Writer::default();
        bytes.bytes(b"hirsel.operator.deployment.review.v1");
        Self {
            bytes,
            parent: Parent {
                request: hex::encode(request),
                review_digest: String::new(),
                children: vec![],
            },
        }
    }

    pub fn revision(
        &mut self,
        authority: u128,
        bounds: &Bounds,
        plan: &DeploymentPlan,
    ) -> Result<(), Failure> {
        if plan.roots.is_empty() || plan.roots.len() > 64 {
            return Err(stale());
        }
        let mut normalized = plan.clone();
        if let Some(install) = &mut normalized.installation {
            install.decision.clear();
        }
        for root in &mut normalized.roots {
            let mut ask = Ask::decode(&root.begin)
                .map_err(|e| with_reason(Failure::io(e), Reason::StalePlan))?;
            let (id, subject, operation, input) = match &mut ask {
                Ask::Begin(id, p, input, ..) => (id, p, "begin", input.encode()),
                Ask::Register(id, _, input, _, _, p, _) => (id, p, "register", input.encode()),
                _ => return Err(stale()),
            };
            let request = hex::encode(id);
            if id.len() != 16
                || request == self.parent.request
                || self.parent.children.iter().any(|c| c.request == request)
                || root.intent_digest != Sha256::digest(&root.begin).as_slice()
            {
                return Err(unresolved());
            }
            let role = if root.job { "job" } else { "root" };
            self.parent.children.push(Child {
                catalog: format!("{authority:032x}"),
                request,
                group: subject.name.clone(),
                role: role.into(),
                operation: operation.into(),
                predecessor: hex::encode(&subject.encode()),
                input_digest: hex::encode(&Sha256::digest(input)),
                intent_digest: hex::encode(&root.intent_digest),
            });
            id.fill(0);
            root.begin = ask.encode();
            root.intent_digest = Sha256::digest(&root.begin).to_vec();
        }
        // Host-local paths and connectivity observations are not policy.
        let mut limits = bounds.clone();
        limits.state.clear();
        limits.put(&mut self.bytes);
        self.bytes.u64((authority >> 64) as u64);
        self.bytes.u64(authority as u64);
        normalized.put(&mut self.bytes);
        Ok(())
    }

    pub fn finish(mut self) -> Parent {
        self.parent.review_digest = hex::encode(&Sha256::digest(self.bytes.0));
        self.parent
    }
}

// platform-revision.deployment_save hashes (String, CatalogStore, DeploymentPlan).
pub fn revision(authority: u128, plan: &DeploymentPlan) -> Vec<u8> {
    let mut bytes = Writer::default();
    bytes.bytes(b"hirsel.host.deployment.plan.v1");
    bytes.u64((authority >> 64) as u64);
    bytes.u64(authority as u64);
    plan.put(&mut bytes);
    Sha256::digest(bytes.0).to_vec()
}

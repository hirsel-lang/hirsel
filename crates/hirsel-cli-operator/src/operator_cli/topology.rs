//! The deploy plan's `topology` section: the evidence behind each material choice,
//! one state per fact, typed reasons, and the next action an operator may take.
//! It renders what the planner and the Catalog report. It never grants or decides.
use super::finite::Envelope;
use crate::operator::Registration;
use serde_json::{Value, json};

/// Why a plan cannot proceed or a submission cannot finish. Each failure starts
/// with its code followed by `: `, so text and JSON readers recover the same reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    NoContact,
    NoPermittedPath,
    ProfileTooLarge,
    TransitExhausted,
    OperatorRequired,
    CatalogChanged,
    AdmissionHeld,
    StoreUnreachable,
    NoIndependentWitness,
    NoEligibleTarget,
    OriginUnapproved,
    StalePlan,
    OutcomeUnknown,
}

impl Reason {
    const ALL: [Reason; 13] = [
        Reason::NoContact,
        Reason::NoPermittedPath,
        Reason::ProfileTooLarge,
        Reason::TransitExhausted,
        Reason::OperatorRequired,
        Reason::CatalogChanged,
        Reason::AdmissionHeld,
        Reason::StoreUnreachable,
        Reason::NoIndependentWitness,
        Reason::NoEligibleTarget,
        Reason::OriginUnapproved,
        Reason::StalePlan,
        Reason::OutcomeUnknown,
    ];

    pub(crate) fn code(self) -> &'static str {
        match self {
            Reason::NoContact => "NoContact",
            Reason::NoPermittedPath => "NoPermittedPath",
            Reason::ProfileTooLarge => "ProfileTooLarge",
            Reason::TransitExhausted => "TransitExhausted",
            Reason::OperatorRequired => "OperatorRequired",
            Reason::CatalogChanged => "CatalogChanged",
            Reason::AdmissionHeld => "AdmissionHeld",
            Reason::StoreUnreachable => "StoreUnreachable",
            Reason::NoIndependentWitness => "NoIndependentWitness",
            Reason::NoEligibleTarget => "NoEligibleTarget",
            Reason::OriginUnapproved => "OriginUnapproved",
            Reason::StalePlan => "StalePlan",
            Reason::OutcomeUnknown => "OutcomeUnknown",
        }
    }

    /// The reason a failure message names in its leading `Code:`.
    pub(crate) fn of(message: &str) -> Option<Reason> {
        let (code, _) = message.split_once(':')?;
        Self::ALL.into_iter().find(|r| r.code() == code)
    }

    /// The next action the operator is allowed to take.
    pub(crate) fn next(self) -> &'static str {
        match self {
            Reason::NoContact => "approve a contact hint that both hosts can reach",
            Reason::NoPermittedPath => "approve a network or transit profile for this host pair",
            Reason::ProfileTooLarge => {
                "choose a smaller profile or approve a larger transit allowance"
            }
            Reason::TransitExhausted => "wait for the transit window or raise its byte ceiling",
            Reason::OperatorRequired => {
                "authenticate as an enrolled operator at the target Catalog"
            }
            Reason::CatalogChanged => "plan again and review the plan against the current Catalog",
            Reason::AdmissionHeld => "decide the held admission with hirsel op decide",
            Reason::StoreUnreachable => "restore access to the Store bucket, then plan again",
            Reason::NoIndependentWitness => {
                "add an independent host for the required failure scenario"
            }
            Reason::NoEligibleTarget => {
                "widen the eligible hosts or relax the placement constraints"
            }
            Reason::OriginUnapproved => "approve the origin binding for this birth and release",
            Reason::StalePlan => "plan again and review the new review digest",
            Reason::OutcomeUnknown => {
                "resume with the original --request-id; hirsel op get reads each child"
            }
        }
    }
}

/// The evidence state of one fact. A declaration or a static hint is never `Verified`.
/// The online planner adds `Stale` and `Blocked(Reason)` when it reads sampled snapshots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fact {
    Verified,
    Declared,
    Unknown,
}

impl Fact {
    fn json(self) -> Value {
        let state = match self {
            Fact::Verified => "Verified",
            Fact::Declared => "Declared",
            Fact::Unknown => "Unknown",
        };
        json!({ "state": state })
    }
}

/// A refusal that names a typed reason gets that reason's next action as the first text line,
/// so the default text gives the first actionable blocker. The refusal and exit stay unchanged.
pub(crate) fn explain(env: &mut Envelope) {
    let Some(error) = env.error.as_ref() else {
        return;
    };
    if let Some(reason) = Reason::of(&error.message) {
        env.text
            .insert(0, format!("blocker {}: {}", reason.code(), reason.next()));
    }
}

/// Text lines for the reviewed parent operation: its review digest and each child by role,
/// qualified Catalog and request identity, as the durable parent map records them.
pub(crate) fn children_text(env: &mut Envelope) {
    let Some(operation) = env.operation.as_ref() else {
        return;
    };
    let Some(children) = operation["children"].as_array() else {
        return;
    };
    let mut lines = Vec::with_capacity(children.len() + 1);
    if let Some(digest) = operation["review_digest"].as_str() {
        lines.push(format!("review {digest}"));
    }
    for child in children {
        let field = |key: &str| child[key].as_str().unwrap_or("?").to_owned();
        lines.push(format!(
            "child {} {} catalog/{} request {} ({})",
            field("role"),
            field("group"),
            field("catalog"),
            field("request"),
            field("operation"),
        ));
    }
    env.text.splice(0..0, lines);
}

/// What a deploy of this registration requires from its eligible hosts.
fn required(registration: &Registration) -> Vec<&'static str> {
    let mut caps = vec!["execution", "storage"];
    if !registration.fronts.is_empty() {
        caps.push("https_termination");
    }
    caps
}

/// The `topology` of one offline root. Offline planning reads no snapshot and measures
/// nothing, so every runtime fact is `Unknown` and only local checks can verify.
pub(crate) fn offline_root(
    group: &str,
    registration: &Registration,
    spread: Option<&[String]>,
    target: &str,
    dependencies: &Value,
    root: &Value,
) -> Value {
    let recipe = if root["recipe_resolved"] == true {
        Fact::Verified
    } else if root["recipe"].is_string() {
        Fact::Declared
    } else {
        Fact::Unknown
    };
    let facts = [
        ("composition", Fact::Verified),
        ("recipe", recipe),
        ("target", Fact::Declared),
        ("catalog", Fact::Unknown),
        ("contact", Fact::Unknown),
        ("store", Fact::Unknown),
        ("headroom", Fact::Unknown),
    ];
    let missing: Vec<&str> = facts
        .iter()
        .filter(|(_, fact)| *fact != Fact::Verified)
        .map(|(name, _)| *name)
        .collect();
    json!({
        "group": group,
        "required_capabilities": required(registration),
        "regions": spread,
        "target": target,
        "profile": null,
        "carrier": null,
        "dependencies": dependencies,
        "facts": facts.iter().map(|(n, f)| (n.to_string(), f.json())).collect::<serde_json::Map<_, _>>(),
        "missing_evidence": missing,
        "headroom": null,
    })
}

/// The offline `topology` section and the first actionable blocker for the text output.
pub(crate) fn offline(roots: Vec<Value>, blocker: Option<String>, env: &mut Envelope) {
    let first = blocker.unwrap_or_else(|| {
        "no local blocker; plan with --context NAME to read the Catalog snapshot".to_owned()
    });
    env.result_mut()["topology"] = json!({
        "policy_digest": null,
        "snapshot_revision": null,
        "sample_age_seconds": null,
        "roots": roots,
        "reasons": [],
        "failure_scenarios": [],
    });
    env.text.insert(0, format!("blocker {first}"));
}

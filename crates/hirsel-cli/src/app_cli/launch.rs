//! APP-4 input delivery for one consumer process.
//!
//! Every input the plan names for the consumer becomes an explicit action on its reserved
//! name: set to the bound address, or cleared. An absent optional input never inherits an
//! unrelated value from the invoking shell, and an absent required input refuses before the
//! consumer is invoked.
use super::{Binding, CheckedPlan, Diagnostic, EndpointValue, Kind, refusal};
use hirsel_core_net::{ReservedEnv, ReservedEnvRefusal};

/// Kinds a program receives through a reserved per-invocation Env name.
fn env_delivered(kind: Kind) -> bool {
    matches!(kind, Kind::Link | Kind::ProgramInput | Kind::PrivateEnv)
}

/// A dev session's stable address for an in-app provider's export, allocated before any
/// peer started.
pub(crate) type Session<'a> = &'a dyn Fn(&EndpointValue) -> Option<String>;

/// The consumer's inputs and ordered endpoint arguments, resolved together so that one
/// refusal stops the launch before either is applied.
#[derive(Debug)]
pub(crate) struct Inputs {
    pub(crate) env: ReservedEnv,
    /// Endpoint addresses in declared position order, after the invoker's own arguments.
    pub(crate) arguments: Vec<String>,
}

/// One binding's value: the bound address, or `None` for an absent optional input.
fn value(b: &EndpointValue, session: Session) -> Result<Option<String>, Diagnostic> {
    let fail = |message: &str| refusal("APP-BIND", message, &b.consumer, &b.slot);
    match b.source {
        Binding::Absent if b.required => Err(fail("missing required binding")),
        Binding::Absent => Ok(None),
        Binding::External if b.address.is_empty() => Err(fail("attached input has no address")),
        Binding::External => Ok(Some(b.address.clone())),
        Binding::Session => match (b.address.is_empty(), session(b)) {
            (false, _) => Ok(Some(b.address.clone())),
            (true, Some(address)) => Ok(Some(address)),
            (true, None) => Err(fail("session input has no allocated address")),
        },
        Binding::Contract => Err(fail("a contract binding cannot launch")),
    }
}

pub(crate) fn inputs(
    plan: &CheckedPlan,
    consumer: &str,
    session: Session,
) -> Result<Inputs, Diagnostic> {
    let mut env = Vec::new();
    let mut arguments = Vec::new();
    for b in plan
        .connect
        .bindings
        .iter()
        .filter(|b| b.consumer == consumer)
    {
        if env_delivered(b.delivery) {
            env.push((b.slot.clone(), value(b, session)?.map(String::into_bytes)));
        } else if let Some(index) = b.argv_index {
            let Some(address) = value(b, session)? else {
                return Err(refusal(
                    "APP-BIND",
                    "an argument has no value",
                    consumer,
                    &b.slot,
                ));
            };
            arguments.push((index, address));
        }
    }
    arguments.sort();
    let positions: Vec<u64> = arguments.iter().map(|(index, _)| *index).collect();
    if positions != (1..=positions.len() as u64).collect::<Vec<_>>() {
        return Err(refusal(
            "APP-BIND",
            "argument positions are not 1..n",
            consumer,
            "",
        ));
    }
    let env = ReservedEnv::new(env).map_err(|refused| {
        let slot = match &refused {
            ReservedEnvRefusal::Name(n)
            | ReservedEnvRefusal::Value(n)
            | ReservedEnvRefusal::Conflict(n) => n.clone(),
        };
        refusal("APP-BIND", &refused.to_string(), consumer, &slot)
    })?;
    Ok(Inputs {
        env,
        arguments: arguments.into_iter().map(|(_, a)| a).collect(),
    })
}

/// The workspace-relative package of a selected runnable member.
pub(crate) fn package_of<'a>(plan: &'a CheckedPlan, key: &str) -> Result<&'a str, Diagnostic> {
    plan.ship
        .slots
        .iter()
        .find(|f| f.key == key && matches!(f.kind, Kind::Entry | Kind::LocalProgram))
        .map(|f| f.package.as_str())
        .ok_or_else(|| refusal("APP-SELECT", "member is not a selected program", key, ""))
}

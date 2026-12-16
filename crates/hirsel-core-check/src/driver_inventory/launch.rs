//! The launch pair and the CAP-4 grant binding plan (DRV-4).
//!
//! The primary's ordered inputs split into `D`, its own inputs, and `P`, the
//! producer's. A request binds once against `D` then `P`. Every other
//! grant-bearing Host export projects onto `D` only: a projection onto the
//! flattened thunk would let a producer-only input reach an offline export.

use super::{
    ClosedType, FunctionHeader, FunctionIdentity, GrantBindingPlan, GrantProjection, GrantSlot,
    HeaderParam, ParamMode, ProducePair,
};

/// Why a launch phase, its producer or another Host export was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchError {
    /// The primary declares a final `take` but no `produce`.
    UnpairedTake,
    /// `produce` names a producer but the primary has no final `take`.
    UnpairedProduce,
    /// A `take` that is not the primary's final parameter, or any `take` in a
    /// producer or another export.
    MisplacedTake {
        function: &'static str,
        name: String,
    },
    /// The primary's success type is not unit.
    PrimaryResult,
    /// The producer's success type is not the primary's final owned input.
    SuccessMismatch,
    /// The two calls do not share one error type.
    ErrorMismatch,
    /// A producer input repeats a primary driver input's name.
    DuplicateParameter { name: String },
    /// An export input is not one of the primary's own inputs.
    ProjectionUnknown { export: String, name: String },
    /// An export input has the primary input's name but not its type or mode.
    ProjectionMismatch { export: String, name: String },
    /// An export lists primary inputs out of order or twice.
    ProjectionOrder { export: String, name: String },
    /// Only the paired primary may receive this execution input.
    ExecutionInput { name: String },
    /// Two projections share a key.
    DuplicateProjection { export: String },
    /// The producer is reachable from a root other than the hosted primary.
    ProducerReachable { root: String },
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnpairedTake => {
                f.write_str("the launch phase takes a final owned input but declares no produce")
            }
            Self::UnpairedProduce => {
                f.write_str("produce is declared but the launch phase has no final take input")
            }
            Self::MisplacedTake { function, name } => write!(
                f,
                "{function} input `{name}` is a take; only the launch phase's final input can be"
            ),
            Self::PrimaryResult => f.write_str("the launch phase must return Result[(), E]"),
            Self::SuccessMismatch => f.write_str(
                "the producer's success type is not the launch phase's final take input",
            ),
            Self::ErrorMismatch => {
                f.write_str("the producer and the launch phase must use one error type")
            }
            Self::DuplicateParameter { name } => write!(
                f,
                "producer input `{name}` repeats a launch phase input; give each input its own name"
            ),
            Self::ProjectionUnknown { export, name } => write!(
                f,
                "export {export} input `{name}` is not one of the launch phase's own inputs"
            ),
            Self::ProjectionMismatch { export, name } => write!(
                f,
                "export {export} input `{name}` differs in type or mode from the launch phase input"
            ),
            Self::ProjectionOrder { export, name } => write!(
                f,
                "export {export} input `{name}` is out of the launch phase's order"
            ),
            Self::ExecutionInput { name } => write!(
                f,
                "execution input `{name}` must be plain and exclusive to the primary"
            ),
            Self::DuplicateProjection { export } => {
                write!(f, "export {export} is projected twice")
            }
            Self::ProducerReachable { root } => write!(
                f,
                "root {root} reaches the producer; only the launch phase may run it"
            ),
        }
    }
}

impl std::error::Error for LaunchError {}

/// The primary's inputs other than its final `take`, refusing any other `take`.
fn driver_inputs(primary: &FunctionHeader) -> Result<&[HeaderParam], LaunchError> {
    let params = match primary.params.split_last() {
        Some((last, rest)) if last.mode == ParamMode::Take => rest,
        _ => &primary.params[..],
    };
    no_take(params, "launch phase")?;
    Ok(params)
}

fn no_take(params: &[HeaderParam], function: &'static str) -> Result<(), LaunchError> {
    match params.iter().find(|p| p.mode == ParamMode::Take) {
        Some(param) => Err(LaunchError::MisplacedTake {
            function,
            name: param.name.clone(),
        }),
        None => Ok(()),
    }
}

/// Pair the primary launch phase with its producer from their checked headers.
/// `unit` is the closed identity of `()`.
pub fn produce_pair(
    primary: &FunctionHeader,
    producer: &FunctionHeader,
    launch: FunctionIdentity,
    unit: &ClosedType,
) -> Result<ProducePair, LaunchError> {
    let inputs = driver_inputs(primary)?;
    let moved = match primary.params.last() {
        Some(last) if last.mode == ParamMode::Take => &last.ty,
        _ => return Err(LaunchError::UnpairedProduce),
    };
    no_take(&producer.params, "producer")?;
    if &primary.ok != unit {
        return Err(LaunchError::PrimaryResult);
    }
    if &producer.ok != moved {
        return Err(LaunchError::SuccessMismatch);
    }
    if producer.error != primary.error {
        return Err(LaunchError::ErrorMismatch);
    }
    Ok(ProducePair {
        primary: primary.function.clone(),
        producer: producer.function.clone(),
        launch,
        moved: moved.clone(),
        error: primary.error.clone(),
        driver_inputs: inputs.len() as u32,
        thunk: inputs.iter().chain(&producer.params).cloned().collect(),
    })
}

/// Apply CAP-4 once to `D` followed by `P` (the moved value excluded), and
/// project each other grant-bearing Host export onto `D`: every input must
/// name a primary input with identical type and mode, at strictly increasing
/// ordinals. Grant-free exports carrying only protocol payloads are not passed
/// here; they receive no grants.
pub fn grant_binding_plan(
    primary: &FunctionHeader,
    producer: Option<&FunctionHeader>,
    exports: &[(&str, &FunctionHeader)],
) -> Result<GrantBindingPlan, LaunchError> {
    let inputs = driver_inputs(primary)?;
    let takes = inputs.len() != primary.params.len();
    match (takes, producer) {
        (true, None) => return Err(LaunchError::UnpairedTake),
        (false, Some(_)) => return Err(LaunchError::UnpairedProduce),
        _ => {}
    }
    let slot = |function: &FunctionHeader, (ordinal, param): (usize, &HeaderParam)| GrantSlot {
        function: function.function.clone(),
        ordinal: ordinal as u32,
        name: param.name.clone(),
        ty: param.ty.clone(),
    };
    let mut slots: Vec<GrantSlot> = inputs
        .iter()
        .enumerate()
        .map(|p| slot(primary, p))
        .collect();
    if let Some(producer) = producer {
        no_take(&producer.params, "producer")?;
        for param in producer.params.iter().enumerate() {
            if slots.iter().any(|s| s.name == param.1.name) {
                return Err(LaunchError::DuplicateParameter {
                    name: param.1.name.clone(),
                });
            }
            slots.push(slot(producer, param));
        }
    }
    if producer.is_some() {
        for input in inputs {
            if super::ExecutionInput::of(&input.ty).is_some()
                && (input.mode != ParamMode::Plain
                    || slots
                        .iter()
                        .any(|slot| slot.name != input.name && slot.ty == input.ty)
                    || exports.iter().any(|(_, phase)| {
                        phase.params.iter().any(|param| param.name == input.name)
                    }))
            {
                return Err(LaunchError::ExecutionInput {
                    name: input.name.clone(),
                });
            }
        }
    }
    let mut projections = Vec::with_capacity(exports.len());
    for &(key, export) in exports {
        no_take(&export.params, "export")?;
        let mut primary_ordinals = Vec::with_capacity(export.params.len());
        let mut next = 0;
        for param in &export.params {
            let at = || (key.to_owned(), param.name.clone());
            let ordinal = inputs
                .iter()
                .position(|p| p.name == param.name)
                .ok_or_else(|| {
                    let (export, name) = at();
                    LaunchError::ProjectionUnknown { export, name }
                })?;
            if inputs[ordinal] != *param {
                let (export, name) = at();
                return Err(LaunchError::ProjectionMismatch { export, name });
            }
            if ordinal < next {
                let (export, name) = at();
                return Err(LaunchError::ProjectionOrder { export, name });
            }
            next = ordinal + 1;
            primary_ordinals.push(ordinal as u32);
        }
        projections.push(GrantProjection {
            key: key.to_owned(),
            function: export.function.clone(),
            primary_ordinals,
        });
    }
    projections.sort_by(|a, b| a.key.cmp(&b.key));
    if let Some(pair) = projections.windows(2).find(|w| w[0].key == w[1].key) {
        return Err(LaunchError::DuplicateProjection {
            export: pair[0].key.clone(),
        });
    }
    Ok(GrantBindingPlan { slots, projections })
}

/// Refuse a producer reachable from any root but the hosted primary, whatever
/// its arity: offline roots never run client startup. `reach` lists each
/// root's reached functions from its checked reachability projection.
pub fn refuse_offline_producer<'a>(
    pair: &ProducePair,
    primary_root: &str,
    reach: impl IntoIterator<Item = (&'a str, &'a [FunctionIdentity])>,
) -> Result<(), LaunchError> {
    for (root, reached) in reach {
        if root != primary_root && reached.contains(&pair.producer) {
            return Err(LaunchError::ProducerReachable {
                root: root.to_owned(),
            });
        }
    }
    Ok(())
}

//! A development configuration's startup plan and the refusals that stop it.
//! Checking and evaluating the configuration function stays with the compiler.
use std::fmt;

#[path = "dev_config/plan.rs"]
mod plan;
pub use plan::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BudgetKind {
    Steps,
    Bytes,
    Activations,
    Instructions,
    HostMemory,
    OutputBytes,
}

impl fmt::Display for BudgetKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Steps => "steps",
            Self::Bytes => "bytes",
            Self::Activations => "activations",
            Self::Instructions => "instructions",
            Self::HostMemory => "host memory",
            Self::OutputBytes => "output bytes",
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DevConfigRefusal {
    MissingEntry,
    MissingBody(String),
    Waits(String),
    ParametersUnsupported(usize),
    NonClosedReturnType(String),
    ClosedOperation { name: &'static str, caller: String },
    ForeignImport { callee: String, caller: String },
    EffectfulOperation { op: String, caller: String },
    IndirectCall { caller: String },
    BudgetExhausted(BudgetKind),
    EvaluationFailed(Vec<String>),
    InvalidEvaluation(String),
    NoService,
    MalformedPlan(String),
}

impl fmt::Display for DevConfigRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingEntry => f.write_str("missing explicit configuration function"),
            Self::MissingBody(name) => {
                write!(f, "configuration function `{name}` has no body")
            }
            Self::Waits(name) => write!(f, "configuration function `{name}` may wait"),
            Self::ParametersUnsupported(count) => write!(
                f,
                "configuration function takes {count} runtime parameters; expected 0"
            ),
            Self::NonClosedReturnType(why) => {
                write!(f, "configuration return type is not closed: {why}")
            }
            Self::ClosedOperation { name, caller } => {
                write!(
                    f,
                    "configuration reaches closed operation `{name}` in `{caller}`"
                )
            }
            Self::ForeignImport { callee, caller } => {
                write!(
                    f,
                    "configuration reaches foreign import `{callee}` in `{caller}`"
                )
            }
            Self::EffectfulOperation { op, caller } => {
                write!(
                    f,
                    "configuration reaches effectful operation `{op}` in `{caller}`"
                )
            }
            Self::IndirectCall { caller } => {
                write!(f, "configuration performs an indirect call in `{caller}`")
            }
            Self::BudgetExhausted(kind) => {
                write!(f, "configuration evaluation exhausted its {kind} budget")
            }
            Self::EvaluationFailed(chain) => write!(
                f,
                "configuration evaluation failed: {}",
                chain.first().map_or("failure", String::as_str)
            ),
            Self::InvalidEvaluation(why) => {
                write!(f, "configuration evaluation stopped: {why}")
            }
            Self::NoService => {
                f.write_str("configuration declared NoService and cannot serve or stage")
            }
            Self::MalformedPlan(why) => {
                write!(f, "malformed startup configuration plan: {why}")
            }
        }
    }
}

impl std::error::Error for DevConfigRefusal {}

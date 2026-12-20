//! A development configuration's startup plan and the refusals that stop it.
//! Checking and evaluating the configuration function stays with the compiler.
use std::fmt;

#[path = "dev_config/plan.rs"]
mod plan;
pub use plan::*;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DevConfigRefusal {
    NoService,
    MalformedPlan(String),
}

impl fmt::Display for DevConfigRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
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

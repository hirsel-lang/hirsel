use crate::finite;
use crate::operator::Class;
use std::path::PathBuf;
use std::time::Duration;

pub mod bounds;
pub mod bucket;
#[cfg(test)]
mod class_history;
#[cfg(test)]
pub mod config;
pub mod context;
pub(crate) mod control_bucket;
#[cfg(test)]
mod execution;
#[cfg(test)]
mod helper_output;
pub mod operators;
pub(crate) mod pairing;
pub mod pitr;
pub mod pitr_decision;
pub mod receipt;
#[cfg(test)]
mod store_desk;
pub mod store_process;
#[cfg(any(test, feature = "host-test-fixtures"))]
pub mod test_root;
pub mod transport;

type Error = Box<dyn std::error::Error>;

const PIN_WAIT: Duration = Duration::from_secs(5);

pub fn installed(name: &str) -> Result<PathBuf, Error> {
    let executable = hirsel_host_tools::compiler_executable()?;
    let installation = hirsel_code_admission::installation::Installed::discover(&executable)?
        .ok_or("hirsel is not running from an installation")?;
    Ok(installation.libexec(name))
}

impl From<Class> for hirsel_host_tools::envelope::RefusalCode {
    fn from(class: Class) -> Self {
        use hirsel_host_tools::envelope::RefusalCode as R;
        match class {
            Class::Protocol => R::Protocol,
            Class::Denied => R::Denied,
            Class::UnknownRequest => R::UnknownRequest,
            Class::UnknownGroup => R::UnknownGroup,
            Class::UnknownActivation => R::UnknownActivation,
            Class::InvalidRetention => R::InvalidRetention,
            Class::RegistrationMismatch => R::RegistrationMismatch,
            Class::BucketRequired => R::BucketRequired,
            Class::LifecycleUnknown => R::LifecycleUnknown,
            Class::LifecycleMatch => R::LifecycleMatch,
            Class::LifecycleDenied => R::LifecycleDenied,
            Class::LifecycleOwnerMissing => R::LifecycleOwnerMissing,
            Class::LifecycleOwnerUnexpected => R::LifecycleOwnerUnexpected,
            Class::Conflict => R::Conflict,
            Class::Busy => R::Busy,
            Class::Full => R::Full,
            Class::Invalid => R::InvalidInput,
            Class::Unassembled => R::Unassembled,
            Class::Store => R::Store,
            Class::Uncompiled => R::Uncompiled,
            Class::NotInstalledAfterRecovery => R::NotInstalledAfterRecovery,
            Class::Exhausted => R::Exhausted,
            Class::Red => R::Red,
        }
    }
}

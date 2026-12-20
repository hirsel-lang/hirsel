use crate::finite;
use crate::operator::Class;
use std::path::PathBuf;

pub mod bounds;
pub mod bucket;
#[cfg(test)]
pub mod config;
pub mod context;
pub(crate) mod control_bucket;
pub mod pitr;
pub mod pitr_decision;
pub mod receipt;
pub mod store_process;
pub mod test_root;

type Error = Box<dyn std::error::Error>;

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

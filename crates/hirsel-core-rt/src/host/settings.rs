use crate::data_decode::{
    boundary::{self, Call, Component, Failure, Refused, Workspace},
    native::{COMPONENT, Entry, Native},
    witness::Witness,
};
use hirsel_core_layout::{map_hash::PreparedKey, map_index};
use hirsel_data::{ErrorKind, ReadFault, Report, validate};

#[repr(transparent)]
struct Settings(Entry);

#[cfg(target_vendor = "apple")]
core::arch::global_asm!(".private_extern ___hirsel_settings_install");
#[cfg(not(target_vendor = "apple"))]
core::arch::global_asm!(".hidden __hirsel_settings_install");

#[unsafe(export_name = "__hirsel_settings_install")]
extern "C" fn install(settings: &'static Settings) {
    validate::install(settings);
}

fn invalid() -> ReadFault {
    ReadFault::resource(ErrorKind::Invalid("compiler witness"))
}

impl validate::Engine for Settings {
    fn validate(&self, document: validate::Document<'_>) -> Result<Option<Report>, ReadFault> {
        let witness = Witness::open(document.witness).map_err(|_| invalid())?;
        let execute = witness.bind(COMPONENT).map_err(|_| invalid())?;
        let mut native = Native {
            digest: COMPONENT,
            entry: self.0,
        };
        let call = Call {
            witness,
            input: document.input,
            limits: document.limits,
            key: PreparedKey::new(&map_index::derive(&[0; 16]).2),
            execute,
            workspace: &mut Workspace::for_limits(&document.limits),
        };
        // SAFETY: startup owns the document until this synchronous, non-suspending
        // call returns. It needs a guarded stack even before the first task.
        let product = unsafe {
            hirsel_rt_kernel::tasks::on_host_stack(
                true,
                #[cfg(feature = "prof")]
                0,
                || native.run(call, &mut |_| Ok(())),
            )
        };
        let image = product.result.map_err(|failure| match failure {
            Failure::Refused(Refused::Capacity {
                requested,
                available,
            }) => ReadFault::resource(ErrorKind::Capacity {
                requested,
                available,
            }),
            Failure::Refused(Refused::HostMemory | Refused::Stack) => {
                ReadFault::resource(ErrorKind::HostMemory)
            }
            Failure::Witness | Failure::Fault => invalid(),
        })?;
        boundary::check(&image, witness.slot).map_err(|_| invalid())?;
        document.report(&image)
    }
}

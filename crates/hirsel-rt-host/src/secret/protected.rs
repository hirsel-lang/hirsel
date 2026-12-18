use super::*;

/// # Safety
/// The running task pins its context and host files through admission.
pub unsafe fn untaped(context: *mut Context) -> Result<(), Outcome> {
    unsafe { hirsel_rt_kernel::process::deny_describe_capability(context) };
    #[cfg(feature = "record")]
    {
        let active = if hirsel_rt_kernel::tasks::current_group().is_some() {
            crate::recording::active()
        } else {
            unsafe { (*host_file::files(context)).secret_mac_tape.is_some() }
        };
        if active {
            return Err(key::key_error(key::KEY_DENIED));
        }
    }
    Ok(())
}

/// The result policy is fixed before admission. Only a successful delivery
/// transfers its charge to the designation. All other exits refund both parts.
pub(super) struct SealedResult {
    policy: SecretPolicy,
    retained: Charge,
    working: Charge,
}

impl SealedResult {
    pub(super) unsafe fn admit(
        context: *mut Context,
        policy: SecretPolicy,
        (len, steps, working): (u64, u64, u64),
        site: u64,
    ) -> Result<Self, Outcome> {
        let retained = SecretGrant::logical_size(policy.pattern_bytes(), len).ok_or(INVALID)?;
        let total_size = retained.checked_add(working).ok_or(INVALID)?;
        if steps != 0 && !unsafe { hirsel_rt_kernel::steps::take_charge(context, steps, site) } {
            return Err(Outcome::CANCELLED);
        }
        let payer = unsafe { (*context).current.payer() };
        let mut total = admit_size(payer, Some(total_size))?;
        let working = total.partition(working);
        Ok(Self {
            policy,
            retained: total,
            working,
        })
    }

    #[cfg(feature = "record")]
    pub(super) fn policy(&self) -> &SecretPolicy {
        &self.policy
    }

    pub(super) unsafe fn commit(
        self,
        context: *mut Context,
        bytes: Option<Arc<SecretBytes>>,
        origin: Origin,
    ) -> Outcome {
        drop(self.working);
        unsafe { store_sealed(context, self.policy, bytes, self.retained, Some(origin)) }
    }
}

mod evidence;
mod frame;
pub use frame::{Entry, hirsel_core_protected_invoke};
#[cfg(feature = "unit-check")]
pub use frame::{invoke_fixture, observed};

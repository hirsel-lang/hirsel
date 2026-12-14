//! Ecosystem Decision 7's reusable ordinary agreement key. The key registers
//! its ticket before its public key is disclosed. Each borrowed agreement
//! checks retirement at its completion, and the key's drop ends the ticket.
//! The key is a media handle, so a Unit transfer moves it and a queued discard
//! or teardown drops it through `hirsel_core_media_drop`. No recording or
//! replay covers it yet, so both refuse it before issue.
#[cfg(feature = "record")]
use super::Resource;
use super::{
    Payment, hold, loan,
    schedule::{admit, track_as},
};
use crate::secret::{
    Made, Origin,
    key::{KEY_DENIED, KEY_INVALID, key_capacity, key_error},
    key_share::release_entries,
    store_sealed,
};
use hirsel_core_net::{
    SecretGrant, SecretPolicy,
    agreement_registry::{KeyTicket, RegistryVerdict},
    key_agreement::{AGREEMENT_KEY_CHARGE, AgreementKey, Group},
    secret_aead::SecretBytes,
};
use hirsel_rt_kernel::{
    Context,
    cause::{self, Cause},
    causes,
    funding::charge::Charge,
    provider::{Buffer, Outcome},
};
use std::sync::Arc;
use zeroize::Zeroizing;

/// The registry charge of one ordinary agreement, as `secret.agree` pays it.
const REGISTRY_CHARGE: u64 = 48;

/// Fields drop in order: the scalar is erased, then the ticket's end releases
/// the entries no earlier key still needs, then the key's own charge.
pub struct Key {
    key: AgreementKey,
    ticket: Option<KeyTicket<Payment>>,
    _charge: Payment,
}

impl Drop for Key {
    fn drop(&mut self) {
        if let Some(ticket) = self.ticket.take() {
            release_entries(|| ticket.retire());
        }
    }
}

impl Key {
    #[expect(clippy::unwrap_used, reason = "only Drop takes the ticket")]
    fn ticket(&self) -> &KeyTicket<Payment> {
        self.ticket.as_ref().unwrap()
    }
}

/// No snapshot writes a reusable key, so a crossing to or from a recorded
/// Unit refuses it before the handle is resolved.
#[cfg(feature = "record")]
impl Resource for Key {
    const TAG: u8 = 15;
}

// The charge covers the object the handle owns and its registry ordinal.
const _: () = assert!(
    super::slot_bytes::<Key>() + size_of::<u64>() <= AGREEMENT_KEY_CHARGE as usize,
    "AGREEMENT_KEY_CHARGE no longer covers a reusable key"
);

/// A reusable key has no recorded form, so a recording or replay
/// refuses each of its operations before issue.
fn recorded() -> bool {
    #[cfg(feature = "record")]
    return hirsel_rt_kernel::tasks::running::current_group().is_some();
    #[cfg(not(feature = "record"))]
    false
}

/// `secret.agreement_key`. Generates a reusable X25519 (`group` 0) or P-256
/// (1) key from `random` and appends its public key to `public`'s spare. Every
/// refusal comes before a draw, a charge or a write.
///
/// # Safety
/// Context is running and public lends its pinned spare exclusively.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_secret_agreement_key(
    context: *mut Context,
    random: u64,
    group: u64,
    public: *mut Buffer,
    site: u64,
) -> Outcome {
    // SAFETY: forwarded from the checked call.
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        if recorded() {
            return key_error(KEY_DENIED);
        }
        let Some(group) = Group::from_case(group) else {
            return crate::provider::bounds(context, site);
        };
        let spare = (*public).capacity - (*public).len;
        if spare < group.public_len() {
            return key_capacity(group.public_len(), spare);
        }
        let payer = (*context).current.payer();
        if let Err(refused) = payer.admit(Some(AGREEMENT_KEY_CHARGE)) {
            return key_capacity(AGREEMENT_KEY_CHARGE as usize, refused.available as usize);
        }
        let grants = (*crate::host_file::files(context)).registry.run_grants();
        let state = super::run_state(grants);
        let charge = state
            .charges
            .track(Charge::new(payer, AGREEMENT_KEY_CHARGE), super::KEY_OBJECT);
        let provider = &*crate::entry::hirsel_core_capability_provider(context, random);
        let mut point = [0; 65];
        let point = &mut point[..group.public_len()];
        let key = if hirsel_rt_kernel::cell::owns(provider) {
            let drawn = AgreementKey::from_draws(
                group,
                |draw| {
                    let handle = crate::entry::hirsel_core_capability_handle(context, random);
                    crate::port::fill_virtual(provider, handle, draw)
                },
                point,
            );
            match drawn {
                Ok(key) => key,
                Err(()) => {
                    drop(charge);
                    causes::record(&mut *context, Cause::new(cause::BOUNDS, site));
                    return Outcome::CANCELLED;
                }
            }
        } else {
            AgreementKey::host(group, point).unwrap_or_else(|_| {
                hirsel_rt_kernel::run_stop::raise(hirsel_rt_kernel::run_stop::Stop::from_static(
                    b"secret.agreement_key: OS key generation: ring Unspecified",
                ))
            })
        };
        let ticket = state.agreements.new_key().unwrap_or_else(|| {
            hirsel_rt_kernel::run_stop::raise(hirsel_rt_kernel::run_stop::Stop::from_static(
                b"agreement key count overflow",
            ))
        });
        crate::secret::key_share::append(&mut *public, point);
        Outcome {
            value: hold(Key {
                key,
                ticket: Some(ticket),
                _charge: charge,
            }),
            ..Outcome::default()
        }
    }
}

/// `secret.agree_with`: an ordinary agreement that borrows the key, with
/// `secret.agree`'s policy, work, charges and verdicts. The key stays usable
/// on every result. The registry entry is released at completion when no
/// earlier single-use share is outstanding, else when the last such share
/// ends, to its original payer or successor.
///
/// # Safety
/// The running context lends the live key and pins both public operands.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_secret_agree_with(
    context: *mut Context,
    key: u64,
    peer: *const Buffer,
    uses: *const Buffer,
    site: u64,
) -> Outcome {
    // SAFETY: the checked caller lends the key and both operands.
    unsafe { hirsel_rt_kernel::process::deny_describe_capability(context) };
    if recorded() {
        return key_error(KEY_DENIED);
    }
    let held = unsafe { loan::<Key>(key) };
    let (peer, uses) = unsafe { (crate::tls::bytes(&*peer), crate::tls::bytes(&*uses)) };
    let Some(policy) = std::str::from_utf8(uses)
        .ok()
        .and_then(SecretPolicy::agreed)
    else {
        return key_error(KEY_INVALID);
    };
    let group = held.key.group();
    if !unsafe { hirsel_rt_kernel::steps::take_work(context, group.agree_work(), &[0], site) } {
        return Outcome::CANCELLED;
    }
    #[expect(clippy::unwrap_used, reason = "0 + 32 + 39 is far below u64::MAX")]
    let size = SecretGrant::logical_size(0, 32).unwrap();
    let requested = size + REGISTRY_CHARGE;
    let mut charge = match admit(unsafe { &*context }, requested) {
        Ok(charge) => charge,
        Err(available) => return key_capacity(requested as usize, available as usize),
    };
    let registry_charge = track_as(
        unsafe { &*context },
        charge.partition(REGISTRY_CHARGE),
        super::AGREEMENT_ENTRY,
    );
    let Some(shared) = held.key.agree(peer) else {
        registry_charge.refund();
        return key_error(KEY_INVALID);
    };
    let mut registry_charge = Some(registry_charge);
    let mut verdict = None;
    release_entries(|| {
        let (decided, released) = held.ticket().agree(&shared, &mut registry_charge);
        verdict = Some(decided);
        released
    });
    if let Some(unused) = registry_charge {
        unused.refund();
    }
    if verdict != Some(RegistryVerdict::Accepted) {
        return key_error(KEY_DENIED);
    }
    let bytes = Arc::new(SecretBytes::new(Zeroizing::new(shared.to_vec())));
    // As `secret.agree`: a program-drawn key's value is the program's to
    // compute, a host key's never is.
    let origin = held.key.is_host().then(|| Origin::here(Made::Agreed(0)));
    unsafe { store_sealed(context, policy, Some(bytes), charge, origin) }
}

use super::*;
use hirsel_core_net::protected::{Payload, kit};
use hirsel_rt_kernel::provider::cancel_pending;

#[derive(Clone, Copy)]
pub enum Role {
    Access,
    Refresh,
}

struct Binding {
    material: Weak<SecretBytes>,
    policy: SecretPolicy,
}

/// Held only by the live issuing registration. Replacing it retires both roles.
pub struct Published {
    account: u64,
    generation: u64,
    access: Binding,
    refresh: Binding,
}

fn denied() -> Outcome {
    key::key_error(key::KEY_DENIED)
}

/// # Safety
/// The issuing task pins its context and host files.
pub unsafe fn admit(context: *mut Context) -> Result<(), Outcome> {
    unsafe { protected::untaped(context)? };
    if unsafe { cancel_pending(context) } {
        return Err(Outcome::CANCELLED);
    }
    Ok(())
}

/// # Safety
/// The source exclusively owns the authenticated input. Only the issuer's
/// private operation may supply the reviewed right or receive the handle.
pub unsafe fn stage(
    context: *mut Context,
    bytes: Zeroizing<Vec<u8>>,
    right: &str,
) -> Result<u64, Outcome> {
    unsafe { admit(context)? };
    let rights = kit()
        .and_then(|table| table.parse_rights(right))
        .ok_or_else(denied)?;
    if !rights.child_bytes(bytes.len()) {
        return Err(denied());
    }
    let policy = SecretPolicy::Protected(rights);
    let charge = admit_size(
        unsafe { (*context).current.payer() },
        SecretGrant::logical_size(policy.pattern_bytes(), bytes.len() as u64),
    )?;
    let result = unsafe {
        store_sealed(
            context,
            policy,
            Some(Arc::new(SecretBytes::new(bytes))),
            charge,
            Some(Origin::here(Made::Fetched(0))),
        )
    };
    if result.status == 0 && result.error.tag == 0 {
        Ok(result.value)
    } else {
        Err(result)
    }
}

impl Binding {
    fn new(secret: Secret, right: &str) -> Result<Self, Outcome> {
        let bytes = secret.bytes.as_ref().ok_or_else(denied)?;
        if !matches!(secret.origin.made, Made::Derived { opaque: true, .. })
            || secret.seal.is_none()
            || bytes.payload() != Payload::Bytes
            || !matches!(&secret.policy, SecretPolicy::Protected(p) if p.child_bytes(bytes.len()))
            || secret.policy.text() != right
        {
            return Err(denied());
        }
        Ok(Self {
            material: Arc::downgrade(bytes),
            policy: secret.policy,
        })
    }

    fn permits(&self, secret: Secret) -> bool {
        secret.policy == self.policy
            && secret
                .bytes
                .as_ref()
                .is_some_and(|bytes| self.material.as_ptr() == Arc::as_ptr(bytes))
    }
}

impl Published {
    /// # Safety
    /// The issuer holds its registration lock and both live staged children.
    /// The rights come from the reviewed source, never the request. The caller
    /// drops both children on failure and publishes neither until commit.
    pub unsafe fn bind(
        context: *mut Context,
        account: u64,
        generation: u64,
        children: [u64; 2],
        rights: [&str; 2],
    ) -> Result<Self, Outcome> {
        unsafe { admit(context)? };
        if generation == 0 || rights[0] == rights[1] {
            return Err(denied());
        }
        let access = Binding::new(unsafe { resolve(context, children[0]) }, rights[0])?;
        let refresh = Binding::new(unsafe { resolve(context, children[1]) }, rights[1])?;
        if Weak::ptr_eq(&access.material, &refresh.material) {
            return Err(denied());
        }
        unsafe { admit(context)? };
        Ok(Self {
            account,
            generation,
            access,
            refresh,
        })
    }

    /// # Safety
    /// The issuing registration is locked and the handle is live in this run.
    pub unsafe fn permits(
        &self,
        context: *mut Context,
        account: u64,
        generation: u64,
        role: Role,
        handle: u64,
    ) -> bool {
        if self.account != account
            || self.generation != generation
            || unsafe { admit(context) }.is_err()
        {
            return false;
        }
        let binding = match role {
            Role::Access => &self.access,
            Role::Refresh => &self.refresh,
        };
        binding.permits(unsafe { resolve(context, handle) })
    }
}

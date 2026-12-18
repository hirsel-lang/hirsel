use super::*;
use hirsel_core_net::protected::{
    InputGrant, MAX_PROTECTED_OPERANDS, Payload, ProtectedDeny, ValidatedOutput, requested_uses,
    validate_invoke,
};
use key::{KEY_DENIED, KEY_INVALID, key_capacity, key_error};

const SEAL: u64 = 0;
const DRAW: u64 = 3;
const SEAL_PRIVATE: u64 = 4;
const COMBINE: u64 = 5;
const UPDATE: u64 = 6;

const UNTAPED: u64 = 0;
const DERIVED: u64 = 1;

/// First 160 bytes of a fixed, verified component on a little-endian target.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct Entry {
    pub form: u64,
    pub input_count: u64,
    pub witness: u64,
    pub scratch: u64,
    pub result: u64,
    pub steps: u64,
    pub per: u64,
    pub block: u64,
    pub record: u64,
    pub component_length: u64,
    pub entry_offset: u64,
    pub reserved_zero: u64,
    pub contract_id: [u8; 32],
    pub implementation_id: [u8; 32],
}

const _: () = assert!(size_of::<Entry>() == 160 && size_of::<Buffer>() == 24);
type Kernel = unsafe extern "C" fn(*const Buffer) -> u8;
type LoanSlot = Option<Secret>;

impl Entry {
    fn extra_steps(&self, a: usize, b: usize) -> Option<u64> {
        // The call itself pays the first step, including on replay.
        let base = self.steps.checked_sub(1)?;
        match (self.per, self.block) {
            (0, 0) => Some(base),
            (0, _) | (_, 0) => None,
            (per, block) => {
                let n = (a as u64).checked_add(b as u64)?;
                base.checked_add(per.checked_mul(n.div_ceil(block))?)
            }
        }
    }
}

#[cfg(feature = "unit-check")]
thread_local! {
    static COUNTS: std::cell::Cell<[u64; 4]> = const { std::cell::Cell::new([0; 4]) };
}

/// Private loans, entropy draws, commits and frame erasures on this thread.
#[cfg(feature = "unit-check")]
pub fn observed() -> [u64; 4] {
    COUNTS.get()
}

#[inline]
fn observe(_slot: usize) {
    #[cfg(feature = "unit-check")]
    {
        let mut counts = COUNTS.get();
        counts[_slot] += 1;
        COUNTS.set(counts);
    }
}

struct Workspace {
    witness: Zeroizing<Vec<u8>>,
    scratch: Zeroizing<Vec<u8>>,
    result: Zeroizing<Vec<u8>>,
}

impl Drop for Workspace {
    fn drop(&mut self) {
        for bytes in [&mut self.witness, &mut self.scratch, &mut self.result] {
            bytes.as_mut_slice().zeroize();
            #[cfg(feature = "unit-check")]
            assert!(bytes.iter().all(|byte| *byte == 0));
        }
        observe(3);
    }
}

fn view(bytes: &mut [u8]) -> Buffer {
    Buffer {
        data: bytes.as_mut_ptr(),
        len: bytes.len(),
        capacity: bytes.len(),
    }
}

fn blank(len: u64) -> Result<Zeroizing<Vec<u8>>, Outcome> {
    let len = usize::try_from(len).map_err(|_| INVALID)?;
    let mut bytes = Zeroizing::new(Vec::new());
    bytes.try_reserve_exact(len).map_err(|_| INVALID)?;
    bytes.resize(len, 0);
    Ok(bytes)
}

/// A missing guard makes worker_fault::room a no-op. Require a live guard
/// and commit the closed component's budget plus room for the call adapter
/// from this same frame. Nothing may suspend between admission and the kernel.
fn component_room() -> bool {
    use hirsel_core_layout::component::STACK_ROOM;
    use hirsel_rt_kernel::{stack_guard::StackKind, worker_fault};

    worker_fault::current_slot().is_some_and(|slot| {
        let (_, guard_end, _, kind) = slot.bounds();
        kind != StackKind::None && guard_end != 0
    }) && worker_fault::room(STACK_ROOM as usize + worker_fault::RUNTIME_ROOM).is_ok()
}

fn replaying() -> bool {
    #[cfg(feature = "record")]
    return hirsel_rt_kernel::tasks::provider_group().is_some_and(|group| group.replaying());
    #[cfg(not(feature = "record"))]
    false
}

/// # Safety
/// The compiler binds an immutable component verified through the final mapping.
/// Its entry is executable at the verified offset and obeys the Kernel ABI. Live
/// keys and all carrier storage stay pinned for this call. Only the result and
/// scratch views are writable and the kernel cannot retain addresses or suspend.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_protected_invoke(
    context: *mut Context,
    entry: *const Entry,
    keys: *const u64,
    count: u64,
    random: u64,
    a: *const Buffer,
    b: *const Buffer,
    len: u64,
    uses: *const Buffer,
    private_source: *const Buffer,
    out: *mut Buffer,
    site: u64,
) -> Outcome {
    // SAFETY: the verified component starts at the original pointer. The
    // offset is checked in invoke before this closure can run.
    unsafe {
        invoke(
            context,
            entry,
            keys,
            count,
            random,
            [a, b],
            len,
            uses,
            private_source,
            out,
            site,
            |ptr| evidence::receipts().is_some_and(|table| evidence::matches(ptr, table)),
            validate_invoke,
            |views| {
                let code = entry.cast::<u8>().add((*entry).entry_offset as usize);
                let kernel: Kernel = std::mem::transmute(code);
                kernel(views.as_ptr())
            },
        )
        .unwrap_or_else(|e| e)
    }
}

/// Synthetic contracts and bodies for the runtime's Rust tests only.
/// # Safety
/// As for the native call, with the supplied test body standing in for
/// component code. The body must not retain any view.
#[cfg(feature = "unit-check")]
#[allow(clippy::too_many_arguments)]
pub unsafe fn invoke_fixture(
    inventory: &hirsel_core_net::protected::Inventory,
    receipts: &str,
    kernel: impl FnOnce(&[Buffer]) -> u8,
    context: *mut Context,
    entry: *const Entry,
    keys: &[u64],
    random: u64,
    a: *const Buffer,
    b: *const Buffer,
    len: u64,
    uses: *const Buffer,
    private_source: *const Buffer,
    out: *mut Buffer,
    site: u64,
) -> Outcome {
    unsafe {
        invoke(
            context,
            entry,
            keys.as_ptr(),
            keys.len() as u64,
            random,
            [a, b],
            len,
            uses,
            private_source,
            out,
            site,
            |ptr| {
                evidence::parse(inventory, receipts)
                    .is_some_and(|table| evidence::matches(ptr, &table))
            },
            |id, inputs, mask, n, private| inventory.validate_invoke(id, inputs, mask, n, private),
            kernel,
        )
        .unwrap_or_else(|e| e)
    }
}

fn exclusive(entry: &mut super::super::Entry, original: &Secret) -> bool {
    entry.holders == Some(1)
        && entry.secret.seal.is_some()
        && !entry.unwrap_cached
        && entry.secret.policy == original.policy
        && entry
            .secret
            .bytes
            .as_ref()
            .zip(original.bytes.as_ref())
            .is_some_and(|(current, pinned)| {
                Arc::ptr_eq(current, pinned)
                    && Arc::strong_count(current) == 2
                    && Arc::weak_count(current) == 0
            })
}

fn grant(input: &Secret) -> InputGrant<'_> {
    InputGrant {
        policy: &input.policy,
        payload: input.bytes.as_ref().map_or(Payload::Bytes, |b| b.payload()),
        source_len: input.bytes.as_ref().map_or(0, |bytes| bytes.len()),
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn invoke(
    context: *mut Context,
    entry: *const Entry,
    keys: *const u64,
    count: u64,
    random: u64,
    public: [*const Buffer; 2],
    len: u64,
    uses: *const Buffer,
    private_source: *const Buffer,
    out: *mut Buffer,
    site: u64,
    verified: impl FnOnce(*const Entry) -> bool,
    validate: impl FnOnce(
        &[u8; 32],
        &[InputGrant<'_>],
        u64,
        usize,
        bool,
    ) -> Result<ValidatedOutput, ProtectedDeny>,
    kernel: impl FnOnce(&[Buffer]) -> u8,
) -> Result<Outcome, Outcome> {
    // SAFETY: all pointers are bound by the caller through synchronous delivery.
    unsafe {
        let denied = key_error(KEY_DENIED);
        let base_ptr = entry;
        let entry = entry.as_ref().ok_or(denied)?;
        if entry.record == UNTAPED {
            untaped(context)?;
        } else {
            hirsel_rt_kernel::process::deny_describe_capability(context);
        }
        if entry.component_length > evidence::MAX_COMPONENT
            || entry.entry_offset < size_of::<Entry>() as u64
            || entry.entry_offset >= entry.component_length
            || entry.reserved_zero != 0
            || count > MAX_PROTECTED_OPERANDS as u64
            || count != entry.input_count
            || (count != 0 && keys.is_null())
            || !verified(base_ptr)
        {
            return Err(denied);
        }
        let invalid = if entry.form == SEAL {
            INVALID
        } else {
            key_error(KEY_INVALID)
        };
        let private = entry.form == SEAL_PRIVATE;
        let draw = entry.form == DRAW;
        let sealed = entry.form == SEAL;
        let combined = entry.form == COMBINE;
        let update = entry.form == UPDATE;
        let replay = entry.record == DERIVED && replaying();
        let result_len = if sealed { len } else { entry.result };
        let count = count as usize;
        if (private || draw) != (count == 0)
            || private != !private_source.is_null()
            || (private || sealed) != out.is_null()
            || sealed != !uses.is_null()
            || (!sealed && len != 0)
            || (entry.witness == 0 && random != 0)
            || public.iter().any(|p| p.is_null() != (count == 0))
            || (private && (*private_source).len as u64 != result_len)
            || [entry.witness, entry.scratch, result_len]
                .iter()
                .any(|&n| n > isize::MAX as u64)
        {
            return Err(invalid);
        }
        let mask = if sealed {
            requested_uses(crate::tls::bytes(&*uses)).map_err(|_| invalid)?
        } else {
            0
        };
        // Clone custody references only. No private buffer or loan is formed
        // while any other operand or the requested output remains unchecked.
        let mut slots: [LoanSlot; MAX_PROTECTED_OPERANDS] =
            [const { None }; MAX_PROTECTED_OPERANDS];
        for (i, slot) in slots[..count].iter_mut().enumerate() {
            let input = resolve(context, *keys.add(i));
            if !replay && input.bytes.is_none() {
                return Err(denied);
            }
            *slot = Some(input);
        }
        let mut parents = slots[..count].iter().flatten();
        let grants;
        let inputs = if let Some(first) = parents.next() {
            grants = {
                let mut g = [grant(first); MAX_PROTECTED_OPERANDS];
                for (slot, parent) in g[1..].iter_mut().zip(parents) {
                    *slot = grant(parent);
                }
                g
            };
            &grants[..count]
        } else {
            &[]
        };
        let checked = validate(
            &entry.contract_id,
            inputs,
            mask,
            result_len as usize,
            private,
        )
        .map_err(|why| match why {
            ProtectedDeny::Denied => denied,
            ProtectedDeny::Invalid => invalid,
        })?;
        if (entry.form, entry.witness, entry.result, entry.record)
            != (
                checked.form,
                checked.witness,
                checked.result,
                checked.record,
            )
        {
            return Err(denied);
        }
        let public_len = checked.public_len;
        let private_len = result_len.checked_sub(public_len).ok_or(invalid)?;
        let target = if update {
            let handle = *keys;
            if handle & DYNAMIC_GRANT == 0 {
                return Err(denied);
            }
            let run = (*host_file::files(context)).registry.run_grants();
            let mut secrets = run
                .secrets()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let current = secrets.try_entry(handle).map_err(|_| denied)?;
            if !exclusive(current, slots[0].as_ref().ok_or(denied)?) {
                return Err(denied);
            }
            Some((handle, current.designation))
        } else {
            None
        };
        if public_len != 0 || draw {
            let output = out.as_ref().ok_or(invalid)?;
            let spare = output.capacity.checked_sub(output.len).ok_or(invalid)?;
            if draw && (output.len != 0 || spare as u64 != result_len) {
                return Err(invalid);
            }
            let required = if draw { result_len } else { public_len };
            if required > spare as u64 {
                return Err(key_capacity(required as usize, spare));
            }
            if output.data.is_null() {
                return Err(invalid);
            }
        }
        if entry.witness != 0
            && !crate::os::is_os_provider(&*crate::entry::hirsel_core_capability_provider(
                context, random,
            ))
        {
            return Err(denied);
        }
        let empty = crate::net::empty_buffer();
        let [a, b] = public.map(|p| p.as_ref().copied().unwrap_or(empty));
        let steps = entry.extra_steps(a.len, b.len).ok_or(invalid)?;
        let working = entry
            .scratch
            .checked_add(entry.witness)
            .and_then(|n| n.checked_add(if combined { result_len } else { 0 }))
            .ok_or(invalid)?;
        if !replay && !component_room() {
            return Err(denied);
        }
        let mut temporary = None;
        let seal = if let Some(policy) = checked.policy {
            let working = if entry.record == UNTAPED { working } else { 0 };
            Some(
                SealedResult::admit(context, policy, (private_len, steps, working), site).map_err(
                    |e| {
                        if (private || combined) && e.error.tag == 2 {
                            key_capacity(e.value as usize, e.written as usize)
                        } else {
                            e
                        }
                    },
                )?,
            )
        } else {
            let total = working.checked_add(result_len).ok_or(invalid)?;
            if steps != 0 && !hirsel_rt_kernel::steps::take_many(context, steps, site) {
                return Err(Outcome::CANCELLED);
            }
            if !draw {
                temporary = Some(
                    admit_size((*context).current.payer(), Some(total))
                        .map_err(|e| key_capacity(e.value as usize, e.written as usize))?,
                );
            }
            None
        };
        if hirsel_rt_kernel::tasks::check_cancel(context, site) != 0 {
            return Err(Outcome::CANCELLED);
        }
        let mut child = if combined {
            blank(private_len)?
        } else {
            Zeroizing::new(Vec::new())
        };
        let mut workspace = Workspace {
            witness: blank(if replay { 0 } else { entry.witness })?,
            scratch: blank(if replay { 0 } else { entry.scratch })?,
            result: blank(if replay { 0 } else { result_len })?,
        };
        if !replay {
            if !workspace.witness.is_empty() {
                observe(1);
                if let Err(failure) =
                    hirsel_core_net::hse1::fill_host_random(&mut workspace.witness)
                {
                    // Provider stops can leave Rust without unwinding.
                    drop(workspace);
                    drop(temporary);
                    drop(seal);
                    drop(slots);
                    return Err(key::key_failure(failure));
                }
            }
            let mut views = [empty; MAX_PROTECTED_OPERANDS + 5];
            let base = count.max(1);
            views[base..base + 5].copy_from_slice(&[
                view(&mut workspace.witness),
                a,
                b,
                view(&mut workspace.scratch),
                view(&mut workspace.result),
            ]);
            if private {
                observe(0);
                views[0] = Buffer {
                    capacity: 0,
                    ..*private_source
                };
            }
            for (slot, parent) in views.iter_mut().zip(slots.iter().flatten()) {
                let bytes = parent.bytes.as_ref().ok_or(denied)?;
                observe(0);
                *slot = Buffer {
                    data: bytes.as_ptr().cast_mut(),
                    len: bytes.len(),
                    capacity: 0,
                };
            }
            let status = kernel(&views[..base + 5]);
            for header in &mut views {
                std::ptr::write_volatile(header, empty);
            }
            if status != 0 || hirsel_rt_kernel::tasks::check_cancel(context, site) != 0 {
                return Err(Outcome::CANCELLED);
            }
        }
        let outcome = if let Some((handle, designation)) = target {
            let (replacement, public) = workspace.result.split_at(private_len as usize);
            let run = (*host_file::files(context)).registry.run_grants();
            let mut secrets = run
                .secrets()
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let current = secrets.try_entry(handle).map_err(|_| denied)?;
            let original = slots[0].take().ok_or(denied)?;
            if current.designation != designation || !exclusive(current, &original) {
                return Err(denied);
            }
            drop(original);
            let bytes = current
                .secret
                .bytes
                .as_mut()
                .and_then(Arc::get_mut)
                .ok_or(denied)?;
            if bytes.len() != replacement.len() || bytes.payload() != checked.payload {
                return Err(denied);
            }
            bytes.replace_contents(replacement);
            sign_generation::append_public(&mut *out, public);
            Outcome {
                value: public_len,
                ..Outcome::default()
            }
        } else if combined {
            let (private, public) = workspace.result.split_at(private_len as usize);
            child.copy_from_slice(private);
            let bytes = Arc::new(SecretBytes::with_payload(child, checked.payload));
            let origin = Origin::here(Made::Derived {
                ordinal: 0,
                opaque: slots.iter().flatten().any(|s| s.origin.opaque()),
            });
            let result = seal.ok_or(denied)?;
            let outcome = store_sealed(
                context,
                result.policy,
                Some(bytes),
                result.retained,
                Some(origin),
            );
            if outcome.status == 0 && outcome.error.tag == 0 {
                sign_generation::append_public(&mut *out, public);
            }
            drop(workspace);
            drop(result.working);
            outcome
        } else if let Some(result) = seal {
            // The one successful result buffer changes custody. Erase every
            // temporary before the provider may deliver or suspend.
            let bytes = (!replay).then(|| std::mem::take(&mut workspace.result));
            drop(workspace);
            let bytes = bytes.map(|value| Arc::new(SecretBytes::new(value)));
            if entry.record == DERIVED {
                kdf::deliver(
                    context,
                    slots[0].as_ref().ok_or(denied)?,
                    kdf::Delivery::Staged(result_len),
                    crate::tls::bytes(&a),
                    crate::tls::bytes(&b),
                    result,
                    bytes,
                    site,
                )
            } else {
                let origin = if private {
                    let (stream, ordinal) = next_in_unit(false);
                    Origin {
                        stream,
                        made: Made::KemShared(ordinal),
                    }
                } else {
                    Origin::here(Made::Derived {
                        ordinal: 0,
                        opaque: slots.iter().flatten().any(|s| s.origin.opaque()),
                    })
                };
                result.commit(context, bytes, origin)
            }
        } else {
            sign_generation::append_public(&mut *out, &workspace.result);
            Outcome {
                value: result_len,
                ..Outcome::default()
            }
        };
        if outcome.status == 0 && outcome.error.tag == 0 {
            observe(2);
        }
        Ok(outcome)
    }
}

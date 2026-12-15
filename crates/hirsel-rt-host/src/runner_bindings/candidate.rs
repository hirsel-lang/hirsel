//! Development issuers live in the resident task domain. Only their control
//! channel crosses to the host. In particular, Latest is not thread-safe.
use super::{ContentHash, Context, c_void, no_entry};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicU8, Ordering},
};
use std::time::Instant;

/// A single admitted supplier, including its reservation and code pins.
///
/// # Safety
/// The supplier is bound to the admitted image, closed handoff type and
/// fresh-open inputs. It must not lend guest pointers across task domains.
/// Revocation can race take or pause and must win even during construction.
pub unsafe trait Supplier: Send + Sync {
    /// Enter the checked constructor, transferring the bound activation with
    /// its own Latest[bool] reader. Keep the writer and workers in that domain.
    /// # Safety
    /// The caller lends this image's live table, resident context and
    /// uninitialized output of the admitted handoff type, exactly once.
    unsafe fn take(&self, ctx: *mut Context, out: *mut c_void, table: *mut u8, handle: u64) -> u8;

    /// Fence new issuance and settle workers and delegated effects by the deadline.
    fn pause(&self, deadline: Instant) -> bool;
    fn resume(&self);
    /// Irreversibly fence issued resources, signal publication of false and
    /// close the issuer. This must not wait on a worker or the cut lock.
    fn revoke(&self);
    /// Wait for invalidation and worker and delegated effect retirement.
    /// Release only this supplier's reservations, including on a failed take.
    fn join(&self);
}

const PRIVATE: u8 = 0;
const TAKING: u8 = 1;
const ARMED: u8 = 2;
const LIVE: u8 = 3;
const PAUSED: u8 = 4;
const REVOKED: u8 = 5;

/// Shared with the checked registration, which may outlive its authority.
pub struct Scope {
    supplier: Box<dyn Supplier>,
    state: AtomicU8,
    handle: OnceLock<u64>,
    revoked: std::sync::Once,
    digest: ContentHash,
    output: ContentHash,
}

impl Scope {
    pub fn belongs_to(&self, digest: ContentHash) -> bool {
        self.digest == digest
    }

    pub fn matches(&self, digest: ContentHash, output: ContentHash) -> bool {
        self.belongs_to(digest) && self.output == output
    }

    pub fn permits(&self, handle: u64) -> bool {
        self.handle.get() == Some(&handle) && self.state.load(Ordering::Acquire) == LIVE
    }

    /// # Safety
    /// Called only from the matching staged registration's single take, with
    /// the arguments required by Supplier::take. A stopped guest stack must
    /// never strand a lock or strong reference.
    pub unsafe fn take(
        &self,
        ctx: *mut Context,
        out: *mut c_void,
        table: *mut u8,
        handle: u64,
    ) -> u8 {
        if self.handle.get() != Some(&handle)
            || self
                .state
                .compare_exchange(PRIVATE, TAKING, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return unsafe { no_entry(ctx) };
        }
        let status = unsafe { self.supplier.take(ctx, out, table, handle) };
        if status == 0 {
            let _ = self
                .state
                .compare_exchange(TAKING, ARMED, Ordering::AcqRel, Ordering::Acquire);
        }
        status
    }

    pub fn revoke(&self) {
        self.revoked.call_once(|| {
            self.state.store(REVOKED, Ordering::Release);
            self.supplier.revoke();
        });
    }
}

/// The host's unique retirement obligation. The registration can keep its
/// dispatch fence after the host has joined the issuer.
pub struct Owner(Arc<Scope>);

impl Owner {
    pub fn new(supplier: Box<dyn Supplier>, digest: ContentHash, output: ContentHash) -> Self {
        Self(Arc::new(Scope {
            supplier,
            state: AtomicU8::new(PRIVATE),
            handle: OnceLock::new(),
            revoked: std::sync::Once::new(),
            digest,
            output,
        }))
    }

    pub fn scope(&self) -> &Arc<Scope> {
        &self.0
    }

    pub fn bind(&self, handle: u64) -> bool {
        handle != 0 && self.0.handle.set(handle).is_ok()
    }

    pub fn ready(&self, handle: u64) -> bool {
        self.0.handle.get() == Some(&handle) && self.0.state.load(Ordering::Acquire) == PRIVATE
    }

    pub fn open(&self, handle: u64) -> bool {
        self.bind(handle) && self.transition(PRIVATE, LIVE)
    }

    pub fn armed(&self, handle: u64) -> bool {
        self.0.handle.get() == Some(&handle) && self.0.state.load(Ordering::Acquire) == ARMED
    }

    pub fn publish(&self) -> bool {
        self.transition(ARMED, LIVE)
    }

    fn transition(&self, old: u8, next: u8) -> bool {
        self.0
            .state
            .compare_exchange(old, next, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
    }

    pub fn pause(&self, deadline: Instant) -> bool {
        self.transition(LIVE, PAUSED) && self.0.supplier.pause(deadline)
    }

    pub fn paused(&self) -> bool {
        self.0.state.load(Ordering::Acquire) == PAUSED
    }

    pub fn resume(&self) {
        if self.transition(PAUSED, LIVE) {
            self.0.supplier.resume();
        }
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        self.0.revoke();
        self.0.supplier.join();
    }
}

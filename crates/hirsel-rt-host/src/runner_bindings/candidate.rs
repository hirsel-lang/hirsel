//! Development issuers live in the resident task domain. Only their control
//! channel crosses to the host. In particular, Latest is not thread-safe.
use super::{ContentHash, Context, Execution, c_void, no_entry};
use std::sync::{
    Arc, OnceLock, Weak,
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
    /// Coalesce the signal if the bounded control channel is full. Never wait.
    fn resume(&self);
    /// Irreversibly fence issued resources, signal publication of false and
    /// close the issuer. This must not wait on a worker or the cut lock.
    fn revoke(&self);
    /// Wait for invalidation and worker and delegated effect retirement.
    /// Keep code and its reservation until the supplier drops after the last
    /// registration user. This wait only runs outside the publication lock.
    fn join(&self);
}

const PRIVATE: u8 = 0;
const TAKING: u8 = 1;
const ARMED: u8 = 2;
const LIVE: u8 = 3;
const PAUSED: u8 = 4;
const REVOKED: u8 = 5;
const FRESH: u8 = 6;
const REGISTERING: u8 = 7;
const STAGED: u8 = 8;

struct Target {
    execution: Weak<Execution>,
    predecessor: u64,
    version: u64,
    n_place: u64,
    image: Arc<dyn Send + Sync>,
}

/// Shared with the checked registration, which may outlive its authority.
pub struct Scope {
    target: Option<Target>,
    supplier: Box<dyn Supplier>,
    state: AtomicU8,
    handle: OnceLock<u64>,
    attached: std::sync::atomic::AtomicBool,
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

    pub fn begin_registration(
        &self,
        execution: &Arc<Execution>,
        version: u64,
        n_place: u64,
        image: &Arc<impl Send + Sync + 'static>,
    ) -> bool {
        let Some(target) = &self.target else {
            return false;
        };
        target.execution.ptr_eq(&Arc::downgrade(execution))
            && target.version == version
            && target.n_place == n_place
            && Arc::ptr_eq(&target.image, &(image.clone() as Arc<dyn Send + Sync>))
            && super::leases::candidate_predecessor(execution, self.output)
                == Some(target.predecessor)
            && self
                .state
                .compare_exchange(FRESH, REGISTERING, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }

    pub(super) fn registered(
        &self,
        execution: &Arc<Execution>,
        predecessor: u64,
        handle: u64,
    ) -> bool {
        self.target.as_ref().is_some_and(|target| {
            target.execution.ptr_eq(&Arc::downgrade(execution)) && target.predecessor == predecessor
        }) && self.handle.set(handle).is_ok()
            && self
                .state
                .compare_exchange(REGISTERING, STAGED, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
    }

    pub(super) fn armed(&self, handle: u64) -> bool {
        self.handle.get() == Some(&handle) && self.state.load(Ordering::Acquire) == ARMED
    }

    pub(super) fn attach(&self) -> bool {
        !self.attached.swap(true, Ordering::AcqRel)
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
        if self.state.swap(REVOKED, Ordering::AcqRel) != REVOKED {
            self.revoked.call_once(|| self.supplier.revoke());
        }
    }
}

/// The host's unique retirement obligation. The registration can keep its
/// dispatch fence after the host has joined the issuer.
pub struct Owner(Arc<Scope>);

impl Owner {
    pub fn new(supplier: Box<dyn Supplier>, digest: ContentHash, output: ContentHash) -> Self {
        Self(Arc::new(Scope {
            target: None,
            supplier,
            state: AtomicU8::new(PRIVATE),
            handle: OnceLock::new(),
            attached: false.into(),
            revoked: std::sync::Once::new(),
            digest,
            output,
        }))
    }

    /// # Safety
    /// The caller verified the supplier's exact private constructor and input
    /// types against this pinned directory before any candidate code runs.
    pub unsafe fn for_candidate(
        mut self,
        execution: &Arc<Execution>,
        version: u64,
        n_place: u64,
        image: Arc<dyn Send + Sync>,
    ) -> Option<Self> {
        let scope = Arc::get_mut(&mut self.0)?;
        if scope.target.is_some()
            || scope.handle.get().is_some()
            || *scope.state.get_mut() != PRIVATE
        {
            return None;
        }
        *scope.state.get_mut() = FRESH;
        scope.target = Some(Target {
            execution: Arc::downgrade(execution),
            predecessor: super::leases::candidate_predecessor(execution, scope.output)?,
            version,
            n_place,
            image,
        });
        Some(self)
    }

    pub fn scope(&self) -> &Arc<Scope> {
        &self.0
    }

    pub fn bind(&self, handle: u64) -> bool {
        if self.0.target.is_some() {
            return self.0.handle.get() == Some(&handle) && self.transition(STAGED, PRIVATE);
        }
        handle != 0 && self.0.handle.set(handle).is_ok()
    }

    pub fn ready(&self, handle: u64) -> bool {
        self.0.handle.get() == Some(&handle) && self.0.state.load(Ordering::Acquire) == PRIVATE
    }

    pub fn open(&self, handle: u64) -> bool {
        self.0.target.is_none() && self.bind(handle) && self.transition(PRIVATE, LIVE)
    }

    pub fn armed(&self, handle: u64) -> bool {
        self.0.armed(handle)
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
        self.0.revoked.wait();
        self.0.supplier.join();
    }
}

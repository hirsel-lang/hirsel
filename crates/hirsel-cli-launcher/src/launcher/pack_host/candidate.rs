use super::{Child, ContentHash, Error, LaunchPlan, Unstaged};
use hirsel_rt_host::runner_bindings::candidate::{Owner, Scope};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Request {
    pub child: Child,
    pub predecessor: u64,
    pub digest: ContentHash,
    pub revision: u64,
}

pub(super) struct Admission {
    pub request: Request,
    pub owner: Owner,
    pub wire: bool,
    pub http: bool,
    pub trigger: bool,
    pub bind: bool,
    pub claim: bool,
    pub member: bool,
}

/// Only the admitted startup projection may supply this binding. It must
/// authorize the exact plan under the same policy as open and reserve the
/// supplier's resources before returning. A removal also needs a supplier.
pub(super) trait Source: Send {
    fn authorize(&self, request: &Request, plan: &LaunchPlan) -> Result<Admission, Unstaged>;
    /// Read the current policy under the cut lock, without callbacks or waits.
    fn revision(&self) -> u64;
    fn authorized(&self, request: &Request) -> bool;
}

pub(super) struct Binding {
    pub current: Owner,
    pub source: Box<dyn Source>,
}

pub(super) type Open = dyn Fn(&Child, ContentHash, &LaunchPlan, Control) -> Option<Binding> + Send;

#[derive(Default)]
struct Policy {
    closed: bool,
    current: Weak<Scope>,
    pending: Weak<Scope>,
}

#[derive(Clone, Default)]
pub(super) struct Control(Arc<Mutex<Policy>>);

impl Control {
    pub fn revoke(&self) {
        let mut policy = self.0.lock().unwrap();
        policy.closed = true;
        for scope in [&policy.current, &policy.pending]
            .into_iter()
            .filter_map(Weak::upgrade)
        {
            scope.revoke();
        }
    }
}

pub(super) struct Resident {
    pub control: Control,
    binding: Option<Binding>,
}

fn denied() -> Unstaged {
    Unstaged::Failed("the candidate has no authorized supplier for this generation".into())
}

pub(super) struct Lease {
    request: Request,
    handle: u64,
    owner: Owner,
}

impl Resident {
    pub fn open(
        child: &Child,
        image: ContentHash,
        plan: &LaunchPlan,
        handle: Option<u64>,
        open: Option<&Open>,
        attach: impl FnOnce(Arc<Scope>) -> bool,
    ) -> Self {
        let control = Control::default();
        let binding = handle.and_then(|id| {
            let binding = open?(child, image, plan, control.clone())?;
            let mut policy = control.0.lock().unwrap();
            if policy.closed
                || !binding.current.scope().belongs_to(image)
                || !binding.current.open(id)
                || !attach(binding.current.scope().clone())
            {
                return None;
            }
            policy.current = Arc::downgrade(binding.current.scope());
            Some(binding)
        });
        Self { control, binding }
    }

    pub fn authorize(
        &self,
        child: &Child,
        predecessor: u64,
        digest: ContentHash,
        plan: &LaunchPlan,
    ) -> Result<Admission, Unstaged> {
        let binding = self.binding.as_ref().ok_or_else(denied)?;
        let revision = {
            let policy = self.control.0.lock().unwrap();
            if policy.closed
                || policy.pending.upgrade().is_some()
                || plan.process_parameter().is_some()
                || plan.process_socket().is_some()
            {
                return Err(denied());
            }
            binding.source.revision()
        };
        let request = Request {
            child: child.clone(),
            predecessor,
            digest,
            revision,
        };
        let admission = binding.source.authorize(&request, plan)?;
        if admission.request != request
            || !admission.owner.scope().belongs_to(request.digest)
            || !admission.wire
            || !admission.http
            || !admission.trigger
            || !admission.bind
            || !admission.claim
            || !admission.member
        {
            return Err(denied());
        }
        Ok(admission)
    }

    pub fn stage(
        &self,
        admission: Admission,
        handle: u64,
        deadline: Instant,
    ) -> Result<Lease, Unstaged> {
        let binding = self.binding.as_ref().ok_or_else(denied)?;
        let current = &binding.current;
        let Admission { request, owner, .. } = admission;
        {
            let mut policy = self.control.0.lock().unwrap();
            if policy.closed
                || request.revision != binding.source.revision()
                || policy.pending.upgrade().is_some()
                || !owner.bind(handle)
            {
                return Err(denied());
            }
            policy.pending = Arc::downgrade(owner.scope());
        }
        // Never hold the cut lock while settling delegated work.
        let settled = current.pause(deadline);
        let policy = self.control.0.lock().unwrap();
        if policy.closed
            || !owner.ready(handle)
            || !current.paused()
            || request.revision != binding.source.revision()
            || !binding.source.authorized(&request)
        {
            if !policy.closed {
                current.resume();
            }
            return Err(denied());
        }
        if !settled || Instant::now() >= deadline {
            current.resume();
            return Err(Unstaged::Busy);
        }
        Ok(Lease {
            request,
            handle,
            owner,
        })
    }

    pub fn abandon(&self, lease: Lease) {
        drop(lease);
        let mut policy = self.control.0.lock().unwrap();
        policy.pending = Weak::new();
        if !policy.closed
            && let Some(binding) = &self.binding
        {
            binding.current.resume();
        }
    }

    /// The caller has seen the durable install. Any error leaves both sides
    /// fenced until the installed version is recovered.
    pub fn publish<T>(
        &mut self,
        lease: Lease,
        child: &Child,
        predecessor: u64,
        digest: ContentHash,
        handle: Option<u64>,
        publish: impl FnOnce() -> Result<T, Error>,
    ) -> Result<T, Error> {
        let mut policy = self.control.0.lock().unwrap();
        let result = (|| {
            let binding = self.binding.as_mut().ok_or("missing resident authority")?;
            if policy.closed
                || binding.source.revision() != lease.request.revision
                || lease.request.child != *child
                || lease.request.predecessor != predecessor
                || lease.request.digest != digest
                || handle != Some(lease.handle)
                || !lease.owner.armed(lease.handle)
                || !binding.current.paused()
                || !binding.source.authorized(&lease.request)
                || !policy.pending.ptr_eq(&Arc::downgrade(lease.owner.scope()))
            {
                return Err("candidate authority changed during install".into());
            }
            let published = publish()?;
            if !lease.owner.publish() {
                return Err("candidate issuer was revoked".into());
            }
            binding.current.scope().revoke();
            policy.current = std::mem::take(&mut policy.pending);
            Ok(published)
        })();
        if result.is_ok() {
            let binding = self.binding.as_mut().expect("checked above");
            let old = std::mem::replace(&mut binding.current, lease.owner);
            drop(policy);
            drop(old);
        } else {
            policy.closed = true;
            if let Some(binding) = &self.binding {
                binding.current.scope().revoke();
            }
            lease.owner.scope().revoke();
            drop(policy);
        }
        result
    }
}

#[cfg(test)]
mod laws;

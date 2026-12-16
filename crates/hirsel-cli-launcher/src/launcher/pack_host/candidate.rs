use super::{AdmittedCache, Child, ContentHash, Error, LaunchPlan, Unstaged, dev_control};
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
    pub attempt: bool,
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
    channel: Option<dev_control::ControlChannel>,
}

#[derive(Clone, Default)]
pub(super) struct Control(Arc<Mutex<Policy>>);

impl Control {
    pub fn revoke(&self) {
        self.0.lock().unwrap().revoke();
    }
}

impl Policy {
    fn revoke(&mut self) {
        self.closed = true;
        if let Some(channel) = &mut self.channel {
            channel.fence_all();
        }
        self.channel = None;
        for scope in [&self.current, &self.pending]
            .into_iter()
            .filter_map(Weak::upgrade)
        {
            scope.revoke();
        }
    }
}

pub(super) struct Resident {
    pub control: Control,
    child: Child,
    version: u64,
    handle: Option<u64>,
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

impl AdmittedCache {
    pub(super) fn has_dev_open(&self) -> bool {
        self.dev.is_some()
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn with_dev_open(open: Box<Open>) -> Self {
        Self {
            dev: Some(open),
            ..Self::default()
        }
    }

    pub(super) fn open_dev(
        &self,
        child: &Child,
        image: ContentHash,
        plan: &LaunchPlan,
        version: u64,
        handle: Option<u64>,
        attach: impl FnOnce(Arc<Scope>) -> bool,
    ) -> Resident {
        let control = Control::default();
        let binding = handle.and_then(|id| {
            let open = self.dev.as_deref()?;
            let binding = open(child, image, plan, control.clone())?;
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
        Resident {
            control,
            child: child.clone(),
            version,
            handle,
            binding,
        }
    }
}

impl Drop for Resident {
    fn drop(&mut self) {
        self.control.revoke();
    }
}

impl Resident {
    pub(super) fn is_bound(&self) -> bool {
        self.binding.is_some()
    }

    pub(super) fn attach_control(&self, mut channel: dev_control::ControlChannel) {
        let mut policy = self.control.0.lock().unwrap();
        if let Some(handle) = self.handle {
            channel.register_handle(handle);
        }
        if policy.closed {
            channel.fence_all();
            return;
        }
        policy.channel = Some(channel);
    }

    pub fn authorize(
        &self,
        child: &Child,
        predecessor: u64,
        digest: ContentHash,
        plan: &LaunchPlan,
    ) -> Result<Admission, Unstaged> {
        let binding = self.binding.as_ref().ok_or_else(denied)?;
        let handle = self.handle.ok_or_else(denied)?;
        let revision = {
            let policy = self.control.0.lock().unwrap();
            if policy.closed
                || self.child != *child
                || self.version != predecessor
                || !binding.current.scope().permits(handle)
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
        let admission = match binding.source.authorize(&request, plan) {
            Ok(admission) => admission,
            Err(Unstaged::StartupRestart(why)) => {
                let policy = self.control.0.lock().unwrap();
                if policy.closed
                    || !binding.current.scope().permits(handle)
                    || policy.pending.upgrade().is_some()
                    || request.revision != binding.source.revision()
                    || !binding.source.authorized(&request)
                {
                    return Err(denied());
                }
                return Err(Unstaged::StartupRestart(why));
            }
            Err(other) => return Err(other),
        };
        let mut policy = self.control.0.lock().unwrap();
        if policy.closed
            || !binding.current.scope().permits(handle)
            || policy.pending.upgrade().is_some()
            || request.revision != binding.source.revision()
            || admission.request != request
            || !admission.owner.scope().belongs_to(request.digest)
            || !admission.wire
            || !admission.http
            || !admission.trigger
            || !admission.attempt
            || !admission.bind
            || !admission.claim
            || !admission.member
            || !binding.source.authorized(&request)
        {
            return Err(denied());
        }
        policy.pending = Arc::downgrade(admission.owner.scope());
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
            if !policy.pending.ptr_eq(&Arc::downgrade(owner.scope())) {
                return Err(denied());
            }
            if policy.closed
                || request.revision != binding.source.revision()
                || !binding.source.authorized(&request)
                || !owner.bind(handle)
                || !owner.ready(handle)
            {
                policy.pending = Weak::new();
                return Err(denied());
            }
        }
        // Never hold the cut lock while settling delegated work.
        let settled = current.pause(deadline);
        let mut policy = self.control.0.lock().unwrap();
        if policy.closed
            || !owner.ready(handle)
            || !current.paused()
            || request.revision != binding.source.revision()
            || !binding.source.authorized(&request)
        {
            policy.pending = Weak::new();
            if !policy.closed {
                current.resume();
            }
            return Err(denied());
        }
        if !settled || Instant::now() >= deadline {
            policy.pending = Weak::new();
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
        let abandoned = Arc::downgrade(lease.owner.scope());
        drop(lease);
        let mut policy = self.control.0.lock().unwrap();
        if !policy.pending.ptr_eq(&abandoned) {
            return;
        }
        policy.pending = Weak::new();
        if !policy.closed
            && let Some(binding) = &self.binding
        {
            binding.current.resume();
        }
    }

    /// The caller has seen the durable install. Any error leaves both sides
    /// fenced until the installed version is recovered.
    pub fn publish(
        &mut self,
        lease: Lease,
        child: &Child,
        predecessor: u64,
        digest: ContentHash,
        handle: Option<u64>,
        publish: impl FnOnce() -> Result<u64, Error>,
    ) -> Result<u64, Error> {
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
            self.version = published;
            self.handle = Some(lease.handle);
            policy.current = std::mem::take(&mut policy.pending);
            Ok(published)
        })();
        if result.is_ok() {
            let binding = self.binding.as_mut().expect("checked above");
            let old = std::mem::replace(&mut binding.current, lease.owner);
            drop(policy);
            drop(old);
        } else {
            policy.revoke();
            lease.owner.scope().revoke();
            drop(policy);
        }
        result
    }
}

#[cfg(test)]
mod laws;

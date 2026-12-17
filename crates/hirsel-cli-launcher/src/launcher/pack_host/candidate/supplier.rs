mod hub;
use super::super::{HeadCheckout, PackedImage};
use super::*;
use hirsel_core_driver::native::recipe_build::dev_config::{Startup, Supply};
use hirsel_rt_host::runner_bindings::{candidate::Supplier, no_entry};
use hirsel_rt_kernel::Context;
use hub::{Grants, Input};
use std::ffi::c_void;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(test)]
thread_local! {
    pub(in super::super) static RANDOM_DRAWS: std::cell::RefCell<Vec<u64>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(in super::super) struct Target<'a> {
    pub head: &'a HeadCheckout,
    pub image: &'a PackedImage,
    pub n_place: u64,
    pub startup: Startup,
    pub generation: [u8; 32],
}

type Constructor = unsafe extern "C" fn(*mut Context, *mut c_void, *mut u8, u64, *mut u8) -> u8;

struct Issuer {
    relay: Arc<OnceLock<Relay>>,
    handle: AtomicU64,
    entry: Option<Constructor>,
    supply: Option<Prepared>,
}

struct Prepared {
    supply: Supply,
    arm: u64,
    n_place: u64,
    input: Arc<OnceLock<Option<u64>>>,
}

// SAFETY: only candidate_owner can admit the constructor for take. Its Scope pins
// the image, checks the output and lends the table once on the guest stack.
unsafe impl Supplier for Issuer {
    unsafe fn take(&self, ctx: *mut Context, out: *mut c_void, table: *mut u8, handle: u64) -> u8 {
        let Some(entry) = self.entry else {
            return unsafe { no_entry(ctx) };
        };
        if handle == 0
            || self
                .handle
                .compare_exchange(0, handle, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
        {
            return unsafe { no_entry(ctx) };
        }
        let Some(Prepared {
            supply,
            arm,
            n_place,
            input,
        }) = &self.supply
        else {
            return unsafe { no_entry(ctx) };
        };
        let Some(seed) = input.get() else {
            return unsafe { no_entry(ctx) };
        };
        let Some(mut words) = supply.initialize(
            handle,
            *arm,
            *n_place,
            hirsel_core_ids::ComptimeEnvelope::default().steps,
            *seed,
        ) else {
            return unsafe { no_entry(ctx) };
        };
        // SAFETY: compiler-checked fixed plain layout with no drop obligation.
        unsafe { entry(ctx, out, table, handle, words.as_mut_ptr().cast()) }
    }

    fn pause(&self, deadline: Instant) -> bool {
        let Some(relay) = self.relay.get() else {
            return false;
        };
        let handle = self.handle.load(Ordering::Acquire);
        let Ok(now) = hirsel_host_tools::monotonic_ns() else {
            return false;
        };
        let Ok(left) = u64::try_from(
            deadline
                .saturating_duration_since(Instant::now())
                .as_nanos(),
        ) else {
            return false;
        };
        let Some(end) = now.checked_add(left) else {
            return false;
        };
        left > 0
            && relay
                .command(handle, CommandTag::Pause, end)
                .is_some_and(|epoch| relay.wait(handle, epoch, AckTag::Settled, deadline))
    }

    fn resume(&self) {
        if let Some(relay) = self.relay.get()
            && relay
                .command(self.handle.load(Ordering::Acquire), CommandTag::Resume, 0)
                .is_none()
        {
            relay.close();
        }
    }

    fn revoke(&self) {
        let handle = self.handle.load(Ordering::Acquire);
        if handle != 0
            && let Some(relay) = self.relay.get()
        {
            relay.command(handle, CommandTag::Revoke, 0);
        }
    }

    fn join(&self) {
        // The relay owns retirement until the guest supervisor has joined this
        // issuer. On control loss the registration pins the image through teardown.
    }
}

struct Local {
    child: Child,
    policy: Policy,
    plan: LaunchPlan,
    relay: Arc<OnceLock<Relay>>,
    n_place: u64,
    authorized: Mutex<Option<Request>>,
}

pub(in super::super) fn startup(
    compiler: hirsel_core_ids::CompilerIdentity,
    code: &std::path::Path,
    root: hirsel_core_ir::release_recipe::ObjectRef,
    decoded_bytes: u64,
    image: &PackedImage,
    plan: &LaunchPlan,
) -> Result<Startup, Error> {
    let (expected, _) = image
        .dev_constructor()
        .ok_or("missing development constructor")?;
    Ok(Startup::read_packed(
        &hirsel_core_driver::code_store::CodeStore::new(code),
        root,
        decoded_bytes,
        compiler,
        plan,
        expected,
    )?)
}

#[derive(Clone)]
pub(in super::super) struct Policy {
    arguments: Vec<String>,
    generation: [u8; 32],
    hub: Option<Grants>,
}

impl Policy {
    pub(super) fn check(
        &self,
        startup: &Startup,
        plan: &LaunchPlan,
        n_place: u64,
    ) -> Option<(u64, Input)> {
        let (arm, selected) = startup.plan.select(&self.arguments).ok()?;
        let input = Grants::provider(self.hub.as_ref(), selected, plan)?;
        startup.supply.initialize(
            1,
            arm,
            n_place,
            hirsel_core_ids::ComptimeEnvelope::default().steps,
            (input == Input::Random).then_some(0),
        )?;
        Some((arm, input))
    }
}

pub(in super::super) fn policy(
    launch: &crate::launcher::session::Launch,
    startup: &Startup,
    plan: &LaunchPlan,
    n_place: u64,
) -> Result<Option<Policy>, Error> {
    let crate::launcher::session::Mode::Serving(_, serve) = &launch.mode else {
        return Err("development control requires a serving launch".into());
    };
    let arguments = super::super::program_arguments(launch, serve.activation)
        .into_iter()
        .map(String::from_utf8)
        .collect::<Result<Vec<_>, _>>()?;
    let (_, selected) = startup.plan.select(&arguments)?;
    let policy = Policy {
        arguments,
        generation: launch.generation,
        hub: Grants::read(&launch.child(), serve),
    };
    if policy.check(startup, plan, n_place).is_some() {
        Ok(Some(policy))
    } else if selected.hub.is_some() && selected.all_non_hub_siblings_absent() {
        Err("no authorized development Hub list and typed call provider".into())
    } else {
        Ok(None)
    }
}

pub(in super::super) fn opening(
    child: Child,
    digest: ContentHash,
    plan: LaunchPlan,
    n_place: u64,
    policy: Policy,
    startup: Startup,
    handle: u64,
) -> Option<Box<Open>> {
    policy.check(&startup, &plan, n_place)?;
    Some(Box::new(move |who, image, launch, control| {
        if *who != child || image != digest || *launch != plan {
            return None;
        }
        let current = Owner::new(
            Box::new(Issuer {
                relay: control.1.clone(),
                handle: AtomicU64::new(handle),
                entry: None,
                supply: None,
            }),
            digest,
            startup.binding.output,
        );
        Some(Binding {
            current,
            source: Box::new(Local {
                child: child.clone(),
                policy: policy.clone(),
                plan: plan.clone(),
                relay: control.1,
                n_place,
                authorized: Mutex::new(None),
            }),
        })
    }))
}

impl Source for Local {
    fn authorize(
        &self,
        request: &Request,
        plan: &LaunchPlan,
        target: Option<Target<'_>>,
    ) -> Result<Admission, Unstaged> {
        let Target {
            head,
            image,
            n_place,
            startup,
            generation,
        } = target.ok_or_else(denied)?;
        if self.child != request.child
            || self.policy.generation != generation
            || request.revision != self.revision()
            || request.predecessor != head.version()
            || self.n_place != n_place
        {
            return Err(Unstaged::Generation);
        }
        if plan.target != self.plan.target
            || plan.parameters != self.plan.parameters
            || plan.net_rules != self.plan.net_rules
            || plan.unix_roots != self.plan.unix_roots
            || plan.env_patterns != self.plan.env_patterns
            || plan.accepts_place_links != self.plan.accepts_place_links
        {
            return Err(Unstaged::LaunchResources);
        }
        let (arm, provider) = self
            .policy
            .check(&startup, plan, n_place)
            .ok_or_else(denied)?;
        let (_, selected) = startup
            .plan
            .select(&self.policy.arguments)
            .map_err(|_| denied())?;
        let (dev, address) = image.dev_constructor().ok_or_else(denied)?;
        if dev != startup.binding || address == 0 {
            return Err(denied());
        }
        // SAFETY: the installed descriptor is private, non-waits and bound to
        // the independently admitted constructor, table, supply and output.
        let entry = unsafe { std::mem::transmute::<usize, Constructor>(address) };
        let input = Arc::new(OnceLock::new());
        let supplier = Issuer {
            relay: self.relay.clone(),
            handle: AtomicU64::new(0),
            entry: Some(entry),
            supply: Some(Prepared {
                supply: startup.supply,
                arm,
                n_place,
                input: input.clone(),
            }),
        };
        let owner = head
            .candidate_owner(image, n_place, startup.binding, Box::new(supplier))
            .map_err(|_| denied())?;
        if !owner.scope().matches(request.digest, dev.output) {
            return Err(denied());
        }
        // Fund only this admitted image. No entropy reads on Describe, during
        // policy checks, under the cut lock or on the guest stack.
        let seed = provider
            .acquire()
            .map_err(|why| Unstaged::Failed(format!("development provider: {why}")))?;
        input.set(seed).map_err(|_| denied())?;
        *self.authorized.lock().unwrap() = Some(request.clone());
        Ok(Admission {
            request: request.clone(),
            owner,
            wire: selected.wire.is_none(),
            http: selected.http.is_none(),
            trigger: selected.triggers.is_none(),
            attempt: selected.attempt.is_none(),
            bind: selected.bind.is_none(),
            claim: selected.claim.is_none(),
            member: selected.members.is_none(),
        })
    }

    fn revision(&self) -> u64 {
        self.child.group.incarnation
    }

    fn authorized(&self, request: &Request) -> bool {
        self.authorized.lock().unwrap().as_ref() == Some(request)
    }
}

#[cfg(test)]
pub(super) fn unit_policy() -> Policy {
    Policy {
        arguments: vec![],
        generation: [0; 32],
        hub: None,
    }
}

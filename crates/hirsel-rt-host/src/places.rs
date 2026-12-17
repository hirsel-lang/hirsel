//! The `places` service client (CAP-4, CAP-5, CAP-7): one `HIRSEL_PLACES` stream
//! per run, its root and narrowed `Places` designations, and the run's `Seed`.
//!
//! A request frame is `u64 len ‖ request ‖ param ‖ scope ‖ template ‖ partition`: `param`
//! is the position of the Hub's `Places` entry parameter, which names the class, the scope
//! is `u64 n` then `n` length-prefixed key prefixes, which the server applies to `list`,
//! the template is `u64 n` (0 or 1) then that many length-prefixed template hashes, the
//! template `places.on` narrowed to, and the partition is `u8 0`, or `u8 1` then the
//! length-prefixed label `places.in_pool` chose. A reply frame is `u64 len ‖ tag u8 ‖
//! payload`. All words are little-endian. A designation refuses with `Denied` before any
//! frame is written: either key outside its prefixes, `remove` or `ensure_from` when
//! ensure-only, `ensure_from` when fork was dropped, `upgrade` with no template,
//! incompatible templates for `ensure`, `ensure_from`, `list` and `upgrade`, class-wide
//! operations through a scoped grant, or any call once the partition was contradicted.
use crate::{entry, host_file};
use hirsel_core_ids::launch::{GrantKind, exchange};
use hirsel_rt_kernel::{
    Context,
    provider::{Buffer, IoError, Outcome, Request, STEP_PENDING, Step},
    tasks::Outside,
};
use std::{
    io::{Read, Write},
    num::NonZeroU64,
    os::unix::net::UnixStream,
    sync::{Arc, Mutex},
    time::Instant,
};

/// The answer tags the core `places` module reads.
const OK: u8 = 0;
const FULL: u8 = 1;
const DENIED: u64 = 4;
const UNAVAILABLE: u8 = 5;
/// The last answer tag, `Failed`.
const LAST_TAG: u8 = 12;
/// The largest reply frame the client reads; a longer one breaks the stream.
const REPLY_LIMIT: u64 = 1 << 26;
mod operations;
use operations::*;

mod bound;
mod call;
mod carrier;
mod delegate;
mod fork;
#[cfg(feature = "unit-check")]
mod grant_check;
mod link;
#[cfg(feature = "unit-check")]
mod link_check;
mod relay;
#[cfg(feature = "unit-check")]
mod relay_check;
mod service;
#[cfg(feature = "unit-check")]
mod tier0_accounting_check;
#[cfg(feature = "unit-check")]
mod tier0_close_check;
mod wire;
#[cfg(feature = "unit-check")]
mod wire_check;
#[cfg(feature = "unit-check")]
mod wire_close_check;
#[cfg(feature = "unit-check")]
mod wire_send_check;
pub use bound::hirsel_core_child_call;
use call::{Call, Outgoing};
#[cfg(all(feature = "unit-check", feature = "record"))]
pub use fork::check_cut_recording_refusal;
#[cfg(feature = "unit-check")]
pub use fork::check_management_reply_shapes;
#[cfg(feature = "unit-check")]
pub use link_check::{
    check_cancelled_management_withdraws_unsent_and_drains_in_flight,
    check_dropped_tier0_offer_answers_gone, check_link_carriers, check_numbered_exchanges,
};
#[cfg(feature = "unit-check")]
pub use relay_check::check_split_hub_tier1_relay;
#[cfg(feature = "unit-check")]
pub use tier0_accounting_check::{
    check_tier0_ordinary_memory_accounting, check_tier0_payer_release_on_refusal_and_cancel,
};
#[cfg(feature = "unit-check")]
pub use tier0_close_check::check_tier0_bidirectional_close_progress_and_teardown;
pub use wire::{
    hirsel_core_place_hosted, hirsel_core_place_link_accept, hirsel_core_place_link_close,
    hirsel_core_place_link_open, hirsel_core_place_link_recv, hirsel_core_place_link_send,
};
#[cfg(feature = "unit-check")]
pub use wire_check::check_link_ops_225_to_228;
#[cfg(all(feature = "unit-check", feature = "record"))]
pub use wire_check::check_link_ops_recording_refusal;
#[cfg(all(feature = "unit-check", feature = "record"))]
pub use wire_close_check::check_link_close_recording_noop;
#[cfg(feature = "unit-check")]
pub use wire_close_check::{
    check_link_close_both, check_link_close_idempotent_and_unknown, check_link_close_split_half,
};
#[cfg(feature = "unit-check")]
pub use wire_send_check::check_link_send_parking_and_cancel;

type Answer = (u8, Vec<u8>);

use service::Service;

/// A waiting task's answer, and the descriptor that rode on it.
pub struct Completion(
    Mutex<(Option<Outside>, Option<Answer>)>,
    Mutex<Option<std::os::fd::OwnedFd>>,
);

impl Completion {
    fn new() -> Arc<Self> {
        Arc::new(Self(
            Mutex::new((Some(Outside::begin()), None)),
            Mutex::new(None),
        ))
    }
}

/// A seed read before the attachment's helpers start.
fn exchange(stream: &mut UnixStream, frame: &[u8]) -> std::io::Result<Answer> {
    stream.write_all(&(frame.len() as u64).to_le_bytes())?;
    stream.write_all(frame)?;
    let mut word = [0; 8];
    stream.read_exact(&mut word)?;
    let len = u64::from_le_bytes(word);
    if len == 0 || len > REPLY_LIMIT {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut reply = vec![0; len as usize];
    stream.read_exact(&mut reply)?;
    let tag = reply.remove(0);
    if !valid_management_reply(frame.first().copied(), tag, &reply) {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok((tag, reply))
}

fn guarded_intent(op: u8) -> bool {
    matches!(op, PUBLISH | UPGRADE | RESOLVE_CUT | ENSURE_FROM)
}

fn valid_management_reply(request: Option<u8>, tag: u8, reply: &[u8]) -> bool {
    match request {
        Some(PUBLISH) => delegate::publication_reply(PUBLISH, tag, reply).is_some(),
        Some(UPGRADE) => fork::valid_upgrade_reply(tag, reply),
        Some(INSPECT) if tag == OK => fork::valid_inspection(reply),
        Some(REMOVE | INSPECT) if tag != FULL => {
            matches!(tag, OK | 2..=6 | 10 | 21 | 24) && reply.is_empty()
        }
        Some(ENSURE_FROM) => fork::valid_fork_reply(tag, reply),
        Some(RESOLVE_CUT) => fork::valid_resolve_cut_reply(tag, reply),
        Some(HOSTED) => tag == OK || (matches!(tag, 2 | 4 | 5) && reply.is_empty()),
        _ if tag == FULL => valid_full(reply),
        Some(ENSURE) if tag == 0x18 => reply.is_empty(),
        _ => tag <= LAST_TAG,
    }
}

/// A `Full` payload: a `places.Limit` kind, `Class` 0 through `AssetBytes` 14, then its bound,
/// which fits a u32 for `Class`, `KeyBytes`, `SeedBytes`, `Templates` and `Pools`.
fn valid_full(body: &[u8]) -> bool {
    let [kind @ 0..=14, bound @ ..] = body else {
        return false;
    };
    let Ok(word) = <[u8; 8]>::try_from(bound) else {
        return false;
    };
    !matches!(kind, 0 | 2..=4 | 13) || u32::try_from(u64::from_le_bytes(word)).is_ok()
}

fn take_field<'a>(body: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (word, rest) = body.split_first_chunk::<8>()?;
    let len = usize::try_from(u64::from_le_bytes(*word)).ok()?;
    let (value, rest) = rest.split_at_checked(len)?;
    *body = rest;
    Some(value)
}

/// A `Places` grant: the service, its remaining operations, every prefix a key
/// must start with, every template it was narrowed to, and its manager partition.
pub(crate) struct Designation {
    service: Arc<Service>,
    param: u64,
    slot: Slot,
    operations: u64,
    prefixes: Vec<Vec<u8>>,
    templates: Vec<Vec<u8>>,
    partition: Partition,
}

/// The partition `places.in_pool` kept: none, one label, or `Contradicted` once a label was
/// invalid, a second one differed, or the grant was delegated, so that nothing is left.
#[derive(Clone, PartialEq)]
enum Partition {
    Any,
    Label(Vec<u8>),
    Contradicted,
}

/// A partition label: 1–64 bytes of `[a-z0-9][a-z0-9_-]*`, with no folding.
fn partition_label(label: &[u8]) -> bool {
    let plain = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    match label {
        [first, rest @ ..] => {
            plain(first) && rest.len() < 64 && rest.iter().all(|b| plain(b) || b"_-".contains(b))
        }
        [] => false,
    }
}

#[derive(Clone)]
enum Slot {
    Manager,
    Called(Option<Arc<[u8]>>),
    Hub {
        serving: bool,
    },
    ChildCall,
    /// The run's attachment for op 228 (`places.accept`) when no `Places`, `Hub` or
    /// `ChildCall` grant is present; refuses management and link-open calls.
    Accept,
}

impl Designation {
    pub(crate) fn handle(&self) -> u64 {
        std::ptr::from_ref(self) as u64
    }

    /// The one template every narrowing named: `Some(None)` when there was none, and None
    /// when two named different templates, so that no template is left.
    fn template(&self) -> Option<Option<&[u8]>> {
        match self.templates.split_first() {
            None => Some(None),
            Some((first, rest)) => rest
                .iter()
                .all(|t| t == first)
                .then_some(Some(first.as_slice())),
        }
    }

    fn admits(&self, request: &[u8]) -> bool {
        if request
            .first()
            .is_none_or(|&tag| self.operations & operation(tag) == 0)
        {
            return false;
        }
        let keyed = |key: &[u8]| {
            self.prefixes.iter().all(|p| key.starts_with(p))
                && match &self.slot {
                    Slot::Manager => true,
                    Slot::Called(Some(birth)) => delegate::in_partition(key, birth),
                    _ => false,
                }
        };
        if self.partition == Partition::Contradicted || matches!(self.slot, Slot::Called(None)) {
            return false;
        }
        match request {
            [16..=20, body @ ..] => {
                matches!(self.slot, Slot::Manager)
                    && self.prefixes.is_empty()
                    && self.templates.is_empty()
                    && self.partition == Partition::Any
                    && single_field(body).is_some()
            }
            [PUBLISH | STAGE_ASSETS, body @ ..] => {
                self.prefixes.is_empty()
                    && self.templates.is_empty()
                    && self.partition == Partition::Any
                    && single_field(body).is_some()
            }
            [ENSURE_FROM, body @ ..] => {
                self.template().is_some()
                    && fork::fork_keys(body).is_some_and(|(dst, src)| keyed(dst) && keyed(src))
            }
            [RESOLVE_CUT, body @ ..] => {
                self.template().is_some() && fork::resolve_cut_key(body).is_some_and(keyed)
            }
            [ENSURE, body @ ..] => {
                let mut rest = body;
                self.template().is_some()
                    && take_field(&mut rest).is_some_and(keyed)
                    && single_field(rest).is_some()
            }
            [REMOVE, body @ ..] => {
                let mut rest = body;
                take_field(&mut rest).is_some_and(keyed)
                    && fork::take_birth(&mut rest).is_some()
                    && rest.is_empty()
            }
            [LIST, ..] => self.template().is_some(),
            [INSPECT, body @ ..] => {
                self.template().is_some() && single_field(body).is_some_and(keyed)
            }
            [UPGRADE, body @ ..] => {
                matches!(self.template(), Some(Some(_)))
                    && fork::upgrade_key(body).is_some_and(keyed)
            }
            _ => false,
        }
    }

    fn frame(&self, request: &[u8]) -> Vec<u8> {
        let mut frame = request.to_vec();
        frame.extend_from_slice(&self.param.to_le_bytes());
        frame.extend_from_slice(&(self.prefixes.len() as u64).to_le_bytes());
        for prefix in &self.prefixes {
            frame.extend_from_slice(&(prefix.len() as u64).to_le_bytes());
            frame.extend_from_slice(prefix);
        }
        let template = self.templates.first();
        frame.extend_from_slice(&u64::from(template.is_some()).to_le_bytes());
        if let Some(t) = template {
            frame.extend_from_slice(&(t.len() as u64).to_le_bytes());
            frame.extend_from_slice(t);
        }
        match &self.partition {
            Partition::Label(label) => {
                frame.push(1);
                frame.extend_from_slice(&(label.len() as u64).to_le_bytes());
                frame.extend_from_slice(label);
            }
            _ => frame.push(0),
        }
        frame
    }

    fn charge(&self) -> u64 {
        let bytes: u64 = self
            .prefixes
            .iter()
            .chain(&self.templates)
            .chain(match &self.partition {
                Partition::Label(label) => Some(label),
                _ => None,
            })
            .map(|p| 24 + p.len() as u64)
            .sum();
        (std::mem::size_of::<Designation>() as u64 + 24 + bytes + 7) & !7
    }
}

fn single_field(mut body: &[u8]) -> Option<&[u8]> {
    let field = take_field(&mut body)?;
    body.is_empty().then_some(field)
}

/// The run's own seed, fetched once at startup: seed bytes, application key and
/// PlaceKey text.
pub(crate) struct Seed([Vec<u8>; 3]);

impl Seed {
    pub(crate) fn handle(&self) -> u64 {
        std::ptr::from_ref(self) as u64
    }
}

/// A started client: one grant handle per Places or Seed requirement, in order,
/// the run's attachment designation for `Args`, and the owner that pins them through
/// the run.
pub(crate) struct Started {
    pub(crate) handles: Vec<u64>,
    pub(crate) attachment: u64,
    /// The Runner's end of a split Hub's launcher stream, behind the relay.
    pub(crate) upstream: Option<std::os::fd::OwnedFd>,
    _owner: Box<dyn Send + Sync>,
}

/// Start the client over the launcher's stream for a run with `requirements`. A split
/// Hub (`split_hub_places`) passes its launcher stream as `upstream`: the relay takes it,
/// and the Runner's end comes back in [`Started::upstream`].
pub(crate) fn start(
    stream: std::os::fd::OwnedFd,
    upstream: Option<std::os::fd::OwnedFd>,
    requirements: &[hirsel_rt_kernel::entry::Requirement],
    launch: &hirsel_core_ids::launch::Metadata,
) -> Result<Started, &'static str> {
    let seed = requirements.iter().any(|r| r.is(GrantKind::Seed));
    if requirements.iter().any(|r| r.bound_child_call())
        && (launch.serving_generation() == 0
            || launch.caller_birth().is_some()
            || launch.classes().is_empty())
    {
        return Err("ChildCall requires a serving root with an installed manager class");
    }
    let needs_birth = requirements
        .iter()
        .any(|r| r.called_places() || r.bound_hub());
    let partition = if !needs_birth {
        None
    } else if let Some(name) = launch.caller_birth() {
        let raw = name.as_bytes();
        if raw.len() != 41
            || raw[0] != b'c'
            || !raw[1..]
                .iter()
                .all(|c| c.is_ascii_lowercase() || (b'2'..=b'7').contains(c))
        {
            return Err("invalid calling PlaceKey");
        }
        let mut prefix = Vec::with_capacity(42);
        prefix.push(41);
        prefix.extend_from_slice(raw);
        Some(Arc::from(prefix))
    } else {
        None
    };
    let params = requirements
        .iter()
        .enumerate()
        .filter_map(|(n, r)| {
            let slot = if r.called_places() {
                Slot::Called(partition.clone())
            } else if r.manager_places() {
                Slot::Manager
            } else if r.bound_child_call() {
                Slot::ChildCall
            } else if r.bound_hub() {
                Slot::Hub {
                    serving: partition.is_some(),
                }
            } else {
                return None;
            };
            Some((n as u64, slot))
        })
        .collect();
    let relayed = upstream
        .map(|upstream| {
            let pair = carrier::relay_pair();
            relay::start(upstream, pair).map(|runner| (pair, runner))
        })
        .transpose()
        .map_err(|_| "the places relay did not start")?;
    let (pair, upstream) = relayed.unzip();
    let binding = Binding::start(stream.into(), params, seed, launch.source_window, pair)?;
    let mut roots = binding.places.iter();
    #[expect(
        clippy::unwrap_used,
        reason = "start makes one root per Places parameter and a seed when one is required"
    )]
    let handles = requirements
        .iter()
        .filter(|r| r.uses_places_stream())
        .map(|r| match r.grant() {
            Some(GrantKind::Places | GrantKind::Hub | GrantKind::ChildCall) => {
                roots.next().unwrap().handle()
            }
            _ => binding.seed.as_ref().unwrap().handle(),
        })
        .collect();
    let attachment = binding
        .places
        .first()
        .or(binding.accept.as_ref())
        .map_or(0, |d| d.handle());
    Ok(Started {
        handles,
        attachment,
        upstream,
        _owner: Box::new(binding),
    })
}

/// The run's root designations, one per `Places` parameter in order, an attachment
/// designation for accept-only runs, and its seed, pinned through the run.
struct Binding {
    places: Vec<Box<Designation>>,
    accept: Option<Box<Designation>>,
    seed: Option<Box<Seed>>,
}

impl Binding {
    /// Take the launcher's stream. A run with a `Seed` grant reads its seed before
    /// `main`; a refused or broken fetch is a startup error.
    fn start(
        stream: UnixStream,
        params: Vec<(u64, Slot)>,
        seed: bool,
        window: hirsel_core_ids::launch::exchange::SourceWindow,
        relay: Option<u64>,
    ) -> Result<Self, &'static str> {
        let mut stream = stream;
        let seed = if seed {
            let mut request = [0; 17];
            request[0] = SEED;
            match exchange(&mut stream, &request) {
                Ok((OK, payload)) => {
                    let mut at = 0;
                    let mut part = || {
                        let len = payload.get(at..at + 8)?;
                        #[expect(
                            clippy::unwrap_used,
                            reason = "an 8-byte slice converts to [u8; 8]"
                        )]
                        let len = u64::from_le_bytes(len.try_into().unwrap()) as usize;
                        let bytes = payload.get(at + 8..at.checked_add(8 + len)?)?.to_vec();
                        at += 8 + len;
                        Some(bytes)
                    };
                    let parts = [part(), part(), part()];
                    let [Some(bytes), Some(key), Some(place)] = parts else {
                        return Err("the places service sent a malformed seed");
                    };
                    if std::str::from_utf8(&place).is_err() {
                        return Err("the places service sent a malformed seed");
                    }
                    Some(Box::new(Seed([bytes, key, place])))
                }
                Ok(_) => return Err("the places service refused the seed"),
                Err(_) => return Err("the places stream failed before the seed arrived"),
            }
        } else {
            None
        };
        let service = Arc::new(Service::new(
            link::Link::start(stream, window, relay)
                .map_err(|_| "the places helpers did not start")?,
        ));
        let (places, accept) = if params.is_empty() {
            (
                Vec::new(),
                Some(Box::new(Designation {
                    service,
                    param: 0,
                    slot: Slot::Accept,
                    operations: 0,
                    prefixes: Vec::new(),
                    templates: Vec::new(),
                    partition: Partition::Any,
                })),
            )
        } else {
            let places = params
                .into_iter()
                .map(|(param, slot)| {
                    Box::new(Designation {
                        service: service.clone(),
                        param,
                        operations: match slot {
                            Slot::Manager => ALL_OPERATIONS,
                            Slot::Called(Some(_)) => DELEGATED,
                            _ => 0,
                        },
                        slot,
                        prefixes: Vec::new(),
                        templates: Vec::new(),
                        partition: Partition::Any,
                    })
                })
                .collect();
            (places, None)
        };
        Ok(Self {
            places,
            accept,
            seed,
        })
    }
}

/// Run-owned storage for a narrowed designation.
pub(crate) struct Grant {
    /// Erased, so the run's teardown links the client only through this owner.
    _designation: Box<dyn Send + Sync>,
    payer: hirsel_rt_kernel::funding::Payer,
    charge: u64,
}

impl Drop for Grant {
    fn drop(&mut self) {
        self.payer.refund(self.charge);
    }
}

unsafe fn designation<'a>(context: *mut Context, grant: u64) -> &'a Designation {
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        &*(entry::hirsel_core_capability_handle(context, grant) as *const Designation)
    }
}

/// The OS provider's `PLACES_CALL` steps. Each call carries them, so only a
/// build that calls a Places links the client.
pub struct Operations {
    pub(crate) issue: unsafe fn(&mut Request, u64) -> Step,
    pub(crate) step: unsafe fn(&mut Request, u64, bool) -> Step,
    pub(crate) abort: unsafe fn(&mut Request) -> Outcome,
}

static OPERATIONS: Operations = Operations {
    issue: call::issue_call,
    step: call::step_call,
    abort: call::abort_call,
};

/// # Safety
/// `request` is an outstanding `PLACES_CALL`, which pins its Call.
unsafe fn operations(request: *const Request) -> &'static Operations {
    unsafe { (*(*request).path.cast::<Call>()).operations }
}

/// Issue a `PLACES_CALL` through the operations its Call carries.
///
/// # Safety
/// As for the provider's issue.
pub(crate) unsafe fn issue(row: &mut Request, token: u64) -> Step {
    unsafe { (operations(row).issue)(row, token) }
}

/// # Safety
/// `row` is an outstanding `PLACES_CALL`.
pub(crate) unsafe fn step(row: &mut Request, token: u64, first: bool) -> Step {
    unsafe { (operations(row).step)(row, token, first) }
}

/// # Safety
/// `row` is an outstanding `PLACES_CALL`.
pub(crate) unsafe fn abort(row: &mut Request) -> Outcome {
    unsafe { (operations(row).abort)(row) }
}

/// Send one request and install the answer's payload in `output`; the value is
/// the answer's tag.
///
/// # Safety
/// `grant` is a live Places. `input` borrows the request and `output` lends a
/// fresh empty Bytes carrier until the call returns.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_places_call(
    context: *mut Context,
    grant: u64,
    input: *const hirsel_rt_kernel::process::View,
    output: *mut Buffer,
    site: u64,
) -> Outcome {
    unsafe {
        let designation = designation(context, grant);
        let input = *input;
        let request = if input.len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(input.data, input.len)
        };
        if matches!(
            designation.slot,
            Slot::Hub { .. } | Slot::ChildCall | Slot::Accept
        ) {
            return Outcome {
                value: DENIED,
                ..Outcome::default()
            };
        }
        let called = matches!(designation.slot, Slot::Called(_));
        if !designation.admits(request) {
            return Outcome {
                value: DENIED,
                ..Outcome::default()
            };
        }
        #[cfg(feature = "record")]
        {
            let provider = *entry::hirsel_core_capability_provider(context, grant);
            if hirsel_rt_kernel::recording::owns(&provider)
                && (guarded_intent(request[0])
                    || matches!(request[0], INSPECT | STAGE_ASSETS | 16..=20)
                    || (called && request[0] == REMOVE))
            {
                return Outcome {
                    value: u64::from(UNAVAILABLE),
                    ..Outcome::default()
                };
            }
        }
        let outgoing = if called {
            match delegate::frame(designation, request) {
                Ok(argument) => Outgoing::Numbered {
                    slot: designation.param,
                    timeout_ms: 10_000,
                    child: None,
                    argument,
                    end: Instant::now() + std::time::Duration::from_secs(10),
                },
                Err(tag) => {
                    return Outcome {
                        value: delegate::transport_status(request[0], u64::from(tag)),
                        ..Outcome::default()
                    };
                }
            }
        } else {
            Outgoing::Management(designation.frame(request))
        };
        send_frame(
            context,
            designation,
            grant,
            outgoing,
            called.then(|| request[0]),
            output,
            site,
        )
    }
}

/// # Safety
/// The running execution owns the Hub handle and the two value carriers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_hub_call(
    context: *mut Context,
    grant: u64,
    input: *const hirsel_rt_kernel::process::View,
    timeout_ms: u32,
    output: *mut Buffer,
    site: u64,
) -> Outcome {
    let start = Instant::now();
    unsafe {
        let d = designation(context, grant);
        if !matches!(d.slot, Slot::Hub { serving: true }) {
            return Outcome {
                value: DENIED,
                ..Outcome::default()
            };
        }
        let input = *input;
        if timeout_ms == 0 || input.len > 65_536 {
            return Outcome {
                value: if timeout_ms == 0 { 20 } else { 21 },
                ..Outcome::default()
            };
        }
        let timeout = timeout_ms.min(10_000);
        let end = start + std::time::Duration::from_millis(u64::from(timeout));
        let arg = if input.len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(input.data, input.len)
        };
        let outgoing = Outgoing::Numbered {
            slot: d.param,
            timeout_ms: timeout,
            child: None,
            argument: arg.to_vec(),
            end,
        };
        send_frame(context, d, grant, outgoing, None, output, site)
    }
}

unsafe fn send_frame(
    context: *mut Context,
    designation: &Designation,
    grant: u64,
    outgoing: Outgoing,
    delegate_op: Option<u8>,
    output: *mut Buffer,
    site: u64,
) -> Outcome {
    unsafe {
        let numbered = matches!(outgoing, Outgoing::Numbered { .. });
        let guarded = match &outgoing {
            Outgoing::Management(frame) => frame.first().copied().is_some_and(guarded_intent),
            _ => delegate_op.is_some_and(guarded_intent),
        };
        let ambiguous = if guarded {
            u64::from(INTENT_IN_DOUBT)
        } else if numbered {
            24
        } else {
            u64::from(UNAVAILABLE)
        };
        let mut call = Call::new(outgoing);
        let mut row = Request {
            operation: crate::provider::PLACES_CALL,
            mode: 0,
            handle: designation.handle(),
            path: (&raw mut call).cast(),
            path_len: 0,
            buffer: Buffer {
                data: std::ptr::null_mut(),
                len: 0,
                capacity: 0,
            },
            site,
        };
        let provider = entry::hirsel_core_capability_provider(context, grant);
        let outcome = crate::provider::hirsel_core_host(context, provider, &mut row);
        if outcome.status != 0 {
            return outcome;
        }
        if outcome.error != IoError::OK {
            return Outcome {
                value: ambiguous,
                ..Outcome::default()
            };
        }
        if let Some(op) = delegate_op {
            if outcome.value != 0 {
                return Outcome {
                    value: delegate::transport_status(op, outcome.value),
                    ..outcome
                };
            }
            let Some((tag, payload)) = delegate::answer(op, &call.reply) else {
                return Outcome {
                    value: ambiguous,
                    ..Outcome::default()
                };
            };
            return crate::host_ops::install_reply(
                context,
                &payload,
                output,
                Outcome {
                    value: u64::from(tag),
                    ..outcome
                },
            );
        }
        crate::host_ops::install_reply(context, &call.reply, output, outcome)
    }
}

/// Part zero reads the delegated birth prefix. Part one reads the effective operation mask.
///
/// # Safety
/// The execution owns the Places designation and lends a fresh Bytes carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_places_scope(
    context: *mut Context,
    grant: u64,
    part: u64,
    output: *mut Buffer,
    _site: u64,
) -> Outcome {
    let d = unsafe { designation(context, grant) };
    let bits = d.operations.to_le_bytes();
    let value = match (&d.slot, part) {
        (Slot::Manager | Slot::Called(_), 1) => bits.as_slice(),
        (Slot::Called(Some(birth)), 0) => birth.as_ref(),
        (Slot::Manager, 0) => return Outcome::default(),
        _ => {
            return Outcome {
                value: DENIED,
                ..Outcome::default()
            };
        }
    };
    unsafe {
        crate::host_ops::install_reply(
            context,
            value,
            output,
            Outcome {
                value: 1,
                ..Outcome::default()
            },
        )
    }
}

/// A narrower designation of `grant`; no host effect. `how` keeps the key prefix `with`
/// (0), keeps a template (2), drops Fork (3), keeps a manager partition (4), or
/// intersects the operation mask with one little-endian word (5).
///
/// # Safety
/// `grant` is a live Places. `with` borrows a live Bytes carrier for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_places_narrow(
    context: *mut Context,
    grant: u64,
    with: *const hirsel_rt_kernel::process::View,
    how: u64,
    _site: u64,
) -> Outcome {
    unsafe {
        let parent = designation(context, grant);
        let with = *with;
        let with = if with.len == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(with.data, with.len).to_vec()
        };
        let mut prefixes = parent.prefixes.clone();
        let mut templates = parent.templates.clone();
        let mut partition = parent.partition.clone();
        let mut operations = parent.operations;
        match how {
            NARROW_PREFIX => {
                if prefixes
                    .iter()
                    .any(|p| !p.starts_with(&with) && !with.starts_with(p))
                    || matches!(&parent.slot, Slot::Called(Some(p)) if !p.starts_with(&with) && !with.starts_with(p.as_ref()))
                {
                    operations = 0;
                } else {
                    prefixes.push(with);
                }
            }
            NARROW_TEMPLATE => {
                if templates.iter().any(|t| *t != with) {
                    operations = 0;
                }
                templates.push(with);
            }
            NARROW_WITHOUT_FORK => {
                operations &= !FORK;
                // Delegated staging and publication require the original fork grant.
                if matches!(parent.slot, Slot::Called(_)) {
                    operations &= !operation(PUBLISH);
                }
            }
            NARROW_OPERATIONS => {
                operations &= with.try_into().map(u64::from_le_bytes).unwrap_or(0);
            }
            NARROW_PARTITION => {
                // A delegated grant's Room comes from its caller, never from a label.
                let admitted = matches!(parent.slot, Slot::Manager) && partition_label(&with);
                partition = match partition {
                    Partition::Any if admitted => Partition::Label(with),
                    Partition::Label(held) if admitted && held == with => Partition::Label(held),
                    _ => Partition::Contradicted,
                };
            }
            _ => operations = 0,
        }
        if partition == Partition::Contradicted {
            operations = 0;
        }
        let narrowed = Box::new(Designation {
            service: parent.service.clone(),
            param: parent.param,
            slot: parent.slot.clone(),
            operations,
            prefixes,
            templates,
            partition,
        });
        let charge = narrowed.charge();
        let payer = (*context).current.payer();
        if let Err(capacity) = payer.admit_run_owned(Some(charge)) {
            return Outcome {
                value: capacity.requested,
                error: IoError { tag: 2, code: 0 },
                written: capacity.available,
                ..Outcome::default()
            };
        }
        let handle = narrowed.handle();
        let provider = *entry::hirsel_core_capability_provider(context, grant);
        let files = &*host_file::files(context);
        files.registry.run_grants().places_grants.push(Grant {
            _designation: narrowed,
            payer,
            charge,
        });
        Outcome {
            value: files
                .registry
                .host_grant(provider, handle, GrantKind::Places as u8),
            ..Outcome::default()
        }
    }
}

/// Write one part of the run's seed to the empty `output`.
///
/// # Safety
/// `grant` is a live Seed. `output` lends a fresh empty Bytes carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_seed_read(
    context: *mut Context,
    grant: u64,
    part: u64,
    output: *mut Buffer,
    _site: u64,
) -> Outcome {
    unsafe {
        hirsel_rt_kernel::process::deny_describe_capability(context);
        let seed = &*(entry::hirsel_core_capability_handle(context, grant) as *const Seed);
        crate::host_ops::install_reply(context, &seed.0[part as usize], output, Outcome::default())
    }
}

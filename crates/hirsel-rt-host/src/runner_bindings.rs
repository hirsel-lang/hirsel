//! Runner-only imports on the current Execution's pinned serving installation.
use crate::entry::ServingStartup;
use crate::entry::grants::StartupRole;
use hirsel_core_ids::ContentHash;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::run_stop::Execution;
use std::ffi::c_void;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};
pub mod adopted;
pub mod candidate;
pub mod leases;
mod own;
pub use adopted::{Adapters, RowCall};
pub use leases::{RegistrationLease, StageRefusal, StagedRegistration};
pub use own::{hirsel_core_place_enter, hirsel_core_place_leave};

/// Runner's record on one Execution, made at its first use: the serving
/// startup, the installed generations of a hosted Place, and the tables of the
/// Places a Program started itself.
#[derive(Default)]
pub(crate) struct Runner {
    pub(crate) startup: std::sync::OnceLock<std::sync::Arc<ServingStartup>>,
    factory: std::sync::OnceLock<FactoryEntry>,
    install: std::sync::OnceLock<ClassInstall>,
    prepare_fields: std::sync::OnceLock<Box<[u8]>>,
    generations: leases::Generations,
    adopted: std::sync::OnceLock<Box<adopted::Directory>>,
    own: std::sync::OnceLock<Arc<own::Table>>,
}

impl Runner {
    fn adopted(&self) -> &adopted::Directory {
        self.adopted.get_or_init(Default::default)
    }
}

#[expect(
    clippy::expect_used,
    reason = "only Runner records an Execution's record"
)]
pub(crate) fn runner(execution: &Execution) -> &Runner {
    execution
        .record_or(|| std::sync::Arc::new(Runner::default()))
        .downcast_ref()
        .expect("the Execution's record is Runner's")
}

/// Runner's record, if this Execution ever served, installed or adopted.
#[inline]
pub(crate) fn installed(execution: &Execution) -> Option<&Runner> {
    execution.record()?.downcast_ref()
}

/// Reads back the startup resources this runtime installed on an Execution.
pub trait ServingExecution {
    /// Bind one launcher supply before activation.
    fn install_serving_startup(&self, startup: Arc<ServingStartup>) -> io::Result<()>;
    fn serving_startup(&self) -> Option<&ServingStartup>;
}
impl ServingExecution for Execution {
    fn install_serving_startup(&self, startup: Arc<ServingStartup>) -> io::Result<()> {
        if startup.bound.swap(true, Ordering::AcqRel) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        runner(self)
            .startup
            .set(startup)
            .map_err(|_| io::ErrorKind::AlreadyExists.into())
    }

    fn serving_startup(&self) -> Option<&ServingStartup> {
        let runner = installed(self)?;
        runner.startup.get().map(Arc::as_ref)
    }
}

const RESERVED: u8 = 0;
const READY: u8 = 1;
const ISSUED: u8 = 2;
const RETIRED: u8 = 3;

struct FactoryEntry {
    id: u64,
    state: AtomicU8,
}

/// Held by the launcher across activation. Dropping it on refusal leaves the
/// entry permanently inaccessible, even to a second launch on this Execution.
pub struct ServingFactory(u64);

impl ServingFactory {
    pub(crate) unsafe fn reserve(
        execution: &Execution,
        config: &hirsel_rt_kernel::process::Config,
        taped: bool,
    ) -> io::Result<Self> {
        let denied = io::ErrorKind::PermissionDenied;
        let startup = execution.serving_startup().ok_or(denied)?;
        // SAFETY: the owner pins the launch metadata and capability table.
        let launch = unsafe { config.launch.as_ref() }.ok_or(denied)?;
        if startup.role == StartupRole::Prepare
            || !startup.serves_front()
            || startup.generation == 0
            || startup.generation != launch.serving_generation()
            || launch.is_describe()
            // Preview, Prepare, child Install, Store maintenance, predecessor Install.
            || [6, 9, 15, 20, 21]
                .iter()
                .any(|&field| launch.word(field, 0) != 0)
            || startup.serving_fields.as_ref() != launch.serving_fields()
            || (!taped
                && (!unsafe { startup.valid_scratch(config) }
                    || startup.front.lock().map_err(|_| denied)?.is_none()
                    || startup.control.lock().map_err(|_| denied)?.is_none()))
        {
            return Err(denied.into());
        }
        // IDs never alias ordinary grant indices, including across allocator reuse.
        static NEXT: AtomicU64 = AtomicU64::new(1 << 62);
        let id = NEXT
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |n| {
                (n < (1 << 63) - 1).then_some(n + 1)
            })
            .map_err(|_| io::ErrorKind::StorageFull)?;
        let slot = &runner(execution).factory;
        slot.set(FactoryEntry {
            id,
            state: RESERVED.into(),
        })
        .map_err(|_| io::ErrorKind::AlreadyExists)?;
        Ok(Self(id))
    }

    pub fn ready(self, execution: &Execution) -> io::Result<()> {
        let entry = installed(execution)
            .and_then(|r| r.factory.get())
            .filter(|e| e.id == self.0)
            .ok_or(io::ErrorKind::PermissionDenied)?;
        entry
            .state
            .compare_exchange(RESERVED, READY, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| io::ErrorKind::AlreadyExists)?;
        Ok(())
    }
}

unsafe fn factory(context: &Context) -> Option<(&ServingStartup, &FactoryEntry)> {
    let execution = owner(context)?;
    let startup = execution.serving_startup()?;
    // SAFETY: the active task pins its Config and immutable launch metadata.
    let launch = unsafe { context.run.as_ref()?.launch.as_ref()? };
    if launch.serving_generation() != startup.generation {
        return None;
    }
    Some((startup, installed(execution)?.factory.get()?))
}

/// # Safety
/// The linked factory thunk passes its live context and checked entry role.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_serving_entry(context: *const Context, role: u64) -> u64 {
    if role != 4 {
        return 0;
    }
    let Some((_, entry)) = (unsafe { factory(&*context) }) else {
        return 0;
    };
    if entry
        .state
        .compare_exchange(READY, ISSUED, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        entry.id
    } else {
        0
    }
}

/// # Safety
/// The calling task pins its context, configuration and serving grants.
pub unsafe fn serving_input<'a>(context: *const Context, entry: u64) -> Option<&'a ServingStartup> {
    let (startup, issued) = unsafe { factory(&*context) }?;
    (entry == issued.id && issued.state.load(Ordering::Acquire) == ISSUED).then_some(startup)
}

/// # Safety
/// The checked Prepare entry pins its context and host files.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_prepare_session(context: *mut Context) -> u64 {
    let Some(startup) = owner(unsafe { &*context })
        .and_then(ServingExecution::serving_startup)
        .filter(|s| s.role == StartupRole::Prepare)
    else {
        return 0;
    };
    let Ok(Some(fd)) = startup.take_control() else {
        return 0;
    };
    unsafe { crate::os_net::adopt_socket((*context).host_files.open(), fd) }
        .unwrap_or_else(|_| hirsel_rt_kernel::run_stop::stop_static(b"HostHandles"))
}

/// # Safety
/// The active worker pins the context and owns the fresh view carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_serving_fields(
    context: *const Context,
    output: *mut hirsel_rt_kernel::provider::Buffer,
    entry: u64,
) {
    let fields =
        unsafe { serving_input(context, entry) }.map_or(&[][..], |s| s.take_serving_fields());
    unsafe {
        *output = hirsel_rt_kernel::provider::Buffer {
            data: fields.as_ptr().cast_mut(),
            len: fields.len(),
            capacity: 0,
        }
    }
}

/// Set the private fields before the one-shot Prepare entry runs.
pub fn bind_prepare_fields(
    execution: &Execution,
    launch: &hirsel_core_ids::launch::Metadata,
) -> io::Result<()> {
    let fields = launch.prepare_fields().ok_or(io::ErrorKind::InvalidInput)?;
    runner(execution)
        .prepare_fields
        .set(fields.into_boxed_slice())
        .map_err(|_| io::ErrorKind::AlreadyExists.into())
}

/// # Safety
/// `context` is live and `output` is writable, aligned storage for a fresh
/// buffer carrier. The returned bytes borrow the context's Execution.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_prepare_fields(
    context: *const Context,
    output: *mut hirsel_rt_kernel::provider::Buffer,
) {
    // SAFETY: the checked caller pins the context through this call.
    let fields = owner(unsafe { &*context })
        .and_then(installed)
        .and_then(|runner| runner.prepare_fields.get())
        .map_or(&[][..], Box::as_ref);
    // SAFETY: the caller supplied a fresh carrier for a borrowed view.
    unsafe {
        output.write(hirsel_rt_kernel::provider::Buffer {
            data: fields.as_ptr().cast_mut(),
            len: fields.len(),
            capacity: 0,
        });
    }
}

/// Candidate and predecessor facts supplied by the supervisor of one cold Install.
pub struct ClassInstallInput {
    pub digest: ContentHash,
    pub factory_revision: ContentHash,
    pub target: String,
    pub allowance: u64,
    pub store_id: (u64, u64),
    pub claim: Vec<u8>,
    pub retention: Vec<u8>,
    pub predecessor_activation: u64,
    pub predecessor_binding: ContentHash,
    pub candidate_binding: ContentHash,
}

/// The view remains live until this Execution retires. Only its owner harvests the answer.
pub struct ClassInstall {
    fields: Box<[u8]>,
    reply_max: usize,
    reply: std::sync::OnceLock<Box<[u8]>>,
    invalid_reply: std::sync::atomic::AtomicBool,
}

impl ClassInstall {
    pub fn bind(
        execution: &Execution,
        input: ClassInstallInput,
        reply_max: usize,
    ) -> io::Result<&Self> {
        use hirsel_core_ids::launch::Metadata;
        let mut fields =
            Metadata::embedded(Some(input.digest.0), &input.target, input.allowance, false)
                .with_launch_identity(Some(input.factory_revision.0), true)
                .with_store_id(Some(input.store_id))
                .with_move_envelope(input.claim)
                .with_retention(input.retention)
                .serving_fields();
        fields.extend_from_slice(&input.predecessor_activation.to_le_bytes());
        for binding in [input.predecessor_binding, input.candidate_binding] {
            fields.extend_from_slice(&32u32.to_le_bytes());
            fields.extend_from_slice(&binding.0);
        }
        let slot = &runner(execution).install;
        slot.set(Self {
            fields: fields.into_boxed_slice(),
            reply_max,
            reply: Default::default(),
            invalid_reply: false.into(),
        })
        .map_err(|_| io::ErrorKind::AlreadyExists)?;
        #[expect(clippy::expect_used, reason = "set succeeded just above")]
        let installed = slot.get().expect("installed above");
        Ok(installed)
    }

    /// The supervisor reads this after all Units retire. A second or oversized
    /// write invalidates the first answer as well.
    pub fn answer(&self) -> Option<&[u8]> {
        (!self
            .invalid_reply
            .load(std::sync::atomic::Ordering::Acquire))
        .then(|| self.reply.get().map(Box::as_ref))
        .flatten()
    }
}

/// # Safety
/// The checked Runner lends its live context and a fresh view carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_class_install_fields(
    context: *const Context,
    output: *mut hirsel_rt_kernel::provider::Buffer,
) {
    let fields = owner(unsafe { &*context })
        .and_then(installed)
        .and_then(|runner| runner.install.get())
        .map_or(&[][..], |install| &install.fields);
    unsafe {
        output.write(hirsel_rt_kernel::provider::Buffer {
            data: fields.as_ptr().cast_mut(),
            len: fields.len(),
            capacity: 0,
        });
    }
}

/// # Safety
/// The checked Runner lends its live context and an immutable Bytes value for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_class_install_reply(
    context: *const Context,
    reply: *const hirsel_rt_kernel::provider::Buffer,
) -> bool {
    let Some(install) = owner(unsafe { &*context })
        .and_then(installed)
        .and_then(|runner| runner.install.get())
    else {
        return false;
    };
    let reply = unsafe { &*reply };
    if reply.len != 0 && reply.len <= install.reply_max && install.reply.get().is_none() {
        let bytes = unsafe { std::slice::from_raw_parts(reply.data, reply.len) };
        if install.reply.set(bytes.into()).is_ok() {
            return true;
        }
    }
    install
        .invalid_reply
        .store(true, std::sync::atomic::Ordering::Release);
    false
}

/// PACK-15 operand places lent by the checked Runner caller. The write call
/// record carries H by view even when H is empty or has a scalar native ABI.
pub enum RunnerOperands {
    Compute {
        arguments: *const c_void,
    },
    Granted {
        job: *mut c_void,
    },
    TransactLocal(WriteOperands),
    TransactServe(WriteOperands),
    TransactResume(WriteOperands),
    TransactTrigger(WriteOperands),
    TransactAttempt(WriteOperands),
    FencedAttempt(WriteOperands),
    Query {
        declarations: *const c_void,
        call: *const c_void,
    },
}

/// The common native operand layout of a Store draft call. The operation's
/// checked signature fixes the Hirsel type of the call record and result.
pub struct WriteOperands {
    pub draft: *mut c_void,
    pub indexes: *const c_void,
    pub call: *const c_void,
}

/// The root pins the callables and capture owners. A Query caller lends the
/// declarations from its own task and the row checks their registration.
pub trait Installed: Send + Sync {
    /// The closed return type of the handoff. The getter verifies it before writing.
    fn handoff(&self) -> (usize, ContentHash);

    /// Whether `witness`, the handoff a factory linked, is this registration's.
    fn admits(&self, witness: (usize, ContentHash)) -> bool {
        self.handoff() == witness
    }

    /// # Safety
    /// The caller owns an uninitialized place of the checked output type. Exactly
    /// one call can move the registration's task owners into it.
    unsafe fn take(&self, context: *mut Context, out: *mut c_void, handle: u64) -> u8;

    /// # Safety
    /// The typed Runner call owns the output and lends the operands with the
    /// modes of its checked adapter. The implementation checks the handle,
    /// slot and operation before entering that adapter.
    unsafe fn invoke(
        &self,
        execution: &Execution,
        context: *mut Context,
        out: *mut c_void,
        slot: u64,
        operands: RunnerOperands,
    ) -> u8;
}

fn owner(context: &Context) -> Option<&Execution> {
    hirsel_rt_kernel::run_stop::current_execution()
        .filter(|execution| execution.owns_context(context))
}

/// Raise the checked Runner refusal on the calling task.
///
/// # Safety
/// The context belongs to the active task.
pub unsafe fn no_entry(context: *mut Context) -> u8 {
    let message = b"NoEntry";
    // A zero capacity denotes static text. The current task owns its cause cell.
    unsafe {
        hirsel_rt_kernel::object_abi::hirsel_core_raise_string(
            context,
            0,
            message.as_ptr().cast_mut(),
            message.len() as u64,
            0,
        );
    }
    1
}

/// # Safety
/// The checked Runner supplies its fresh output place and its closed type hash.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_installed_bindings(
    context: *mut Context,
    out: *mut c_void,
    entry: u64,
    descriptor: usize,
    a: u64,
    b: u64,
    c: u64,
    d: u64,
) -> u8 {
    if unsafe { serving_input(context, entry) }.is_none() {
        return unsafe { no_entry(context) };
    }
    unsafe { take_bindings(context, out, false, descriptor, [a, b, c, d]) }
}

/// # Safety
/// Runner supplies the checked handoff of the candidate staged by this host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_staged_bindings(
    context: *mut Context,
    out: *mut c_void,
    descriptor: usize,
    a: u64,
    b: u64,
    c: u64,
    d: u64,
) -> u8 {
    unsafe { take_bindings(context, out, true, descriptor, [a, b, c, d]) }
}

unsafe fn take_bindings(
    context: *mut Context,
    out: *mut c_void,
    staged: bool,
    descriptor: usize,
    words: [u64; 4],
) -> u8 {
    let Some(execution) = owner(unsafe { &*context }) else {
        return unsafe { no_entry(context) };
    };
    #[expect(clippy::unwrap_used, reason = "four u64 words are 32 bytes")]
    let hash = words
        .map(u64::to_le_bytes)
        .as_flattened()
        .try_into()
        .unwrap();
    let status = unsafe {
        leases::take(
            execution,
            context,
            out,
            (descriptor, ContentHash(hash)),
            staged,
        )
    };
    if status == 0 && hirsel_rt_kernel::wake_phases::enabled() {
        let key = Some(std::ptr::from_ref(execution) as usize);
        hirsel_rt_kernel::wake_phases::record_phase_once(key, "activation_bound");
        hirsel_rt_kernel::wake_phases::record_phase_once(key, "runner_bindings_taken");
    }
    status
}

unsafe fn invoke(
    context: *mut Context,
    out: *mut c_void,
    handle: u64,
    slot: u64,
    operands: RunnerOperands,
) -> u8 {
    let Some(execution) = owner(unsafe { &*context }) else {
        return unsafe { no_entry(context) };
    };
    if execution
        .serving_startup()
        .is_some_and(ServingStartup::reader)
        && !matches!(
            operands,
            RunnerOperands::Query { .. } | RunnerOperands::Compute { .. }
        )
    {
        return unsafe { no_entry(context) };
    }
    if handle & adopted::ADOPTED != 0 {
        let table = installed(execution).and_then(|runner| runner.adopted.get()?.find(handle));
        return match table {
            // SAFETY: the task that adopted the table holds it through this call.
            Some(table) => unsafe { (*table).invoke(context, out, slot, operands) },
            None => unsafe { no_entry(context) },
        };
    }
    let Some(installed) = leases::dispatch(
        execution,
        handle,
        matches!(operands, RunnerOperands::Granted { .. }),
    ) else {
        return unsafe { no_entry(context) };
    };
    unsafe { (&*installed).invoke(execution, context, out, slot, operands) }
}

/// Adopt the registered table of a Place this Program starts, and write its
/// handle. The table's rows then answer the Runner calls that name the handle.
///
/// # Safety
/// The linked Runner supplies its `BoundTable`, that table's `fact` descriptor
/// and a place for the handle, and holds the table until it releases the handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_adopt_bindings(
    context: *mut Context,
    out: *mut u64,
    table: u64,
    fact: u64,
) -> u8 {
    let Some(execution) = owner(unsafe { &*context }) else {
        return unsafe { no_entry(context) };
    };
    unsafe { adopted::adopt(execution, context, out, table as *const u8, fact) }
}

/// Forget a handle: an adopted table, or the draining generation of this
/// resident head, which the host then reaps. A handle this Execution does not
/// hold is ignored.
///
/// # Safety
/// The context belongs to the active task, and no task can still call the handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_release_bindings(context: *mut Context, handle: u64) {
    let Some(execution) = owner(unsafe { &*context }) else {
        return;
    };
    if handle & adopted::ADOPTED == 0 {
        return leases::retire(execution, handle);
    }
    if let Some(directory) = installed(execution).and_then(|runner| runner.adopted.get()) {
        directory.release(handle);
    }
}

macro_rules! runner_call {
    ($name:ident ($($arg:ident : $ty:ty),+) => $operands:expr) => {
        /// # Safety
        /// The admitted Runner supplies the operand places in this operation's checked ABI.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $name(context: *mut Context, out: *mut c_void, handle: u64, slot: u64,
            $($arg: $ty),+) -> u8 {
            unsafe { invoke(context, out, handle, slot, $operands) }
        }
    };
}

runner_call!(hirsel_core_runner_compute(arguments: *const c_void) => RunnerOperands::Compute { arguments });
runner_call!(hirsel_core_runner_granted(job: *mut c_void) => RunnerOperands::Granted { job });
runner_call!(hirsel_core_runner_query(declarations: *const c_void, call: *const c_void) => RunnerOperands::Query { declarations, call });
runner_call!(hirsel_core_runner_transact_local(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::TransactLocal(WriteOperands {draft, indexes, call}));
runner_call!(hirsel_core_runner_transact_serve(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::TransactServe(WriteOperands {draft, indexes, call}));
runner_call!(hirsel_core_runner_transact_resume(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::TransactResume(WriteOperands {draft, indexes, call}));
runner_call!(hirsel_core_runner_transact_trigger(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::TransactTrigger(WriteOperands {draft, indexes, call}));
runner_call!(hirsel_core_runner_transact_attempt(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::TransactAttempt(WriteOperands {draft, indexes, call}));
runner_call!(hirsel_core_runner_fenced_attempt(draft: *mut c_void, indexes: *const c_void, call: *const c_void) =>
    RunnerOperands::FencedAttempt(WriteOperands {draft, indexes, call}));

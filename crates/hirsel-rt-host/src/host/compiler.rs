//! Each designation has a funded helper pool and a bounded FIFO. Only owned
//! input and completion state cross to helpers. The task owns its reply.
use crate::entry::{
    CompilerBinding, CompilerMethods, CompilerOperations, GrantKind, hirsel_core_entry_grant,
};
use crate::provider::{COMPILER_CHECK_LIBRARY_INPUT, COMPILER_LIBRARY_PIPE};
use hirsel_rt_kernel::provider::{Outcome, Request, STEP_PENDING, Step};
use hirsel_rt_kernel::{process::View, tasks::Outside};
use hirsel_rt_reactor::LibraryInputSocket;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicBool, Ordering},
};

type Answer = (u64, Vec<u8>);

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[repr(C)]
#[derive(Default)]
pub struct Call {
    pub reply: Vec<u8>,
    pub(crate) loader: u64,
    pub(crate) source: Option<(View, u64)>,
    receiver: Option<LibraryReceiver>,
    pub pending: Option<Arc<Completion>>,
}

impl Call {
    /// # Safety
    /// The caller pins and serializes the Unit table during provider issue.
    pub unsafe fn library_input(sockets: *mut hirsel_rt_reactor::Sockets, key: u64) -> Self {
        Self {
            receiver: Some(LibraryReceiver { sockets, key }),
            ..Self::default()
        }
    }
}

#[cfg(feature = "unit-check")]
/// # Safety
/// `handle` names a live native Compiler binding.
pub unsafe fn queue_usage(handle: u64) -> (usize, u64) {
    let binding = unsafe { &*(handle as *const Binding) };
    let queue = lock(&binding.lane.queue);
    (queue.admitted, queue.bytes)
}

/// The Unit retains this key until successful job admission.
struct LibraryReceiver {
    sockets: *mut hirsel_rt_reactor::Sockets,
    key: u64,
}

/// An admitted task can disappear with its whole stack at generation end.
pub(crate) struct StagedCall(pub(crate) Call);

impl Drop for StagedCall {
    fn drop(&mut self) {
        self.0.cancel_pending();
    }
}

pub struct Completion {
    lane: Weak<Lane>,
    charge: u64,
    cancelled: AtomicBool,
    state: Mutex<(Option<Outside>, Option<Answer>)>,
}

impl Drop for Completion {
    fn drop(&mut self) {
        if let Some(lane) = self.lane.upgrade() {
            let mut queue = lock(&lane.queue);
            queue.bytes -= self.charge;
            queue.admitted -= 1;
        }
    }
}

struct Job {
    loader: u64,
    operation: u8,
    token: u64,
    input: Vec<u8>,
    source: Option<(Vec<u8>, u64)>,
    receiver: Option<LibraryInputSocket>,
    completion: Arc<Completion>,
}

#[derive(Default)]
struct Queue {
    helpers: usize,
    admitted: usize,
    bytes: u64,
    jobs: VecDeque<Job>,
}

struct Lane {
    workers: usize,
    seats: usize,
    input_allowance: u64,
    reply_allowance: u64,
    queue: Mutex<Queue>,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    service: hirsel_compiler::grant::Designation,
}

struct Binding {
    lane: Arc<Lane>,
    operations: &'static CompilerOperations,
}

// Only the receiver link supplies the expected immutable grant address.
// SAFETY: the OS launch pins the context, capability table and binding.
#[unsafe(no_mangle)]
unsafe extern "C" fn __hirsel_compiler_bound_to_v1(
    context: *const hirsel_rt_kernel::Context,
    compiler: u64,
    stdin: u64,
    expected: *const CompilerOperations,
) -> bool {
    unsafe {
        let run = (*context).run;
        if run.is_null()
            || compiler == 0
            || stdin == 0
            || hirsel_core_entry_grant(run, GrantKind::Compiler as u8, 0) != compiler
            || hirsel_core_entry_grant(run, GrantKind::Stdin as u8, 0) != stdin
        {
            return false;
        }
        let grant = &*(*run).capabilities.add(compiler as usize - 1);
        let input = &*(*run).capabilities.add(stdin as usize - 1);
        let provider = grant.provider.as_ref();
        grant.provider == (*run).provider
            && input.provider == grant.provider
            && input.handle != 0
            && provider.is_some_and(crate::os::is_os_provider)
            && !crate::net::recording_active(provider)
            && (grant.handle as *const Binding)
                .as_ref()
                .is_some_and(|binding| std::ptr::eq(binding.operations, expected))
    }
}

unsafe extern "C" {
    static hirsel_core_os_compiler_ops: CompilerOperations;
}

pub const fn operations() -> &'static CompilerOperations {
    // SAFETY: the independent grant member owns this immutable table.
    unsafe { &hirsel_core_os_compiler_ops }
}

#[cfg(target_vendor = "apple")]
core::arch::global_asm!(
    ".private_extern ___hirsel_compiler_methods\n.private_extern ___hirsel_compiler_bound_to_v1"
);
#[cfg(not(target_vendor = "apple"))]
core::arch::global_asm!(".hidden __hirsel_compiler_methods\n.hidden __hirsel_compiler_bound_to_v1");

#[unsafe(export_name = "__hirsel_compiler_methods")]
static METHODS: CompilerMethods = CompilerMethods {
    bind,
    step: |request, token, issue| unsafe {
        if issue {
            hirsel_rt_kernel::tasks::on_host_stack(
                false,
                #[cfg(feature = "prof")]
                request.site,
                || step(request, token, true),
            )
        } else {
            step(request, token, false)
        }
    },
    abort,
};

fn bind(
    worker: PathBuf,
    file: Option<&std::path::Path>,
    assignments: &[&str],
    operations: &'static CompilerOperations,
) -> std::io::Result<CompilerBinding> {
    #[cfg(target_os = "ios")]
    {
        let _ = (worker, file, assignments, operations);
        Err(std::io::Error::other(
            "compiler workers are unavailable on iOS",
        ))
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let memory = hirsel_rt_kernel::host::envelope::HostEnvelope::observe()?
            .memory_limit
            .unwrap_or(isize::MAX as u64);
        let settings = hirsel_compiler::GrantSettings::read(file, assignments, memory)
            .map_err(std::io::Error::other)?;
        let lane = Arc::new(Lane {
            queue: Mutex::default(),
            workers: settings.workers,
            seats: settings.workers + settings.queue,
            input_allowance: settings.input_allowance,
            // An evaluate reply is its tag, its steps and the output.
            reply_allowance: settings
                .check
                .output_bytes
                .max(settings.check.diagnostics_bytes as u64)
                .max(settings.evaluate.bytes.saturating_add(9)),
            service: hirsel_compiler::grant::Designation::with_pins(
                worker,
                settings,
                operations.source_pin,
                operations.guest_pin,
            ),
        });
        let binding = Box::new(Binding { lane, operations });
        Ok(CompilerBinding {
            handle: std::ptr::from_ref(&*binding) as u64,
            _owner: binding,
        })
    }
}

impl Lane {
    fn submit(
        self: &Arc<Self>,
        operation: u8,
        token: u64,
        input: &[u8],
        source: Option<(&[u8], u64)>,
        call: &mut Call,
    ) -> Result<(), Answer> {
        let input_charge = (input.len() as u64)
            .checked_add(source.map_or(0, |(path, _)| path.len() as u64))
            .ok_or((6, Vec::new()))?;
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        let input_charge = if operation == COMPILER_CHECK_LIBRARY_INPUT {
            self.service.admit_library_input(input)?
        } else {
            if operation == crate::provider::ADMIT_MODULE {
                if input.len() != 64 {
                    return Err((1, Vec::new()));
                }
            } else if operation == crate::provider::COMPILE_MODULE {
                self.service.admit_module_input(input.len())?;
            } else if operation == crate::provider::COMPILER_EVALUATE {
                self.service.admit_evaluate_input(input)?;
            } else if source.is_none() && input.is_empty() {
                return Err(self.service.input_limits());
            } else {
                self.service.admit(input, source.map(|(path, _)| path))?;
            }
            input_charge
        };
        let charge = input_charge
            .checked_add(self.reply_allowance)
            .ok_or((6, Vec::new()))?;
        {
            let mut q = lock(&self.queue);
            if q.admitted == self.seats {
                return Err((8, Vec::new()));
            }
            if charge > self.input_allowance - q.bytes {
                return Err((6, Vec::new()));
            }
            q.bytes += charge;
            q.admitted += 1;
        }
        let completion = Arc::new(Completion {
            lane: Arc::downgrade(self),
            charge,
            cancelled: AtomicBool::new(false),
            state: Mutex::new((Some(Outside::begin()), None)),
        });
        let receiver = if operation == COMPILER_CHECK_LIBRARY_INPUT {
            let handle = call.receiver.take().ok_or((1, Vec::new()))?;
            // SAFETY: only the issuing task accesses its pinned table. On failure
            // the caller retires the key if the Unit still owns it.
            Some(
                unsafe { (&mut *handle.sockets).take_library_receiver(handle.key) }
                    .map_err(|error| (1, error.to_string().into_bytes()))?,
            )
        } else {
            None
        };
        let input = input.to_vec();
        let source = source.map(|(path, limit)| (path.to_vec(), limit));
        let mut q = lock(&self.queue);
        if q.helpers < self.workers {
            let lane = self.clone();
            std::thread::Builder::new()
                .name("hirsel-compiler".into())
                .spawn(move || lane.work())
                .map_err(|e| (9, e.to_string().into_bytes()))?;
            q.helpers += 1;
        }
        q.jobs.push_back(Job {
            loader: call.loader,
            operation,
            token,
            input,
            source,
            receiver,
            completion: completion.clone(),
        });
        call.pending = Some(completion);
        Ok(())
    }

    fn work(&self) {
        loop {
            let job = {
                let mut q = lock(&self.queue);
                let Some(job) = q.jobs.pop_front() else {
                    q.helpers -= 1;
                    return;
                };
                job
            };
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            let answer = if let Some(receiver) = job.receiver {
                receiver.run(|stream| {
                    self.service.run_library_input_admitted(
                        &job.input,
                        stream,
                        &job.completion.cancelled,
                    )
                })
            } else {
                match job.source {
                    Some((path, limit)) => self.service.read_source_cancellable(
                        &job.input,
                        &path,
                        limit,
                        &job.completion.cancelled,
                    ),
                    None if job.operation == crate::provider::ADMIT_MODULE => {
                        admit_compiled(&self.service, job.loader, &job.input)
                    }
                    None if job.operation == crate::provider::COMPILE_MODULE => self
                        .service
                        .compile_module(&job.input, &job.completion.cancelled),
                    None if job.operation == crate::provider::COMPILER_EVALUATE => {
                        self.service.evaluate(&job.input, &job.completion.cancelled)
                    }
                    None => self
                        .service
                        .run_admitted(&job.input, &job.completion.cancelled),
                }
            };
            #[cfg(target_os = "ios")]
            let answer = {
                drop((job.input, job.source));
                (9, b"compiler workers are unavailable on iOS".to_vec())
            };
            let mut state = lock(&job.completion.state);
            if let Some(waiter) = state.0.take() {
                state.1 = Some(answer);
                waiter.complete(job.token);
            }
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn admit_compiled(
    issuer: &hirsel_compiler::grant::Designation,
    loader: u64,
    binding: &[u8],
) -> Answer {
    use hirsel_core_ids::ContentHash;
    use std::io::Read;
    let ([key, digest], []) = binding.as_chunks::<32>() else {
        return (1, Vec::new());
    };
    let (key, digest) = (ContentHash(*key), ContentHash(*digest));
    let Some(ops) = hirsel_rt_kernel::code::ops() else {
        return (9, Vec::new());
    };
    let mut file = match issuer.admitted_module(key, digest) {
        Ok(Some(file)) => file,
        Ok(None) => return (1, Vec::new()),
        Err(error) => return (9, error.to_string().into_bytes()),
    };
    let mut bytes = Vec::new();
    if let Err(error) = file.read_to_end(&mut bytes) {
        return (9, error.to_string().into_bytes());
    }
    (u64::from(!(ops.admit_module)(loader, &bytes)), Vec::new())
}

/// The adapter pins Call until delivery or abort. Helpers never borrow it.
pub(crate) unsafe fn step(row: &mut Request, token: u64, first: bool) -> Step {
    if row.operation == COMPILER_LIBRARY_PIPE {
        let outcome = if row.handle == 0 {
            Err(std::io::Error::from_raw_os_error(libc::EACCES))
        } else {
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            {
                // SAFETY: the pipe adapter pins the issuing Unit's socket table.
                unsafe { &mut *row.path.cast_mut().cast::<hirsel_rt_reactor::Sockets>() }
                    .library_pipe()
            }
            #[cfg(target_os = "ios")]
            Err::<(u64, u64), _>(std::io::Error::from_raw_os_error(libc::ENOTSUP))
        };
        return Step {
            outcome: match outcome {
                Ok((value, written)) => Outcome {
                    value,
                    written,
                    ..Outcome::default()
                },
                Err(error) => Outcome {
                    error: hirsel_rt_kernel::provider::IoError::from_errno(
                        error.raw_os_error().unwrap_or(libc::EIO),
                    ),
                    ..Outcome::default()
                },
            },
            ..Step::default()
        };
    }
    let call = unsafe { &mut *row.path.cast_mut().cast::<Call>() };
    let binding = unsafe { (row.handle as *const Binding).as_ref() };
    let answer = if let Some(binding) = binding {
        if first {
            // SAFETY: the provider pins both views until delivery or abort.
            let input = unsafe {
                crate::entry::bytes(View {
                    data: row.buffer.data,
                    len: row.buffer.len,
                })
            };
            let source = call
                .source
                .map(|(path, limit)| (unsafe { crate::entry::bytes(path) }, limit));
            binding
                .lane
                .submit(row.operation, token, input, source, call)
                .err()
        } else {
            let pending = call
                .pending
                .as_ref()
                .expect("resuming an issued Compiler call");
            lock(&pending.state).1.take()
        }
    } else {
        Some((9, b"compiler worker was not designated".to_vec()))
    };
    let mut result = Step::default();
    if let Some((value, reply)) = answer {
        call.reply = reply;
        call.pending = None;
        result.outcome.value = value;
    } else {
        result.kind = STEP_PENDING;
    }
    result
}

pub(crate) unsafe fn abort(row: &mut Request) -> Outcome {
    let call = unsafe { &mut *row.path.cast_mut().cast::<Call>() };
    call.cancel_pending();
    hirsel_rt_kernel::provider::Outcome::CANCELLED
}

impl Call {
    fn cancel_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.cancelled.store(true, Ordering::Release);
            lock(&pending.state).0.take();
            let Some(lane) = pending.lane.upgrade() else {
                return;
            };
            let mut q = lock(&lane.queue);
            if let Some(index) = q
                .jobs
                .iter()
                .position(|job| Arc::ptr_eq(&job.completion, &pending))
            {
                let removed = q.jobs.remove(index);
                drop(q);
                drop(removed);
            }
        }
    }
}

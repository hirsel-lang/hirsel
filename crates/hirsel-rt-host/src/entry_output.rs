//! Dedicated startup for a checked standalone entry with only Args and output streams.
use super::*;
use hirsel_rt_kernel::abi_sites::SourceTable;

#[cfg_attr(hirsel_runtime_size, optimize(size))]
pub(super) unsafe fn open(
    input: &OsConfig,
    scope: Scope<'_>,
) -> Result<Box<OsProcess>, StartupError> {
    let Scope {
        args,
        describe: describe_mode,
        launch,
        terminal,
        stdout,
        stderr,
        describe_out,
        ..
    } = scope;
    // SAFETY: the linker supplies the requirements of this output-only entry.
    let requirements = unsafe { startup::requirements(input, describe_mode)? };
    let mut os = Box::new(OsProvider::from_streams(stdout, stderr));
    let provider = Box::new(os.output_provider());
    let provider_pointer = &*provider as *const Provider;
    let mut metadata = Vec::new();
    if describe_mode {
        for requirement in requirements {
            if !requirement.is(GrantKind::Args) {
                metadata.push(Grant {
                    kind: requirement.kind,
                    provider: provider_pointer,
                    handle: 0,
                    terminal: false,
                });
            }
        }
    } else {
        for (kind, terminal) in [
            (GrantKind::Stdout, terminal[1]),
            (GrantKind::Stderr, terminal[2]),
        ] {
            if input.grant_mask & kind.bit() != 0 {
                metadata.push(Grant {
                    kind: kind as u8,
                    provider: provider_pointer,
                    handle: 0,
                    terminal,
                });
            }
        }
    }
    metadata.push(Grant {
        kind: GrantKind::Args as u8,
        provider: provider_pointer,
        handle: 0,
        terminal: false,
    });
    let metadata = metadata.into_boxed_slice();
    let views = args
        .iter()
        .map(|arg| Buffer {
            data: arg.as_ptr().cast_mut(),
            len: arg.len(),
            capacity: 0,
        })
        .collect::<Vec<_>>();
    let config = Config {
        root_limit: input.root_limit,
        args: views.as_ptr(),
        args_len: views.len(),
        grants: std::ptr::null(),
        grants_len: 0,
        provider: provider_pointer,
        state: std::ptr::null_mut(),
        diagnostic,
        describe: Some(describe),
        scheduler: hirsel_rt_kernel::tasks::SchedulerProvider::default(),
        stop_fd: os.stderr_fd(),
        capabilities: metadata.as_ptr(),
        capabilities_len: metadata.len(),
        close_grants: Some(close_grants),
        launch: &*launch,
        describe_output: Some(describe_output),
    };
    let mut process = Box::new(OsProcess {
        sources: std::ptr::null(),
        os: Some(os),
        _provider: provider,
        _stop: None,
        _args: args,
        _carriers: views,
        _metadata: metadata,
        _cores: None,
        _net_rules: None,
        secrets: Bindings::default(),
        _creds: Bindings::default(),
        _env: None,
        _compiler: None,
        _places: None,
        _exec: None,
        stdin: None,
        grants: Vec::with_capacity(requirements.len()),
        diagnostic: Vec::new(),
        config,
        _launch: launch,
        describe_out,
        #[cfg(hirsel_fault_laws)]
        fault_install: None,
        host: None,
    });
    process.bind_parameters::<true>(requirements, Vec::new(), describe_mode)?;
    process.config.grants = process.grants.as_ptr();
    process.config.grants_len = process.grants.len();
    process.config.state = (&mut *process as *mut OsProcess).cast();
    Ok(process)
}

/// # Safety
/// The native linker proves the image has only Args and output streams, no Place
/// or foreign launch, and no digest reader. Tables stay pinned through the run.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_os_run_output_streams(
    input: &OsConfig,
    names: *const View,
    sources: *const SourceTable,
    entry: Entry,
) -> u8 {
    let run = |input: *const OsConfig| {
        // SAFETY: the entry or startup fixture pins the configuration for the run.
        unsafe { run_output_streams(&*input, names, sources, entry) }
    };
    #[cfg(all(hirsel_fault_laws, feature = "testing"))]
    // SAFETY: the generated entry pins all launch inputs.
    if let Some(status) = unsafe { super::fixture::start(input, names, sources, entry, false, run) }
    {
        return status;
    }
    run(input)
}

unsafe fn run_output_streams(
    input: &OsConfig,
    names: *const View,
    sources: *const SourceTable,
    entry: Entry,
) -> u8 {
    #[cfg(feature = "prof")]
    let _profile = hirsel_rt_kernel::prof::Run::start();
    // A test harness can install a launch observer which reads all metadata.
    const OUTPUT_ONLY: bool = !cfg!(feature = "testing");
    // SAFETY: the generated entry supplies the immutable configuration and views.
    unsafe {
        run_with_sources_and_probe::<OUTPUT_ONLY>(
            input,
            names,
            sources,
            entry,
            |_, _| Err(std::io::Error::from(std::io::ErrorKind::Unsupported)),
            Metadata::source,
            |views| launch_options::parse::<OUTPUT_ONLY>(views, input),
            |config, entry| launch(config, entry),
        )
    }
}

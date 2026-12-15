use super::*;

unsafe extern "C" {
    pub fn hirsel_core_os_process_new(config: *const OsConfig) -> OpenProcess;
    pub fn hirsel_core_os_run(
        input: *const OsConfig,
        parameter_names: *const View,
        entry: Entry,
    ) -> u8;
}

#[cfg(target_vendor = "apple")]
core::arch::global_asm!(
    ".private_extern ___hirsel_default_process",
    ".private_extern ___hirsel_default_run"
);
#[cfg(not(target_vendor = "apple"))]
core::arch::global_asm!(
    ".hidden __hirsel_default_process",
    ".hidden __hirsel_default_run"
);

/// Create explicit grants and main's ordered u64 operand table. Copies valid
/// UTF-8 argv and pins paths/stream descriptors. Failure closes every prefix.
/// # Safety
/// Config/input tables are borrowed only for this call, with exact extents.
/// For a matching socket activation, call at process startup before other
/// threads can access the environment. The launcher transfers ownership of fd 3.
#[unsafe(export_name = "__hirsel_default_process")]
unsafe extern "C" fn default_process(
    config: *const OsConfig,
    compiler: *const CompilerOperations,
) -> OpenProcess {
    // SAFETY: constructor copies/pins all configuration before returning its owner.
    match unsafe {
        OsProcess::new(
            &(*config).with_default_operations(compiler),
            OsProvider::probe_directory,
            hirsel_rt_kernel::host::native_metadata,
        )
    } {
        Ok(process) => OpenProcess {
            process: Box::into_raw(process),
            error: IoError::OK,
        },
        Err(error) => OpenProcess {
            process: std::ptr::null_mut(),
            error: IoError::from_errno(error.into_io().raw_os_error().unwrap_or(libc::EIO)),
        },
    }
}

/// Create the OS process and run a named main, or report one PROG-3 not-started
/// line with status 103. Parameter names correspond to OsConfig.parameters.
/// # Safety
/// All input/name views remain borrowed for this call; entry follows the run ABI.
/// Matching socket activation has the same startup and fd ownership contract
/// as `hirsel_core_os_process_new`.
#[unsafe(export_name = "__hirsel_default_run")]
unsafe extern "C" fn default_run(
    compiler: *const CompilerOperations,
    input: *const OsConfig,
    parameter_names: *const View,
    entry: hirsel_rt_kernel::process::Entry,
) -> u8 {
    // SAFETY: constructor copies all configuration; entry and names are pinned by caller.
    unsafe {
        run_with_probe(
            &*input,
            parameter_names,
            entry,
            OsProvider::probe_directory,
            compiler,
        )
    }
}

/// # Safety
/// `names` points to one valid UTF-8 name `View` per main parameter, live through the run. Call
/// once, during process startup, before other threads read the environment.
pub unsafe fn run_with_probe(
    input: &OsConfig,
    names: *const View,
    entry: hirsel_rt_kernel::process::Entry,
    probe: impl FnOnce(&OsProvider, u64) -> io::Result<()>,
    compiler: *const CompilerOperations,
) -> u8 {
    // SAFETY: original entry supplies no source table.
    unsafe {
        let input = &input.with_default_operations(compiler);
        run_with_sources_and_probe::<false>(
            input,
            names,
            std::ptr::null(),
            entry,
            probe,
            hirsel_rt_kernel::host::native_metadata,
            |views| launch_options::parse::<false>(views, input),
            |config, entry| launch(config, entry),
        )
    }
}

use hirsel_cli_args::{CompilerOption as Opt, Request};
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};

#[cfg(target_arch = "aarch64")]
const HOST_TARGET: &str = "aarch64-unknown-linux-gnu";
#[cfg(not(target_arch = "aarch64"))]
const HOST_TARGET: &str = "x86_64-unknown-linux-gnu";

/// Dispatch a displaced CLI command directly to standalone native `hirsel`
/// (`libexec/hirsel/hirsel-native` in an installed toolchain, or the staged
/// `self-host` native binary in an uninstalled checkout).
///
/// Fails closed if the native binary is absent or fails generation verification;
/// there is no Rust command fallback.
pub(crate) fn run(args: &[String]) -> io::Result<i32> {
    run_with_input(args, None)
}

/// [`run`] with `input`, when given, as the native command's standard input.
pub(crate) fn run_with_input(args: &[String], input: Option<&[u8]>) -> io::Result<i32> {
    let exe = hirsel_host_tools::compiler_executable()?;
    if let Some(installed) = hirsel_core_driver::installation::Installed::discover(&exe)? {
        let helper = crate::installed_helper(&installed, "hirsel-native", "native CLI")?;
        let mut command = helper.command();
        command.args(args);
        let status = supervise(command, input);
        drop(helper);
        return status;
    }
    let path = dev_native_cli(&exe).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "native CLI binary `hirsel-native` is not staged; set HIRSEL_NATIVE_CLI or run `hirsel self-host stage`",
        )
    })?;
    #[expect(
        clippy::disallowed_methods,
        reason = "uninstalled development build dispatches directly to the staged native CLI"
    )]
    let mut command = Command::new(&path);
    command.args(args);
    supervise(command, input)
}

static CHILD: AtomicI32 = AtomicI32::new(0);
static PENDING: AtomicI32 = AtomicI32::new(0);
const FORWARDED: [libc::c_int; 4] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP, libc::SIGQUIT];

// A terminal's signals already reach the child through its foreground process
// group. A signal sent to this process alone would otherwise end it and leave
// the native child running without a parent to report its status.
extern "C" fn forward(signal: libc::c_int, info: *mut libc::siginfo_t, _: *mut libc::c_void) {
    // SAFETY: the kernel passes a valid siginfo to an SA_SIGINFO handler.
    if unsafe { (*info).si_code } > 0 {
        return;
    }
    match CHILD.load(Ordering::SeqCst) {
        // SAFETY: kill is async-signal-safe and the pid is this process's unreaped child.
        child if child > 0 => unsafe {
            libc::kill(child, signal);
        },
        _ => PENDING.store(signal, Ordering::SeqCst),
    }
}

/// Runs the native CLI as this process's only work: stop signals sent to this
/// process are passed to it, it dies with this process, and its status is
/// this process's status. `input`, when given, is written to its standard input.
fn supervise(mut command: Command, input: Option<&[u8]>) -> io::Result<i32> {
    hirsel_host_tools::die_with_parent(&mut command, libc::SIGTERM);
    for signal in FORWARDED {
        // SAFETY: the handler only reads atomics and calls kill; the action
        // is zero-initialised apart from the fields set here.
        unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = forward as *const () as libc::sighandler_t;
            action.sa_flags = libc::SA_SIGINFO | libc::SA_RESTART;
            libc::sigemptyset(&mut action.sa_mask);
            if libc::sigaction(signal, &action, std::ptr::null_mut()) != 0 {
                return Err(io::Error::last_os_error());
            }
        }
    }
    if input.is_some() {
        command.stdin(std::process::Stdio::piped());
    }
    let mut child = command.spawn()?;
    CHILD.store(child.id() as i32, Ordering::SeqCst);
    let pending = PENDING.swap(0, Ordering::SeqCst);
    if pending != 0 {
        // SAFETY: the pid is this process's unreaped child.
        unsafe { libc::kill(child.id() as libc::pid_t, pending) };
    }
    let written = match (input, child.stdin.take()) {
        (Some(input), Some(mut stdin)) => io::Write::write_all(&mut stdin, input),
        _ => Ok(()),
    };
    // Wait without reaping, so the forwarded pid cannot be reused before the
    // handler stops using it.
    loop {
        // SAFETY: waitid writes only the zeroed siginfo it is given.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: as above; the pid is this process's child.
        let waited = unsafe {
            libc::waitid(
                libc::P_PID,
                child.id() as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        if waited == 0 {
            break;
        }
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    CHILD.store(0, Ordering::SeqCst);
    let status = child.wait()?;
    // A command that refuses before reading all of its input closes the pipe.
    match written {
        Err(error) if error.kind() != io::ErrorKind::BrokenPipe => Err(error),
        _ => Ok(exit_code(status)),
    }
}

fn exit_code(status: std::process::ExitStatus) -> i32 {
    match status.code() {
        Some(code) => code,
        None => status.signal().map_or(1, |sig| 128 + sig),
    }
}

fn has_native_toolchain(binary: &Path) -> bool {
    binary.is_file()
        && binary
            .parent()
            .is_some_and(|dir| dir.join("toolchain/shell").is_file())
}

fn dev_native_cli(exe: &Path) -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("HIRSEL_NATIVE_CLI")
        && !explicit.is_empty()
    {
        let path = PathBuf::from(explicit);
        if path.is_file() {
            return Some(path);
        }
        return None;
    }
    let root = workspace_root(exe);
    if let Some(root) = &root {
        let staged = root.join("target/self-host-stage/hirsel");
        if has_native_toolchain(&staged) {
            return Some(staged);
        }
    }
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let caches: Vec<PathBuf> = [
        absolute("HIRSEL_CACHE_DIR"),
        absolute("XDG_CACHE_HOME").map(|path| path.join("hirsel")),
        absolute("HOME").map(|path| path.join(".cache/hirsel")),
        real_user_home().map(|path| path.join(".cache/hirsel")),
    ]
    .into_iter()
    .flatten()
    .collect();
    for cache in &caches {
        let candidate = cache.join("self-host/hirsel");
        if has_native_toolchain(&candidate) {
            return Some(candidate);
        }
    }
    if let Some(root) = root
        && let Ok(canon) = root.canonicalize()
    {
        let digest = hirsel_core_ids::hex::encode(&Sha256::digest(canon.as_os_str().as_bytes()));
        let suffix = Path::new("development-cli")
            .join(&digest[..32])
            .join("hirsel");
        for cache in &caches {
            let candidate = cache.join(&suffix);
            if has_native_toolchain(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

fn workspace_root(exe: &Path) -> Option<PathBuf> {
    let has_entry = |dir: &Path| dir.join("tools/self-hosting/prepared_cli.hirsel").is_file();
    for ancestor in exe.ancestors() {
        if has_entry(ancestor) {
            return Some(ancestor.to_path_buf());
        }
    }
    let manifest_root = Path::new(env!("CARGO_MANIFEST_DIR")).parent()?.parent()?;
    if has_entry(manifest_root) {
        return Some(manifest_root.to_path_buf());
    }
    None
}

fn real_user_home() -> Option<PathBuf> {
    // SAFETY: geteuid and getpwuid read the process's passwd entry without mutating caller memory.
    let pw = unsafe { libc::getpwuid(libc::geteuid()) };
    if pw.is_null() {
        return None;
    }
    // SAFETY: non-null passwd entry has a valid NUL-terminated pw_dir pointer.
    let dir = unsafe {
        let ptr = (*pw).pw_dir;
        if ptr.is_null() {
            return None;
        }
        std::ffi::CStr::from_ptr(ptr)
    };
    let path = PathBuf::from(std::ffi::OsStr::from_bytes(dir.to_bytes()));
    path.is_absolute().then_some(path)
}

fn is_relative_in_cwd(path: &str) -> bool {
    if path.is_empty() || path.contains('\0') || path.contains('\\') {
        return false;
    }
    let p = Path::new(path);
    if p.is_absolute() {
        return false;
    }
    p.components().all(|c| {
        !matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn is_host_target(target: &str) -> bool {
    target == HOST_TARGET
}

fn is_native_backend(value: &str) -> bool {
    matches!(value, "cranelift" | "llvm")
}

fn non_empty_env(name: &str) -> bool {
    std::env::var_os(name).is_some_and(|v| !v.is_empty())
}

fn has_rust_only_env() -> bool {
    use hirsel_core_ids::dev_diag::DevDiag;
    DevDiag::ForceIce.is_set()
        || DevDiag::TraceRequestPhases.is_set()
        || non_empty_env("HIRSEL_DIAGNOSTIC_PATHS")
        || non_empty_env("HIRSEL_LAW_REPORT")
        || non_empty_env("HIRSEL_TEST_COLLECT_VERDICTS")
        || non_empty_env("HIRSEL_PUBLISH_SOURCE_ROOT")
        || non_empty_env("HIRSEL_PUBLISH_EVIDENCE")
        || std::env::var_os(crate::NO_RESIDENT_VARIABLE).as_deref() == Some(OsStr::new("0"))
}

fn workspace_has_lock() -> bool {
    Path::new("hirsel.lock").is_file()
}

fn fixture_in_cwd(value: &str) -> bool {
    value
        .split_once('=')
        .is_some_and(|(_, dir)| is_relative_in_cwd(dir))
}

fn test_option_eligible(opt: &Opt) -> bool {
    match opt {
        Opt::ListTests
        | Opt::Json
        | Opt::Rerun
        | Opt::TestJobs(_)
        | Opt::TestTimeout(_)
        | Opt::Filter(_)
        | Opt::TestExact(_)
        | Opt::Release
        | Opt::Locked
        | Opt::Offline
        | Opt::Frozen => true,
        Opt::TestFixture(spec) => fixture_in_cwd(spec),
        Opt::Target(target) => is_host_target(target),
        Opt::Backend(b) | Opt::TestBackend(b) => is_native_backend(b),
        Opt::Emit(kind) => kind == "exe",
        Opt::PackageStore(path) => is_relative_in_cwd(path),
        _ => false,
    }
}

fn check_option_eligible(opt: &Opt) -> bool {
    match opt {
        Opt::Json | Opt::Workspace | Opt::Locked | Opt::Offline | Opt::Frozen => true,
        Opt::PackageStore(path) => is_relative_in_cwd(path),
        _ => false,
    }
}

pub(crate) fn watch_arm_eligible(request: &Request<Opt>) -> bool {
    !has_rust_only_env() && workspace_has_lock() && watch_request_eligible(request)
}

fn watch_request_eligible(request: &Request<Opt>) -> bool {
    if !request.arguments.is_empty()
        || !request.positional.as_deref().is_none_or(is_relative_in_cwd)
    {
        return false;
    }
    match request.command.name {
        "check" => request
            .options
            .iter()
            .all(|o| matches!(o, Opt::Watch) || check_option_eligible(o)),
        "test" => request
            .options
            .iter()
            .all(|o| matches!(o, Opt::Watch) || test_option_eligible(o)),
        _ => false,
    }
}

pub(crate) fn app_distribution_eligible(request: &Request<Opt>) -> bool {
    !has_rust_only_env() && app_distribution_request_eligible(request)
}

fn app_distribution_request_eligible(request: &Request<Opt>) -> bool {
    if !request.arguments.is_empty()
        || !request.positional.as_deref().is_none_or(is_relative_in_cwd)
    {
        return false;
    }
    match request.command.name {
        "pack" => request.options.iter().all(|o| match o {
            Opt::Output(path) | Opt::PackageStore(path) => is_relative_in_cwd(path),
            Opt::Locked | Opt::Offline | Opt::Frozen | Opt::Json => true,
            _ => false,
        }),
        "inspect" => request.options.iter().all(|o| match o {
            Opt::PackageStore(path) => is_relative_in_cwd(path),
            Opt::Locked | Opt::Offline | Opt::Frozen | Opt::Json => true,
            _ => false,
        }),
        _ => false,
    }
}

pub(crate) fn app_selected(request: &Request<Opt>) -> bool {
    if request
        .options
        .iter()
        .any(|o| matches!(o, Opt::DevMember(_)))
    {
        return true;
    }
    let target = Path::new(request.positional.as_deref().unwrap_or("."));
    if target.extension().is_some_and(|e| e == "hirsel") {
        target.is_file()
    } else {
        target.join("app.hirsel").is_file()
    }
}

pub(crate) fn app_cli_eligible(request: &Request<Opt>) -> bool {
    if has_rust_only_env() || !app_selected(request) {
        return false;
    }
    if request.command.name != "inspect" && !workspace_has_lock() {
        return false;
    }
    app_cli_request_eligible(request)
}

fn app_cli_request_eligible(request: &Request<Opt>) -> bool {
    if !request.positional.as_deref().is_none_or(is_relative_in_cwd) {
        return false;
    }
    if request.command.name != "run" && !request.arguments.is_empty() {
        return false;
    }
    match request.command.name {
        "inspect" => request.options.iter().all(|o| match o {
            Opt::DevMember(_) | Opt::Json | Opt::Locked | Opt::Offline | Opt::Frozen => true,
            Opt::PackageStore(path) => is_relative_in_cwd(path),
            _ => false,
        }),
        "build" => request.options.iter().all(|o| match o {
            Opt::DevMember(_)
            | Opt::Json
            | Opt::Locked
            | Opt::Offline
            | Opt::Frozen
            | Opt::Release => true,
            Opt::Output(path) | Opt::PackageStore(path) => is_relative_in_cwd(path),
            Opt::Target(target) => is_host_target(target),
            Opt::Backend(b) => is_native_backend(b),
            _ => false,
        }),
        "run" => request.options.iter().all(|o| match o {
            Opt::DevMember(_) | Opt::Locked | Opt::Offline | Opt::Frozen | Opt::Release => true,
            Opt::PackageStore(path) => is_relative_in_cwd(path),
            Opt::Target(target) => is_host_target(target),
            Opt::Backend(b) => is_native_backend(b),
            _ => false,
        }),
        _ => false,
    }
}

pub(crate) fn compiler_arm_eligible(request: &Request<Opt>) -> bool {
    !has_rust_only_env() && workspace_has_lock() && compiler_request_eligible(request)
}

fn compiler_request_eligible(request: &Request<Opt>) -> bool {
    if !request.positional.as_deref().is_none_or(is_relative_in_cwd) {
        return false;
    }
    match request.command.name {
        "check" => {
            request.arguments.is_empty() && request.options.iter().all(check_option_eligible)
        }
        "test" => request.arguments.is_empty() && request.options.iter().all(test_option_eligible),
        "run" => request.options.iter().all(|o| match o {
            Opt::Release | Opt::Locked | Opt::Offline | Opt::Frozen => true,
            Opt::Target(target) => is_host_target(target),
            Opt::Backend(b) => is_native_backend(b),
            Opt::Emit(kind) => kind == "exe",
            Opt::PackageStore(path) => is_relative_in_cwd(path),
            _ => false,
        }),
        "build" => {
            request.arguments.is_empty()
                && request.options.iter().all(|o| match o {
                    Opt::Json
                    | Opt::Release
                    | Opt::Locked
                    | Opt::Offline
                    | Opt::Frozen
                    | Opt::Recipe(_) => true,
                    Opt::Output(path) | Opt::CodeStore(path) | Opt::PackageStore(path) => {
                        is_relative_in_cwd(path)
                    }
                    Opt::Target(target) => is_host_target(target),
                    Opt::Backend(b) => is_native_backend(b),
                    Opt::Emit(kind) => matches!(kind.as_str(), "exe" | "recipe"),
                    Opt::Product(kind) => kind == "place",
                    _ => false,
                })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_compiler(args: &str) -> Request<Opt> {
        let Ok(hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request))) =
            hirsel_cli_args::parse(args.split_whitespace().map(str::to_owned))
        else {
            panic!("expected compiler request for `{args}`");
        };
        request
    }

    #[test]
    fn relative_path_containment() {
        assert!(is_relative_in_cwd("."));
        assert!(is_relative_in_cwd("app.hirsel"));
        assert!(is_relative_in_cwd("sub/out.bin"));
        assert!(!is_relative_in_cwd(""));
        assert!(!is_relative_in_cwd("/tmp/out"));
        assert!(!is_relative_in_cwd("../escape"));
        assert!(!is_relative_in_cwd("a/../b"));
        assert!(!is_relative_in_cwd("a\\b"));
    }

    #[test]
    fn compiler_arm_routing_boundaries() {
        assert!(compiler_request_eligible(&parse_compiler("check . --json")));
        assert!(compiler_request_eligible(&parse_compiler(
            "check --workspace --locked"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "check . --libraries /tmp/libs"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "check /tmp/pkg"
        )));

        assert!(compiler_request_eligible(&parse_compiler(
            "test . --list --json --filter foo -j 2"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "test . --backend eval"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "test . --workspace"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "test . --runtime /tmp/rt.a"
        )));

        assert!(compiler_request_eligible(&parse_compiler(
            "run . --release -- arg1 arg2"
        )));
        assert!(!compiler_request_eligible(&parse_compiler("run . --json")));
        assert!(!compiler_request_eligible(&parse_compiler(
            "run . --grant Env=HOME"
        )));

        assert!(compiler_request_eligible(&parse_compiler(
            "build . -o out/app --release --backend llvm"
        )));
        assert!(compiler_request_eligible(&parse_compiler(
            "build . --emit recipe --code-store cs --json"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "build . -o /tmp/app"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "build . --product compute"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "build . --target wasm32-unknown-unknown"
        )));
        assert!(!compiler_request_eligible(&parse_compiler(
            "build . --no-debug-bundle"
        )));
    }

    #[test]
    fn watch_and_app_routing_boundaries() {
        assert!(watch_request_eligible(&parse_compiler(
            "check --watch --json"
        )));
        assert!(watch_request_eligible(&parse_compiler(
            "test --watch --filter smoke"
        )));
        assert!(!watch_request_eligible(&parse_compiler(
            "test --watch --backend eval --set tests.root_limit=67108864"
        )));

        assert!(app_distribution_request_eligible(&parse_compiler(
            "pack app.hirsel -o app.hpkg --json"
        )));
        assert!(!app_distribution_request_eligible(&parse_compiler(
            "pack app.hirsel -o app.hpkg --version 1.0.0 --app-name acme/demo"
        )));
        assert!(app_distribution_request_eligible(&parse_compiler(
            "inspect app.hpkg --json"
        )));
        assert!(!app_distribution_request_eligible(&parse_compiler(
            "inspect app.hpkg --member web"
        )));

        assert!(app_cli_request_eligible(&parse_compiler(
            "inspect app.hirsel --member web --json"
        )));
        assert!(app_cli_request_eligible(&parse_compiler(
            "build app.hirsel -o dist --release"
        )));
        assert!(app_cli_request_eligible(&parse_compiler(
            "run app.hirsel -- arg1"
        )));
        assert!(!app_cli_request_eligible(&parse_compiler(
            "run app.hirsel --rebind-dir data=local"
        )));
    }
}

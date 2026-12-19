use sha2::{Digest, Sha256};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Dispatch a displaced CLI command directly to standalone native `hirsel`
/// (`libexec/hirsel/hirsel-native` in an installed toolchain, or the staged
/// `self-host` native binary in an uninstalled checkout).
///
/// Fails closed if the native binary is absent or fails generation verification;
/// there is no Rust command fallback.
pub(crate) fn run(args: &[String]) -> io::Result<i32> {
    let exe = hirsel_host_tools::compiler_executable()?;
    if let Some(installed) = hirsel_core_driver::installation::Installed::discover(&exe)? {
        let helper = crate::installed_helper(&installed, "hirsel-native", "native CLI")?;
        let status = helper.command().args(args).status()?;
        drop(helper);
        return Ok(exit_code(status));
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
    let status = Command::new(&path).args(args).status()?;
    Ok(exit_code(status))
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

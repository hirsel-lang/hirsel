pub(crate) const HOST: &str = if !cfg!(target_env = "gnu") {
    "unsupported"
} else if cfg!(target_arch = "x86_64") {
    "x86_64-unknown-linux-gnu"
} else if cfg!(target_arch = "aarch64") {
    "aarch64-unknown-linux-gnu"
} else {
    "unsupported"
};
pub(crate) const BASH_STARTUP: &str = ".bashrc";

pub(crate) fn tagged_provenance(tag: &crate::Tag) -> Option<&'static str> {
    tag.version().pre.is_empty().then_some("release.yml")
}

pub(crate) fn exec_command(
    file: &std::fs::File,
    executable: &std::path::Path,
) -> std::process::Command {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::process::CommandExt as _;
    #[expect(
        clippy::disallowed_methods,
        reason = "executes the open descriptor verified against the generation inventory"
    )]
    let mut command = std::process::Command::new(format!("/proc/self/fd/{}", file.as_raw_fd()));
    command.arg0(executable);
    command
}

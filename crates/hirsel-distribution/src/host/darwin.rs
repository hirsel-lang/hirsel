pub(crate) const HOST: &str = if cfg!(target_arch = "aarch64") {
    "aarch64-apple-darwin"
} else {
    "unsupported"
};
/// Terminal.app starts login shells, so bash on macOS reads `.bash_profile`.
pub(crate) const BASH_STARTUP: &str = ".bash_profile";

pub(crate) fn tagged_provenance(_tag: &crate::Tag) -> Option<&'static str> {
    Some("release-macos.yml")
}

pub(crate) fn exec_command(
    _file: &std::fs::File,
    executable: &std::path::Path,
) -> std::process::Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "executes the helper verified against the generation inventory"
    )]
    std::process::Command::new(executable)
}

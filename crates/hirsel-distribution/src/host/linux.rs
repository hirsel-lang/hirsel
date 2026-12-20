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

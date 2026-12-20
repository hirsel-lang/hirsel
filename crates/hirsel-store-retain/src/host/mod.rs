#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const HOST: hirsel_core_layout::Target = hirsel_core_layout::Target::Aarch64Linux;
#[cfg(target_os = "macos")]
const HOST: hirsel_core_layout::Target = hirsel_core_layout::Target::Aarch64Darwin;

pub fn target_triple() -> &'static str {
    HOST.triple()
}

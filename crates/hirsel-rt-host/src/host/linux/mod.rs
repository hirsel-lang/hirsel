//! The Linux host provider.
pub mod exec;
pub mod file;
pub mod path;
#[cfg(feature = "prof")]
mod prof_sampler;
pub mod stat;
pub mod sync;
pub(crate) mod unix;
pub mod wsl_mount;

#[cfg(all(feature = "unit-check", target_arch = "x86_64"))]
pub const HOST_TARGET: hirsel_core_layout::Target = hirsel_core_layout::Target::X86_64Linux;
#[cfg(all(feature = "unit-check", target_arch = "aarch64"))]
pub const HOST_TARGET: hirsel_core_layout::Target = hirsel_core_layout::Target::Aarch64Linux;

pub(crate) use hirsel_rt_reactor::raw_result;
unsafe extern "C" {
    pub(crate) fn hs_syscall6(nr: libc::c_long, ...) -> libc::c_long;
}

//! Portable CPU profiles for Hirsel: the OS supervisor that samples a process
//! and stages what it saw for the checked Hirsel `prof-image` builder, which
//! writes every `.hprof` v1 profile.
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

mod capture;
mod flight;
mod host;
mod prof_image;
mod record;
mod rolling;
mod sources;

use host::rolling_cpu;

pub use capture::{CaptureOptions, Launch, MemMode, ObservationOptions, replay};
pub use host::{CONFIGURABLE_STACK_BYTES, LIVE_RSS_SAMPLING, attach, run};
pub use prof_image::ProfImageExec;
pub use rolling::run_rolling;
pub use sources::SourceRoots;

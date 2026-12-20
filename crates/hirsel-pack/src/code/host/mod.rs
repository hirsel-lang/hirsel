pub(crate) mod backing;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "ios")]
pub(crate) use ios::*;
#[cfg(target_os = "linux")]
pub(crate) use linux::*;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;
#[cfg(not(target_os = "linux"))]
pub(crate) fn populate_writer(_at: usize, _bytes: usize) {}

#[derive(Clone, Copy)]
pub(crate) enum Access {
    None,
    Write,
    Read,
}

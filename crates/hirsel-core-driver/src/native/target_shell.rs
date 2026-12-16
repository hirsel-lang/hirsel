//! A standalone Direct layout over the shell its target kit pins.
//!
//! Nothing here is reachable from a command, flag or environment variable;
//! public admission of native kits stays closed.

use hirsel_native_link::executable;
use hirsel_native_link::module_link::{self, LinkMember};
use hirsel_rt_host::native_kit::shell::filled::{FilledRefusal, verify_filled_image};
use hirsel_rt_host::native_kit::shell::image::{
    ShellImageRefusal, read_shell_image, verify_shell_image,
};
use hirsel_rt_host::native_kit::shell::{ShellRefusal, TargetShellDescriptor, VerifiedShell};
use hirsel_rt_host::native_kit::{AdmittedKit, KitInput};
use std::sync::Arc;

/// Why no closed executable was produced.
#[derive(Debug)]
pub enum ShellLayoutStop {
    /// The shell bytes are not the bound shell.
    Shell(ShellImageRefusal),
    /// The objects do not link into one executable image.
    Link(String),
    /// The writer could not lay the image out over the shell.
    Fill(std::io::Error),
    /// The independent reader refused what the writer produced.
    Filled(FilledRefusal),
}

/// Run the standalone operation with the target side of a freshly admitted
/// edge. Compare the observed descriptor before decoding even the first object.
pub fn standalone(
    kit: &AdmittedKit,
    shell_bytes: &[u8],
    objects: Vec<Arc<[u8]>>,
) -> Result<(Vec<u8>, VerifiedShell), ShellLayoutStop> {
    let shell = read_shell_image(kit.pin.target, shell_bytes).map_err(ShellLayoutStop::Shell)?;
    lay_out_on_shell(&shell, kit, shell_bytes, objects)
}

/// Lays `objects` out over `shell_bytes`, the shell `kit` pins, and returns
/// the closed executable only after the independent reader has admitted
/// every byte the writer changed or appended.
pub fn lay_out_on_shell(
    shell: &TargetShellDescriptor,
    kit: &AdmittedKit,
    shell_bytes: &[u8],
    objects: Vec<Arc<[u8]>>,
) -> Result<(Vec<u8>, VerifiedShell), ShellLayoutStop> {
    verify_shell_image(shell, shell_bytes).map_err(ShellLayoutStop::Shell)?;
    if kit.inputs.get(&KitInput::TargetShell) != Some(&shell.digest()) {
        return Err(ShellLayoutStop::Filled(FilledRefusal::Plan(
            ShellRefusal::Tampered,
        )));
    }
    if objects.is_empty() {
        return Err(ShellLayoutStop::Link(
            "missing standalone entry object".into(),
        ));
    }
    let members = LinkMember::read_all_shared(objects).map_err(ShellLayoutStop::Link)?;
    let atoms =
        module_link::link_executable(shell.target, &members).map_err(ShellLayoutStop::Link)?;
    let image = executable::fill(shell_bytes, atoms, &members).map_err(ShellLayoutStop::Fill)?;
    let verified =
        verify_filled_image(shell, kit, shell_bytes, &image).map_err(ShellLayoutStop::Filled)?;
    Ok((image, verified))
}

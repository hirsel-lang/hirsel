//! A dev module request whose checked program must serve in its own process
//! continues as the executable build of the same checked product, so dev never
//! checks the program twice to learn its serving mode.
use super::{environment_worker, output};
use crate::toolchain;
use hirsel_core_driver::request_record::{Hit, Request as RecordRequest};
use hirsel_core_driver::{CheckProduct, dev_build::Build};
use hirsel_core_driver::{installation::Installed, native::NativeOptions};
use hirsel_core_ids::{ContentHash, launch::TestSweep};
use hirsel_core_layout::OutputKind;
use std::path::PathBuf;

/// Where the executable's runtime and link driver come from: the installation,
/// and the runtime archive and link driver the command line named.
pub(super) type Toolchain<'a> = (
    Option<&'a Installed>,
    (Option<PathBuf>, Option<PathBuf>),
    &'a str,
);

/// Rebind module build options to the executable the same request now builds:
/// its runtime flavour, runtime archive, link driver and entry grant check.
pub(super) fn rebind(
    options: &mut NativeOptions,
    require_entry_grants: bool,
    (installed, (runtime, cc), target): Toolchain<'_>,
    (explicit_runtime, sim_runtime_override, source_tree): (bool, bool, bool),
    (observe, charge_observation, test_sweep, needs_recording): (
        bool,
        bool,
        Option<TestSweep>,
        bool,
    ),
) -> Result<(), Box<dyn std::error::Error>> {
    let kind = OutputKind::Executable;
    let flavour = output::flavour(
        observe,
        charge_observation,
        test_sweep,
        needs_recording,
        kind,
    )?;
    let mut runtime = runtime;
    let observed = observe && charge_observation;
    let selection = (source_tree, observed, target, flavour);
    environment_worker::apply_installed(installed, selection, (&mut None, &mut runtime));
    options.output_kind = kind;
    options.require_entry_grants = require_entry_grants;
    options.runtime = toolchain::runtime(
        runtime.as_deref(),
        target,
        flavour,
        charge_observation,
        test_sweep,
        explicit_runtime,
        true,
    )?;
    options.link = toolchain::link(cc, installed.map(|i| &**i), target)?;
    options.registered_runtime_digest = match installed {
        Some(installed) if !explicit_runtime && !sim_runtime_override => {
            installed.registered_runtime_digest(target, flavour)?
        }
        _ => None,
    };
    Ok(())
}

/// How a dev module request continues once its checked program must serve in
/// its own process.
pub(super) enum Next {
    /// The dev candidate is the active image's: nothing to build.
    Unchanged,
    /// The request record already holds this executable.
    Hit(Hit),
    /// Build the executable, recording it under this key.
    Build(Option<ContentHash>),
}

/// Rebind the request's native options to the executable, rekey the dev
/// candidate and the request record for it, and look the record up.
#[allow(clippy::type_complexity)]
pub(super) fn continue_as_executable(
    build: &mut Build<'_>,
    (prepared, request_key): (
        &mut Option<Result<NativeOptions, Box<dyn std::error::Error>>>,
        &mut Option<RecordRequest>,
    ),
    product: &CheckProduct,
    (command, variant, recordable, historical): (&str, (bool, bool, bool), bool, bool),
    rebound: (
        bool,
        Toolchain<'_>,
        (bool, bool, bool),
        (bool, bool, Option<TestSweep>, bool),
    ),
) -> Result<Next, Box<dyn std::error::Error>> {
    if let Some(Ok(options)) = prepared.as_mut() {
        rebind(options, rebound.0, rebound.1, rebound.2, rebound.3)?;
    }
    *request_key = output::build_request_key(command, variant, recordable, true, prepared)?;
    if build.rekey_candidate(request_key.as_ref()) && !historical {
        return Ok(Next::Unchanged);
    }
    let record = output::active_record(request_key, recordable);
    match record.map(|r| r.lookup_for_product(product)).transpose()? {
        Some(Some(hit)) => Ok(Next::Hit(hit)),
        _ => Ok(Next::Build(record.map(|r| r.key(product.snapshot)))),
    }
}

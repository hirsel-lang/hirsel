//! Native Compute output. `build --product compute --emit staticlib` writes one
//! target's static library, C header and descriptor; `sdk swift --product
//! compute` checks and translates the selection once per Apple slice, refuses
//! slices whose public interface differs and hands them to the Swift generator.

use super::*;
use hirsel_core_driver::compute::{NativeCompute, native_compute};
use hirsel_core_driver::native::{Backend, NativeOptions};

pub(super) const ARCHIVE: &str = "libhirsel_compute.a";
pub(super) const HEADER: &str = "hirsel_compute.h";
pub(super) const DESCRIPTOR: &str = "compute.json";
const SYMBOL_PREFIX: &str = "hirsel_compute_v2_";

pub(super) fn build(
    compiler: hirsel_core_ids::CompilerIdentity,
    driver: &mut Driver,
    meter: &mut Meter,
    selected: &Selected,
    target: Target,
    cc: Option<PathBuf>,
    out: &Path,
) -> Result<NativeCompute, Error> {
    // Select the link kit before compiling, so a missing kit refuses first.
    let options = link_options(compiler, selected, target, cc)?;
    let (_, native) = translate(driver, meter, selected, target, &options)?;
    let stage = stage_for(out)?;
    fs::write(stage.path().join(ARCHIVE), &native.archive)?;
    fs::write(stage.path().join(HEADER), &native.header)?;
    fs::write(stage.path().join(DESCRIPTOR), &native.descriptor)?;
    publish(stage.path(), out, |name| {
        [ARCHIVE, HEADER, DESCRIPTOR]
            .into_iter()
            .any(|file| name == file)
    })?;
    Ok(native)
}

pub(super) fn report(native: &NativeCompute, target: Target, out: &Path) {
    let report = serde_json::json!({
        "target": target.triple(),
        "symbol": native.symbol,
        "output": out.display().to_string(),
        "archive": {
            "file": ARCHIVE,
            "sha256": hirsel_core_ids::hex::encode(&Sha256::digest(&native.archive)),
            "bytes": native.archive.len(),
        },
        "header": HEADER,
        "descriptor": DESCRIPTOR,
    });
    let mut env = hirsel_cli_output::Envelope::read("build");
    env.contract = hirsel_cli_output::ContractMode::Execute;
    env.set_result(report);
    env.set_outcome("Built", hirsel_cli_output::Effect::Committed);
    env.render(true);
}

pub(super) fn swift(
    compiler: hirsel_core_ids::CompilerIdentity,
    driver: &mut Driver,
    meter: &mut Meter,
    selected: &Selected,
    cc: Option<PathBuf>,
    out: &Path,
) -> Result<(), Error> {
    let name = hirsel_core_resolve::short_name(&selected.package.name).to_owned();
    let apples: Vec<(Target, &'static hirsel_core_layout::AppleRecord)> = Target::ALL
        .into_iter()
        .filter_map(|target| Some((target, target.apple()?)))
        .collect();
    let options = apples
        .iter()
        .map(|&(target, _)| link_options(compiler, selected, target, cc.clone()))
        .collect::<Result<Vec<_>, _>>()?;
    let mut interface: Option<(Target, _)> = None;
    let mut natives = Vec::with_capacity(apples.len());
    for (&(target, _), options) in apples.iter().zip(&options) {
        let (checked, native) = translate(driver, meter, selected, target, options)?;
        let current = (checked.state, checked.exports);
        if let Some((first, projection)) = &interface
            && *projection != current
        {
            return Err(format!(
                "TargetDependentEntries({}, {})",
                first.triple(),
                target.triple()
            )
            .into());
        }
        interface.get_or_insert((target, current));
        natives.push(native);
    }
    let slices: Vec<_> = apples
        .iter()
        .zip(&natives)
        .map(|(&(_, apple), native)| hirsel_sdk::swift::ComputeSlice {
            apple,
            archive: &native.archive,
            header: &native.header,
            descriptor: &native.descriptor,
            symbol: &native.symbol,
        })
        .collect();
    hirsel_sdk::swift::publish_compute(out, &name, &slices)?;
    Ok(())
}

/// The link kit and code generation settings one target's translation uses.
/// The product links no Hirsel runtime archive: the library is freestanding.
fn link_options(
    compiler: hirsel_core_ids::CompilerIdentity,
    selected: &Selected,
    target: Target,
    cc: Option<PathBuf>,
) -> Result<NativeOptions, Error> {
    target.admits(OutputKind::StaticLibrary)?;
    let triple = target.triple();
    let link = crate::toolchain::link(cc, Some(&selected.installed), triple)?;
    let mut options = NativeOptions::development(
        compiler,
        triple.into(),
        PathBuf::new(),
        link,
        PathBuf::new(),
        selected.request.store.clone(),
    );
    options.output_kind = OutputKind::StaticLibrary;
    options.backend = Backend::Llvm;
    options.codegen = selected.goal;
    options.platform = selected.installed.platform_pack(compiler, triple)?;
    Ok(options)
}

/// Directional traffic grants come from a browser host. A native host has no
/// such channel, so an export that takes them cannot be a native product.
pub(super) fn refuse_traffic_grants(
    exports: &[hirsel_core_driver::compute::ComputeExport],
) -> Result<(), String> {
    match exports.iter().find(|export| export.packet_grants) {
        Some(export) => Err(format!(
            "{}: native compute refuses directional traffic grants, which only a browser host supplies",
            export.definition
        )),
        None => Ok(()),
    }
}

/// Checks and links the selection for `target`, then translates that module
/// to the target's native library.
fn translate(
    driver: &mut Driver,
    meter: &mut Meter,
    selected: &Selected,
    target: Target,
    options: &NativeOptions,
) -> Result<
    (
        hirsel_core_driver::compute::ComputeDescriptor,
        NativeCompute,
    ),
    Error,
> {
    let (checked, wasm) = selected.native_wasm(driver, meter, target)?;
    refuse_traffic_grants(&checked.exports)?;
    let descriptor = hirsel_core_contained::compile::compute_descriptor(&wasm)?;
    let native = native_compute(&wasm, target, options)?;
    admit(&native, descriptor).map_err(|error| format!("{}: {error}", target.triple()))?;
    Ok((checked, native))
}

/// Refuses a translation that breaks the published contract before any of it
/// is written: the descriptor is the checked module's own section, the entry
/// symbol is build-specific and the header names it.
pub(super) fn admit(native: &NativeCompute, descriptor: &[u8]) -> Result<(), String> {
    if native.descriptor != descriptor {
        return Err("native descriptor differs from the checked module's".into());
    }
    let hex = native
        .symbol
        .strip_prefix(SYMBOL_PREFIX)
        .unwrap_or_default();
    if hex.is_empty() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(format!(
            "native entry symbol {:?} is not {SYMBOL_PREFIX}<hex>",
            native.symbol
        ));
    }
    if !native.header.lines().any(|line| {
        line.split_whitespace()
            .eq(["#define", "HC_PRODUCT", native.symbol.as_str()])
    }) {
        return Err(format!(
            "{HEADER} does not define HC_PRODUCT as {}",
            native.symbol
        ));
    }
    if !native.archive.starts_with(b"!<arch>\n") {
        return Err(format!("{ARCHIVE} is not an ar archive"));
    }
    Ok(())
}

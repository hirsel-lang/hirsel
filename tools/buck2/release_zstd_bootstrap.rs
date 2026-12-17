use hirsel_core_driver::{
    CheckRequest, Driver, ExportSelection, Meter,
    native::{Backend, NativeOptions},
    native_entry::component::RELEASE_ZSTD,
    package,
    prelude::NativeModuleProduct,
};
use hirsel_core_ids::{CodegenProfile, DefPath};
use hirsel_core_resolve::PackageManifest;
use std::path::Path;

hirsel_guard::install!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [sources, target, output, store] = args.as_slice() else {
        return Err("expected source tree, target, object and scratch directory".into());
    };
    let sources = Path::new(sources);
    let store = Path::new(store);
    let mut request = CheckRequest::libraries(&sources.join("core"), store)?;
    request.inputs.packages.push(PackageManifest::mapped(
        &sources.join("compiler/hirsel-release-zstd"),
        package("hirsel.ai/release_zstd"),
        vec![("component.hirsel".into(), "component".into())],
        false,
        vec![package("core"), package("std")],
    ));
    let compiler = hirsel_compiler_id::IDENTITY;
    let root = DefPath::from_full(RELEASE_ZSTD.root).ok_or("invalid component root")?;
    let product = Driver::new(compiler).check_pack_exports(
        request,
        &[ExportSelection::plain(root.clone())],
        &mut Meter::new(false),
    )?;
    if !product.accepted() {
        return Err(format!("{:?} {:?}", product.diagnostics, product.incomplete).into());
    }
    let mut options = NativeOptions::module(
        compiler,
        target.to_str().ok_or("invalid target")?.into(),
        store.into(),
    );
    options.backend = Backend::Cranelift;
    options.codegen = CodegenProfile::Speed;
    options.output = output.into();
    product.closed_component(&root, &options)?;
    Ok(())
}

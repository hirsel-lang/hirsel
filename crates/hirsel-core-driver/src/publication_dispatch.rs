use super::*;
use crate::code_admission::admit_bundle;
use hirsel_core_ids::encoding;
use hirsel_core_ids::module_build::{PUBLICATION_UNSUPPORTED_EXIT, PublishRequest};
use hirsel_native_link::module_link as link;
use std::io::{BufRead, Read, Write};

fn prepare_publication_call(
    compiler: hirsel_core_ids::CompilerIdentity,
    bundle: &[u8],
    request: &PublishRequest,
    limits: &AdmissionLimits,
) -> Result<Vec<u8>, NativeStop> {
    let release = admit_bundle(compiler, bundle, request.recipe, limits, &NativeSemantics)
        .map_err(|error| NativeStop::Entry(error.to_string()))?;
    let rows = &release.recipe().exports;
    let mut facts = encoding::encode_fixed(&(
        1u8,
        &request.name,
        request.address,
        request.signature,
        rows.len(),
    ))?;
    for row in rows {
        let role = match row.role {
            Role::Serve(_) => 0u8,
            Role::Replay => 1,
            Role::Publish => 2,
        };
        encoding::write_fixed_vec(&mut facts, &(role, &row.name, row.address, row.signature))?;
    }
    let index: usize = crate::native::module::run_plan(facts)?;
    let triple = &release.recipe().launch.target;
    let target = hirsel_core_layout::Target::from_triple(triple)
        .ok_or_else(|| NativeStop::Module(format!("unsupported target {triple}")))?;
    target
        .admits(OutputKind::Module)
        .map_err(|reason| NativeStop::Module(reason.into()))?;
    let identity = rows[index].identity.clone();
    let adapter = crate::program_exports::adapter_identity(&identity);
    let mut publication = Publication::from_verified_export(release, index);
    let signature = publication.units[&identity]
        .annex
        .3
        .as_ref()
        .expect("checked export declaration")
        .adapter;
    let backend = match publication.recipe.launch.backend {
        wire::Backend::Cranelift => Backend::Cranelift,
        wire::Backend::Llvm => Backend::Llvm,
    };
    let options = NativeOptions {
        backend,
        keep_image: false,
        debug_lines: true,
        root_limit: 0,
        instance_limit: 0,
        ..NativeOptions::module(
            compiler,
            publication.recipe.launch.target.clone(),
            PathBuf::new(),
        )
    };
    let sources = bind_annexes(
        &mut publication.units,
        &BTreeMap::new(),
        &BTreeMap::new(),
        &publication.recipe.sources,
        true,
        None,
    )?
    .sources
    .finish();
    let revisions = crate::native::module::revision_symbols(
        publication
            .addresses
            .iter()
            .map(|(id, &address)| (id, hirsel_core_ir::code_revision(address))),
    );
    let support =
        crate::native_entry::emit_module_support_with_sites(target, &sources, &[], &revisions)
            .map_err(NativeStop::Link)?;
    let mut objects = vec![support];
    let mut cleanup = crate::native::glue::Transient::default();
    let mut adapter_symbol = None;
    let mut descriptor = None;
    let contracts = crate::instances::view_results::recipe_contracts(
        publication.units.iter().map(|(id, u)| (id, u.unbound())),
    )?;
    let mut local_callables = Vec::new();
    for (id, unit) in &publication.units {
        let module = unit.module();
        local_callables.extend(module.pack_callable_descriptors());
        let symbols = module.link_symbols();
        if *id == adapter {
            adapter_symbol = Some(symbols[0].clone());
            descriptor = module.functions[0].body.as_ref().and_then(|body| {
                body.insts.iter().any(|inst| {
                    matches!(inst, hirsel_core_ir::Inst::DescriptorRef { function, .. } if *function == FuncId(0))
                }).then(|| module.descriptor_symbol(FuncId(0), &symbols[0]))
            });
        }
        let imports = contracts.imports(module, &symbols);
        let object = emit_bound(
            std::borrow::Cow::Borrowed(module),
            (symbols, &imports),
            &options,
            publication.addresses[id],
            id,
            &mut cleanup,
            None,
        )
        .map_err(|message| NativeStop::Emit {
            definition: id.definition.clone(),
            message,
        })?;
        objects.push(object.bytes);
    }
    objects.extend(cleanup.0.into_values().flatten());
    let root = link::Root {
        role: hirsel_mod::EntryRole::Callable,
        identity: request.address,
        symbol: adapter_symbol.as_deref().expect("checked adapter"),
        descriptor: descriptor.as_deref(),
        signature,
        waits: false,
    };
    let link_local_callables = crate::native::module::activation::local_callables(&local_callables);
    let header = options.module_header(target, request.module_root());
    let site_bytes =
        crate::native_entry::encode_module_sources(&sources).map_err(NativeStop::Link)?;
    let inputs = objects.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let image = link::link(
        header,
        &inputs,
        &[root],
        &link_local_callables,
        site_bytes,
        None,
    )
    .map_err(NativeStop::Module)?;
    Ok(image.encode())
}

pub fn run_publication_worker(compiler: hirsel_core_ids::CompilerIdentity) -> i32 {
    let run = || -> Result<i32, Box<dyn std::error::Error>> {
        let limits = crate::code_admission::limits::control_limits();
        let input = io::stdin().lock();
        let mut input =
            input.take(crate::code_admission::publication_bundle_limit(&limits)? as u64 + 1);
        let mut request = Vec::new();
        input.read_until(b'\n', &mut request)?;
        let request = serde_json::from_slice(&request)?;
        let mut bundle = Vec::new();
        input.read_to_end(&mut bundle)?;
        if input.limit() == 0 {
            return Err("publication compiler input exceeds its limit".into());
        }
        let image = match prepare_publication_call(compiler, &bundle, &request, &limits) {
            Ok(image) => image,
            Err(NativeStop::Module(reason)) => {
                eprintln!("{reason}");
                return Ok(PUBLICATION_UNSUPPORTED_EXIT);
            }
            Err(error) => return Err(error.into()),
        };
        hirsel_guard::output::stdout().lock().write_all(&image)?;
        Ok(0)
    };
    match run() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

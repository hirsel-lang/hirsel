use crate::{definition_path, operator_cli, toolchain};
use hirsel_core_driver::{
    CheckRequest, Driver, InstanceLimit, Meter, diagnostics::DiagnosticPaths, installation,
    native::Backend, native::Link, native::NativeOptions, prelude::*, product::ProductLibraries,
    remote::Remote,
};
use output::{Output, ReachableOutput, fix::warm_check, output_kind};
use packages::{PackageInput, PackageStages};
use std::path::{Path, PathBuf};
use {flags::CompilerFlags, hirsel_cli_args::CompilerOption as Opt, hirsel_cli_args::Request};
use {hirsel_code_admission::code_store::CodeStore, hirsel_core_layout::OutputKind};
use {hirsel_pkg::package_lock::Mode, hirsel_pkg_registry::package_lock::Lock};
mod builtin_rules;
mod check_against;
mod debug_bundle;
mod dev_executable;
pub(crate) mod dispatch;
mod environment_worker;
#[path = "request/flags_worker.rs"]
pub(crate) mod flags;
pub use dispatch::{is_compiler_worker, main};
pub(crate) use {dispatch::watch_resident_scratch, release::run_manifest};
mod module;
mod objects;
#[path = "request/output_worker.rs"]
mod output;
mod packages;
mod publication;
mod rebind_worker;
mod release;
mod remote_build_worker;
mod remote_runner;
pub(crate) mod remote_test;
mod test_command;
mod test_revision;
#[allow(clippy::too_many_arguments)]
fn run_compiler_request(
    compiler: hirsel_core_ids::CompilerIdentity,
    mut invocation: Request<Opt>,
    command: &str,
    mut output_kind: OutputKind,
    emit_recipe: bool,
    profile: Option<crate::prof_command::Run>,
    streams: Option<[std::fs::File; 2]>,
    package_input: PackageInput,
    remote: Option<std::sync::Arc<Remote>>,
    verdict_epochs: std::sync::Arc<std::collections::BTreeMap<String, u64>>,
    capture: Option<test_revision::Capture<'_>>,
    dev: Option<launch::dev::compiler::BuildRequest<'_, '_>>,
    mut fix: Option<&mut output::fix::Run>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let _ice = hirsel_core_ids::ice::command(invocation.command.name);
    let channel = dev.as_ref().map(|r| r.channel);
    let (mut dev, dev_diagnostic) = dev.map(|r| (r.build, r.diagnostic)).unzip();
    let sdk_describe = command == "sdk describe";
    let command = if sdk_describe { "build" } else { command };
    let _reads = hirsel_meter::trace::code_reads();
    let discovery = hirsel_meter::law_report::span("discovery");
    let historical = capture.is_some();
    let conclude = |outcome| launch::conclude_request(outcome, remote.as_deref(), historical);
    let comparison = test_revision::Inputs::since(historical, &invocation, &package_input);
    let replay_command = command == "tape replay";
    let mut inspection = (command == "inspect")
        .then(|| crate::inspect::Inspection::read(&mut invocation))
        .transpose()?;
    let bundle_out = debug_bundle::out(command, &mut invocation)?;
    let mut inspect_library = inspection.as_ref().and_then(|option| option.source_library);
    let link_only = crate::link_only::requested(&invocation)?;
    let foreign = inspection
        .as_ref()
        .and_then(crate::inspect::Inspection::foreign_module)
        .map(|(path, print)| (path.clone(), print));
    let inspect_foreign = foreign.as_ref().map(|(path, print)| (path, *print));
    let (dir_rebind, assets, ceiling) = rebind_worker::read(&invocation.options)?;
    let test_repro = test_command::repro(&invocation);
    let positional = invocation.positional.map(PathBuf::from);
    let dir = positional.or_else(|| inspect_foreign.map(|_| PathBuf::from(".")));
    let (dir, package_input) = packages::toolchain_subject(dir, command, package_input)?;
    let test_command = command == "test";
    let recipe_command = command == "build";
    let native_command = recipe_command || command == "run" || replay_command || test_command;
    let mut run_args = invocation.arguments;
    let flags = CompilerFlags::read(invocation.options, command)?;
    let test_recording = flags.test_recording();
    output::validate_target_and_flags(command, module::admitted_kind(output_kind), &flags)?;
    flags.admit_opt_goal(emit_recipe || sdk_describe, output_kind)?;
    let CompilerFlags {
        compiler_args,
        libraries,
        store,
        manifest,
        metrics,
        profile_front,
        image_path,
        install_root,
        exec_helper,
        link_kit,
        consumer_compiler,
        consumer_llvm: llvm,
        mut core_product,
        source_core,
        source_std,
        product_name,
        entry,
        recipe_root,
        code_store,
        release_manifest,
        mut n_place,
        place_timeout,
        schema_limits,
        test_fixtures,
        test_filter,
        test_exact,
        test_jobs,
        test_timeout,
        test_sim,
        corpus_path,
        test_seeds,
        mut test_seed,
        sim_flags,
        backend,
        release,
        opt_goal,
        debug_lines,
        no_debug_bundle,
        mut runtime,
        explicit_runtime,
        explicit_target,
        mut logical_charge_report,
        output_path,
        mut root_limit,
        stack_reserve,
        mut workers,
        instance_limit,
        emulator,
        sysroot,
        mut target,
        cc,
        mut recording_build,
        additional_runtimes,
        mut record_path,
        replay_view,
        replay_tape,
        test_replay,
        test_laws,
        test_rerun,
        mut test_schedule,
        test_explain,
        test_since,
        mut test_cache,
        coverage,
        seed_base,
        expect_verdict,
        diagnose,
        mut grants,
        remote_build,
        json,
    } = flags;
    let diagnostic_paths = DiagnosticPaths::from_env(json)?;
    let test_coverage = coverage.on();
    let test_sim = sim_flags.validate(test_sim, &mut test_seed, test_seeds, seed_base)?;
    let (test_sim, seed_base) = test_command::rounds(test_sim, test_seed, test_seeds, seed_base)?;
    let (archive, dependency) =
        packages::input_paths(dir.as_deref(), command, inspection.is_some())?;
    let vector = dir
        .as_deref()
        .filter(|dir| test_explain && dir.join("test.hcfg").is_file());
    let default_directory = manifest.is_none()
        && recipe_root.is_none()
        && matches!(command, "check" | "build" | "run" | "test" | "debug bundle");
    let app_directory = packages::app_directory(
        dir.as_deref(),
        archive,
        vector,
        dependency,
        default_directory,
    );
    let mut remote_workspace = None;
    let mut remote_test = None;
    let publication = publication::requested(command, emit_recipe, &package_input)?;
    let (package_mode, package_store, mut workspace_app) = match package_input {
        PackageInput::Discover(mode, store) => (mode, Some(store), None),
        PackageInput::Captured(app) => (Default::default(), None, Some(app)),
        PackageInput::RemoteTest {
            mode,
            store,
            workspace,
            test,
        } => {
            remote_workspace = workspace.map(|workspace| *workspace);
            remote_test = Some(test);
            (mode, Some(Ok(store)), None)
        }
    };
    let env_package_store = environment_worker::package_store_path(command, package_store.as_ref());
    let pack_check = workspace_app.is_some() && !test_schedule.doc;
    let mut package_stages = PackageStages::new(metrics.is_some());
    let mut symbol_prefix = None;
    let mut minimum = packages::Minimums::default();
    let dry_run = fix.as_ref().is_some_and(|run| run.dry_run);
    let defer_lock = dry_run || sdk_describe || entry.is_some() || !test_exact.is_empty();
    let mut pending_lock = None;
    if manifest.is_some() {
        package_mode.require_workspace("--inputs")?;
    } else if recipe_root.is_some() {
        package_mode.require_workspace("--recipe")?;
    } else if let Some(name) = inspect_library {
        package_mode.require_workspace(if name == "core" { "--core" } else { "--std" })?;
    } else if let Some(path) = archive {
        package_mode.require_workspace("an archive path")?;
        let archive = hirsel_pkg::package_content::PackageArchive::open(path, true)?;
        if let Some((module, _)) = inspect_foreign {
            symbol_prefix = Some(hirsel_core_driver::foreign_header::symbol_prefix(
                archive.entries.values().map(|library| &library.content),
                module,
            )?);
        }
        minimum.archive(&archive)?;
        workspace_app = Some(packages::inspect_archive(&archive)?);
    } else if let Some(package_store) = package_store
        && matches!(
            command,
            "check" | "build" | "run" | "test" | "inspect" | "tape replay" | "debug bundle"
        )
    {
        if let Some(directory) = &app_directory {
            if let Some(workspace) = package_stages.measure("workspace", || {
                if remote_test.is_some() {
                    Ok(remote_workspace.take())
                } else if inspect_foreign.is_some() {
                    hirsel_pkg::package_workspace::Workspace::discover_foreign_header(directory)
                } else {
                    packages::discover(directory, vector, dev.as_deref_mut())
                }
            })? {
                let selected = packages::selected(&workspace, dependency)?;
                let library_root =
                    environment_worker::libraries(libraries.as_deref(), source_core || source_std);
                let include_tests = test_schedule.includes_test_sources(command)
                    || inspection
                        .as_ref()
                        .is_some_and(|option| option.includes_tests());
                let resolved = package_stages.resolve(
                    workspace.with_library_root(library_root),
                    package_store?,
                    historical || package_mode.offline,
                    include_tests,
                )?;
                minimum.resolution(&resolved, &selected)?;
                if let Some((path, _)) = inspect_foreign {
                    symbol_prefix = Some(packages::foreign_prefix(&resolved, path)?);
                }
                let mut deferred_lock = None;
                if historical && vector.is_none() {
                    Lock::compare(&resolved, Mode::FROZEN)?;
                } else if !dir_rebind.is_empty() && vector.is_none() {
                    if package_mode.locked {
                        Lock::compare(&resolved, package_mode)?;
                    }
                } else if vector.is_none() && (!test_explain || package_mode.flag().is_some()) {
                    deferred_lock = package_stages.lock(&resolved, package_mode, defer_lock)?;
                }
                if dependency == Some("std") {
                    inspect_library = Some("std");
                } else {
                    workspace_app = Some(package_stages.measure("package inputs", || {
                        resolved.package_dir_cached(
                            &selected,
                            include_tests,
                            installation::installed_packages,
                            dev.as_deref_mut().map(|build| build.packages()),
                        )
                    })?);
                }
                if let Some(query) = &mut inspection {
                    query.capture(&resolved, &selected)?;
                }
                pending_lock = deferred_lock.map(|lock| (lock, resolved.workspace));
            } else {
                if let Some(name) = dependency {
                    return Err(format!("cannot resolve dependency {name} without a package manifest in the current directory").into());
                }
                package_mode.require_workspace("the directory convention")?;
            }
        } else {
            package_mode.require_workspace("the request")?;
        }
    }
    use crate::launch_settings as settings;
    let (sizing_entry, hcfg) = flags::package_launch(
        command,
        fix.is_none(),
        workspace_app.as_ref(),
        (&mut root_limit, &mut n_place, &mut recording_build),
    )?;
    let sizing_check = sizing_entry.as_ref().filter(|_| command == "check");
    flags::refuse_for_recipes(emit_recipe, output_kind, recording_build, stack_reserve)?;
    workers = flags::workers(command, &workspace_app, workers, emit_recipe, output_kind)?;
    let default_place_root = flags::place_root(command, release, root_limit, n_place, hcfg)?;
    let replay_plan = replay_command
        .then(|| flags::replay_plan(replay_tape, diagnose, &grants, &run_args))
        .transpose()?;
    record_path = record_path.map(flags::tape_path).transpose()?;
    let needs_recording = recording_build.unwrap_or(false)
        || record_path.is_some()
        || replay_command
        || test_recording;
    if opt_goal.is_some() && needs_recording {
        return Err("--opt-goal is unavailable for recording builds".into());
    }
    let (native_backend, codegen) = Backend::resolve(backend, release, opt_goal);
    let standalone = (profile.is_some() || recipe_command && !emit_recipe && dev.is_none())
        && output_kind == OutputKind::Executable;
    let stored_recipe = if let Some(root) = recipe_root {
        let source = dir.is_some() || manifest.is_some() || entry.is_some();
        let libraries = libraries.is_some() || source_core || source_std;
        let products = image_path.is_some() || core_product.is_some();
        let limits = root_limit.is_some() || n_place.is_some();
        if source || libraries || products || explicit_target || limits || !grants.is_empty() {
            return Err("--recipe supplies source, target, limits and grants".into());
        }
        let path = code_store
            .clone()
            .ok_or("--recipe requires --code-store DIR")?;
        let publication = release::open_recipe(compiler, path, root, &mut target, output_kind)?;
        Some(publication)
    } else {
        None
    };
    let dir = app_directory;
    let runner = flags::runner(emulator, sysroot, &target)?;
    let executable = hirsel_host_tools::compiler_executable()?;
    let installed = hirsel_core_driver::installation::Installed::discover(&executable)?;
    let observe = profile.as_ref().is_some_and(|run| run.observes());
    let charge_observation = logical_charge_report.is_some();
    let test_sweep = test_schedule.test_sweep;
    let flavour = output::flavour(
        observe,
        charge_observation,
        test_sweep,
        needs_recording,
        output_kind,
    )?;
    let (source_tree, checkout) = (libraries.is_some(), source_core || source_std);
    let source_libraries = checkout || source_tree || inspect_library.is_some();
    let executable_toolchain = (runtime.clone(), cc.clone());
    environment_worker::apply_installed(
        installed.as_ref(),
        (source_tree, observe && charge_observation, &target, flavour),
        (&mut core_product, &mut runtime),
    );
    let sim_eligible = test_command
        && test_sim
        && !(needs_recording
            || charge_observation
            || test_sweep.is_some()
            || corpus_path.is_some());
    let (sim_world, sim_runtime_override) = flags::sim::resolve_sim_world(
        &sim_flags,
        &grants.sim_providers,
        sim_eligible,
        explicit_runtime,
        &mut runtime,
    )?;
    if command == "env" {
        environment_worker::report(
            (compiler, &executable, installed.as_ref()),
            (
                store,
                install_root.as_deref(),
                test_cache.dir,
                core_product,
                env_package_store,
            ),
            (&target, runtime.as_deref(), json),
        )?;
        return conclude(Outcome::Exit(0));
    }
    let needs_rt = !test_schedule.no_rt(test_command, emit_recipe, output_kind);
    if test_command && !test_explain && needs_rt {
        test_command::report_preparation();
    }
    let mut meter = output::meter(metrics.is_some(), profile_front)?;
    let installed_std = output::installed_std_image(
        compiler,
        &mut meter,
        source_libraries || observe,
        image_path.as_deref(),
        workspace_app.as_ref(),
        installed.as_ref(),
        dev.as_deref_mut(),
    )?;
    let bundled = installed.is_some() || inspect_library.is_some();
    let libraries = environment_worker::libraries(libraries.as_deref(), checkout || !bundled);
    let (store, request_store) =
        environment_worker::store(command, store, install_root.as_deref())?;
    test_cache.dir.get_or_insert_with(|| store.clone());
    let code_store = CodeStore::for_request(command, emit_recipe, code_store, &store)?;
    let native_options = |output, store, needs_runtime| -> std::io::Result<NativeOptions> {
        let (archive, link) = if needs_runtime {
            let archive = toolchain::runtime(
                runtime.as_deref(),
                &target,
                flavour,
                charge_observation,
                test_sweep,
                explicit_runtime,
                true,
            )?;
            (archive, toolchain::link(cc, installed.as_ref(), &target)?)
        } else {
            (PathBuf::new(), Link::Driver(PathBuf::new()))
        };
        let mut options =
            NativeOptions::development(compiler, target.clone(), archive, link, output, store);
        if needs_runtime
            && !explicit_runtime
            && !sim_runtime_override
            && let Some(installed) = &installed
        {
            options.registered_runtime_digest =
                installed.registered_runtime_digest(&target, flavour)?;
        }
        options.platform = installed
            .as_ref()
            .map(|kit| kit.platform_pack(compiler, &target))
            .transpose()?
            .flatten();
        options.output_kind = output_kind;
        options.standalone = standalone;
        flags::bind_native_request(&mut options, &remote, &verdict_epochs, instance_limit);
        options.debug_lines = debug_lines.unwrap_or(options.debug_lines);
        options.workers = workers;
        options.recording = needs_recording;
        options.profiling = observe;
        Ok(options)
    };
    if let Some(publication) = stored_recipe {
        let output = output_path.unwrap_or_else(|| output::default_path(output_kind));
        let mut options = native_options(output, store.clone(), true)?;
        options.require_entry_grants = output_kind == OutputKind::Executable;
        options.logical_charge_report = logical_charge_report;
        let library = installed_std.as_ref().map(|image| image.store_root());
        // Only a packed predecessor install opens a stored recipe in the dev worker.
        if dev.is_some() {
            let built = publication.assemble_packed_install(options, library.as_deref())?;
            return launch::conclude_dev_build(remote.as_deref(), Some(&built));
        }
        let manifest = release_manifest.map(|path| (path, place_timeout));
        let build = (backend, release, json);
        release::assemble_stored(publication, options, build, library, manifest)?;
        return conclude(Outcome::Exit(0));
    }
    if command == "core-product" || command == "std-product" {
        meter.finish("startup/discovery");
        let (image, rebuilt) = release::resolve_product(
            compiler,
            image_path,
            (&store, install_root.as_deref()),
            (command == "std-product", &target, explicit_target),
            runtime,
            additional_runtimes,
            (link_kit.as_deref(), exec_helper.as_deref()),
            (consumer_compiler.as_deref(), llvm.as_deref()),
            &mut meter,
        )?;
        let product = (image, rebuilt, product_name);
        return conclude(release::product_report(
            command, product, json, &mut meter, metrics,
        )?);
    }
    let image = image_path
        .as_deref()
        .map(|p| packages::explicit_image(compiler, p))
        .transpose()?;
    if command == "image" && image.is_some() {
        return Err("image production takes sources, not an image".into());
    }
    let (mut manifest_runs, mut refusal_cases) = (None, Vec::new());
    let inspect_store = store.clone();
    let (mut package_owner, mut manifest_entry) = (None, None);
    let mut driver_content = None;
    let mut request = if let Some(manifest) = manifest {
        packages::manifest_request(&manifest, store)?
    } else if inspect_library.is_some() {
        CheckRequest::library_request(libraries, &store)?
    } else if command == "image" {
        CheckRequest::library_request(dir.as_deref().or(libraries), &store)?
    } else {
        let mut app = match workspace_app {
            Some(app) => app,
            None => hirsel_pkg::package_dir::PackageDir::convention(
                dir.as_deref().ok_or("missing package directory")?,
            )?,
        };
        package_owner = Some(app.package.package.clone());
        driver_content = app.driver.clone();
        manifest_runs = app.tests.take();
        refusal_cases = std::mem::take(&mut app.refusal_cases);
        let rebinding = (!dir_rebind.is_empty(), ceiling.as_deref());
        manifest_entry = rebind_worker::program_grants(command, rebinding, &mut app, &mut grants)?;
        let program = native_command
            || installed.is_some()
            || inspection.is_some()
            || image.is_some()
            || bundle_out.is_some();
        let libraries = (source_libraries || !program)
            .then_some(libraries)
            .flatten();
        CheckRequest::from_app(app, libraries, &store)?
    };
    crate::inspect::driver::select(&inspection, &request, &driver_content, &package_owner)?;
    let host_driver = module::host_driver(&request, driver_content, command)?;
    let test_exact = test_schedule.resolve(&mut request, &mut package_owner, entry, test_exact)?;
    if remote_build {
        remote_build_worker::admit_launch(needs_recording, &grants)?;
    }
    let compiler_args = flags::run_grants(command, &grants, compiler_args, &mut run_args)?;
    if let Some((lock, workspace)) = pending_lock.filter(|_| !dry_run) {
        package_stages.measure("lock publication", || lock.commit(&workspace))?;
    }
    package_stages.finish(&mut meter.result);
    let uses_llvm = native_backend == Backend::Llvm || test_schedule.runs_llvm();
    if !emit_recipe && native_command && uses_llvm {
        hirsel_llvm_lazy::llvm_library()?;
    }
    if output::foreign_header(inspect_foreign, &request, symbol_prefix, &diagnostic_paths)? {
        return conclude(Outcome::Exit(0));
    }
    let test_runs = test_command::runs(
        test_command,
        &mut request.entry,
        manifest_runs,
        &grants,
        root_limit,
        test_fixtures,
        remote_test.as_ref(),
    )?;
    if test_command && let Some(path) = &mut logical_charge_report {
        *path = std::path::absolute(&*path)?;
    }
    let mut selected_entry = request.entry.clone();
    request.capture_for_build(observe)?;
    let mut driver = launch::driver(compiler, diagnostic_paths.clone());
    test_command::configure_grants(&mut driver, test_runs.as_ref(), test_sim, &corpus_path);
    let prepare_library = recipe_command && publication.is_none();
    if prepare_library && let Some(install) = &installed {
        driver.select_prepared_library(install, &target, &mut request)?;
    }
    let mut sources = hirsel_core_driver::SourceFiles::of(&request, diagnostic_paths);
    if command != "image" && inspect_library.is_none() && publication.is_none() {
        let product = core_product
            .clone()
            .unwrap_or_else(|| request.store.join("products"));
        packages::images(
            compiler,
            &mut request,
            image,
            image_path.as_deref(),
            installed_std.clone(),
            package_owner.as_ref(),
            !(source_core || source_std),
            &product,
            ProductLibraries::for_request(source_tree, source_std),
            packages::image_remote(command, remote.as_deref()),
            installed.as_ref(),
            &mut meter,
        )?;
    }
    let foreign_replay = flags::foreign_replay(replay_plan.as_ref(), &request, &mut root_limit)?;
    meter.finish("startup/discovery");
    drop(discovery);
    let check_time = hirsel_meter::law_report::span("compile_check");
    let private = output_path.is_none() && !test_explain;
    let temporary_output = output::launch_scratch(&request_store, command, private)?;
    // Cranelift reach keys on these options. Report errors only after check accepts the request.
    let mut prepared = if native_command {
        let prepare = || -> Result<_, Box<dyn std::error::Error>> {
            if release && matches!(command, "build" | "run") && root_limit.is_none() {
                settings::root_limit(root_limit, settings::RootLimit::Release)?;
            }
            let default_output = temporary_output.as_ref().map_or_else(
                || output::default_path(output_kind),
                |scratch| scratch.path().join("program"),
            );
            let output = output_path.unwrap_or(default_output);
            let mut options = native_options(output, request.store.clone(), needs_rt)?;
            options.require_entry_grants =
                recipe_command && !emit_recipe && output_kind == OutputKind::Executable;
            options.backend = native_backend;
            options.codegen = codegen;
            if uses_llvm {
                options.require_llvm_size_std(installed_std.as_deref())?;
            }
            options.sizing = sizing_entry.clone();
            options.root_limit =
                settings::root_limit(root_limit, settings::RootLimit::Development)?;
            options.default_place_root = default_place_root.filter(|_| replay_plan.is_none());
            options.place_allowance = n_place;
            options.stack_reserve = stack_reserve.unwrap_or(options.stack_reserve);
            options.apply_grants(&grants);
            flags::sim::apply_sim_world(&mut options, sim_world, &sim_flags);
            if !test_command {
                options.bind_exec()?;
            }
            options.logical_charge_report = logical_charge_report;
            options.test_sweep = test_sweep;
            options.replay = replay_plan;
            Ok(options)
        };
        Some(prepare())
    } else {
        None
    };
    let variant = (source_core, source_std, core_product.is_some());
    let recordable_as = |module: bool, dev: bool, fix: bool| {
        output::is_recordable(
            dir_rebind.is_empty() && assets.is_empty() && ceiling.is_none(),
            sizing_check.is_none(),
            command,
            archive.is_some() || pack_check || module,
            test_command,
            !recipe_command || dev,
            grants.foreign.is_empty(),
            inspection.is_none(),
            foreign_replay,
            charge_observation || fix,
        )
    };
    let mut recordable = recordable_as(
        output_kind == OutputKind::Module,
        dev.is_some(),
        fix.is_some(),
    );
    let mut request_key =
        output::build_request_key(command, variant, recordable, dev.is_some(), &mut prepared)?;
    let record = output::active_record(&request_key, recordable);
    if let Some(sealed) = publication {
        let options = prepared.ok_or("a recipe build prepares native options")??;
        drop((request, sources, installed_std));
        let root = sealed.publish(compiler, &dir, options, (&code_store, n_place), &mut meter)?;
        return conclude(release::published(root, json, &meter, metrics)?);
    }
    driver.schema_limits = schema_limits.unwrap_or_default();
    let mut case_base = None;
    let (checked, image) = if command == "image" {
        let (product, image) = driver.produce_image(request, &mut meter)?;
        (
            hirsel_core_driver::checked::Checked::Product(product, None),
            image,
        )
    } else {
        let libraries = ProductLibraries::for_request(source_tree, source_std);
        let use_product = !(source_core || inspect_library.is_some())
            && !(source_tree && source_std)
            && (native_command || core_product.is_some());
        let roots = module::exports(output_kind)?;
        let (hosted, roots) =
            module::driver_roots(host_driver.as_ref(), recipe_command && !emit_recipe, roots);
        let product_root =
            use_product.then(|| core_product.unwrap_or_else(|| request.store.join("products")));
        if test_command
            && dir_rebind.is_empty()
            && !(test_explain || link_only || test_schedule.list)
        {
            case_base =
                test_command::Cases::capture(&request, &product_root, refusal_cases, &remote);
        }
        let request = if let Some(root) = product_root {
            let mode = (native_command && roots.is_empty(), libraries);
            Driver::prepare_package_product(driver.compiler, request, &root, &mut meter, mode)
        } else {
            Ok(request)
        };
        if !roots.is_empty() {
            let options = prepared.expect("module worker has native options")?;
            return module::build(
                &mut driver,
                (&options, &code_store, &sources),
                request?,
                (&roots, hosted.map(|(_, content)| content)),
                (&mut dev, channel, dev_diagnostic, request_key.as_ref()),
                &mut meter,
            );
        }
        meter.trace_build = recipe_command && hirsel_meter::trace::enabled();
        let captured = fix.as_deref().and_then(|run| run.capture(&request));
        let mut checked = request.and_then(|request| {
            if sdk_describe && let Some(package) = &package_owner {
                let (checked, entry) = driver.check_for_sdk(request, package, &mut meter)?;
                packages::select_sdk_entry(entry, &mut selected_entry, prepared.as_mut());
                return Ok(checked);
            }
            match dev.as_deref_mut() {
                Some(build) => {
                    driver.check_for_dev(request, &mut meter, build, request_key.as_ref(), record)
                }
                None if captured.is_some() => warm_check(&mut driver, request, &mut meter),
                None => driver.check_recorded(request, &mut meter, record),
            }
        });
        if let Some(run) = &mut fix
            && run.after(&mut checked, &mut sources, json, (&mut driver, captured))?
        {
            return Ok(Outcome::Exit(0));
        }
        let checked = match crate::inspect::driver::refused(inspection.as_ref(), checked, json)? {
            std::ops::ControlFlow::Continue(checked) => checked,
            std::ops::ControlFlow::Break(code) => return conclude(Outcome::Exit(code)),
        };
        let checked = output::check_result(checked, &sources, command, json)?;
        (checked, None)
    };
    drop(check_time);
    let request_setup = hirsel_meter::law_report::span("request_setup");
    macro_rules! answer_hit {
        ($hit:expr) => {
            output::answer_hit(
                &$hit,
                (command, json, &sources),
                prepared.as_ref().and_then(|p| p.as_ref().ok()),
                (&runner, run_args, record_path.as_deref(), &replay_view),
                (profile.as_ref(), streams.as_ref(), temporary_output),
                (&mut meter, metrics, remote.as_deref()),
            )
        };
    }
    let (product, mut key) = match checked {
        hirsel_core_driver::checked::Checked::Product(product, key) => (product, key),
        hirsel_core_driver::checked::Checked::DevInputMatch(true) if !historical => {
            return launch::conclude_dev_build(remote.as_deref(), None);
        }
        hirsel_core_driver::checked::Checked::DevInputMatch(_) => {
            return conclude(Outcome::Exit(0));
        }
        hirsel_core_driver::checked::Checked::Hit(hit) => return answer_hit!(hit),
    };
    if pack_check {
        return packages::answer_check(&product, &sources);
    }
    let rebound_run = rebind_worker::run(
        command,
        (&dir_rebind, &assets),
        &product,
        (selected_entry.as_ref(), manifest_entry.as_ref()),
        prepared.as_mut(),
    )?;
    let grant_lines = command == "run" && !grants.foreign.is_empty();
    let mut place_module = output_kind == OutputKind::Module && product.has_placement();
    if output_kind == OutputKind::Module
        && let Some(build) = dev.as_deref_mut()
    {
        use dev_executable::Next;
        if release::dev_dedicated(&product, place_module, selected_entry.as_ref(), &prepared) {
            (place_module, output_kind) = (false, OutputKind::Executable);
            recordable = recordable_as(false, true, fix.is_some());
            let rebound = (
                recipe_command && !emit_recipe,
                (installed.as_ref(), executable_toolchain, target.as_str()),
                (explicit_runtime, sim_runtime_override, source_tree),
                (observe, charge_observation, test_sweep, needs_recording),
            );
            let (state, request) = (
                (&mut prepared, &mut request_key),
                (command, variant, recordable, historical),
            );
            match dev_executable::continue_as_executable(build, state, &product, request, rebound)?
            {
                Next::Unchanged => return launch::conclude_dev_build(remote.as_deref(), None),
                Next::Hit(hit) => return answer_hit!(hit),
                Next::Build(record_key) => key = record_key,
            }
        }
    }
    let record = output::active_record(&request_key, recordable);
    // A dev executable links its objects directly and publishes no recipe.
    let dev_executable =
        dev.is_some() && output_kind == OutputKind::Executable && release_manifest.is_none();
    let use_recipe = place_module
        || output_kind != OutputKind::Module
            && ((recipe_command && !dev_executable)
                || grant_lines
                || matches!(&prepared, Some(Ok(options)) if options.llvm_release()));
    let (mut reach, mut reach_native) = (None, None);
    if foreign_replay {
        let entry = selected_entry.as_ref().ok_or("replay requires an entry")?;
        let reached = match &prepared {
            Some(Ok(options)) if use_recipe => product.reachable_recipe(entry, options)?,
            Some(Ok(options)) => product.reachable(entry, options.instances())?,
            _ => product.reachable(entry, InstanceLimit::native(instance_limit))?,
        };
        if let Some(hirsel_core_driver::NativeStop::ForeignRecording { reason, site }) =
            reached.recording_stop(&product, entry)?
        {
            eprintln!("{site}: recording refusal site");
            eprintln!("replay: refused: {reason}");
            if let Some(profile) = &profile {
                profile.cleanup();
            }
            return conclude(Outcome::Exit(2));
        }
        reach = use_recipe.then_some(reached);
        if let Some(Ok(options)) = &mut prepared {
            let header =
                crate::tape_cli::header(Path::new(&options.replay.as_ref().unwrap().path))?;
            if root_limit.is_none() {
                options.root_limit = header.limit;
            }
        }
    }
    if reach.is_none() && native_command && !test_command {
        let entry = selected_entry
            .as_ref()
            .ok_or("build/run requires an entry")?;
        let _reach = hirsel_meter::law_report::span("reach");
        reach = Some(match &prepared {
            Some(Ok(options)) if use_recipe => product.reachable_recipe(entry, options)?,
            Some(Ok(options)) => objects::reach(&product, entry, options, &mut reach_native)?,
            _ => product.reachable(entry, InstanceLimit::native(instance_limit))?,
        });
    }
    let accepted = reach
        .as_ref()
        .map_or_else(|| product.accepted(), |r| r.accepted());
    let driver_view = crate::inspect::driver::partial(inspection.as_ref(), &product)?;
    if accepted && let Some(inspection) = inspection {
        inspection.write(
            &product,
            &inspect_store,
            source_libraries.then_some(libraries).flatten(),
            package_owner.as_ref(),
            selected_entry.as_ref(),
            minimum.declared,
            json,
        )?;
        return conclude(Outcome::Exit(0));
    }
    if accepted && let Some(out) = &bundle_out {
        debug_bundle::answer(&product, &selected_entry, instance_limit, &target, out)?;
        return conclude(Outcome::Exit(0));
    }
    let native_options = flags::accepted_native(
        prepared,
        native_command && accepted,
        test_coverage.then_some(&*product),
    )?;
    if test_command && accepted {
        let libraries = ProductLibraries::for_request(source_tree, source_std);
        let refusals =
            test_command::refusal_rows(&mut driver, case_base, libraries, &package_owner, json)?;
        let request = test_command::Request {
            refusals,
            product,
            runs: test_runs.expect("test run configuration"),
            owner: package_owner,
            filter: test_filter,
            exact: test_exact,
            dir_rebind,
            compiler_args,
            options: native_options.expect("native test options"),
            link_only,
            test_explain,
            test_since,
            comparison,
            corpus_path,
            test_cache,
            test_sim,
            test_replay,
            test_laws,
            test_rerun,
            schedule: test_schedule.with_repro(test_repro),
            test_coverage,
            coverage,
            test_jobs,
            test_timeout,
            test_seeds,
            test_seed,
            seed_base,
            installed,
            charge_observation,
            target,
            runner,
            expect_verdict,
            json,
            meter,
            metrics,
            temporary_output,
            capture,
            remote: remote_test.as_ref(),
        };
        let outcome = request.prepare().inspect(|_| drop(request_setup));
        return match remote_test {
            Some(_) => outcome,
            None => conclude(outcome?),
        };
    }
    let finish_build = |output: &Output<'_>, meter: &mut Meter, metrics| {
        launch::dev::compiler::capture_diagnostic(dev_diagnostic, output);
        finish(
            output,
            command,
            json,
            &sources,
            &runner,
            run_args,
            record_path.as_deref(),
            &replay_view,
            profile.as_ref(),
            streams.as_ref(),
            temporary_output,
            rebound_run.as_ref(),
            native_options.as_ref().filter(|_| sdk_describe),
            meter,
            metrics,
            remote.as_deref(),
        )
    };
    drop(request_setup);
    let mut stopped = None;
    let mut module_unsupported = None;
    let mut undelivered = None;
    let native = if let Some(options) = native_options.as_ref() {
        let entry = selected_entry
            .as_ref()
            .ok_or("build/run requires an entry")?;
        let reached = reach.as_mut().unwrap();
        let bundle = debug_bundle::Beside::new(options.standalone && !no_debug_bundle, options);
        let n_place = n_place.unwrap_or(settings::PLACE_DEFAULT_BYTES);
        let assembled = if emit_recipe {
            match product.publish_recipe(entry, reached, options, &code_store, n_place) {
                Ok((root, _)) => return conclude(release::published(root, json, &meter, metrics)?),
                Err(error) => Err(error),
            }
        } else if use_recipe {
            let local_code = (!recipe_command && !grant_lines && !place_module)
                .then(|| CodeStore::cache(&options.cas))
                .transpose()?;
            let store = local_code.as_ref().unwrap_or(&code_store);
            let publishing = hirsel_meter::law_report::span("publish");
            let publication = if place_module {
                product
                    .publish_place_release(entry, reached, options, store, n_place)
                    .map(release::Published::Place)
            } else {
                product
                    .publish_release(entry, reached, options, store, n_place)
                    .map(release::Published::Native)
            };
            drop(publishing);
            match publication {
                Ok(publication) => {
                    let mut report = release::Report::new(&product, reached, key, json);
                    let counters = reached.counters;
                    let library = product.image.as_ref().map(|image| image.store_root());
                    drop(reach);
                    let staged = bundle.stage(product, entry, options);
                    let output = report.assemble(
                        publication,
                        &code_store,
                        dev.zip(channel),
                        options,
                        counters,
                        library.as_deref(),
                        release_manifest.as_deref(),
                        grant_lines,
                        place_timeout,
                        &mut meter,
                    );
                    let mut output = output.inspect_err(|_| bundle.clear())?;
                    output.fix = fix.as_deref();
                    bundle.finish(staged, output.native.as_ref())?;
                    return finish_build(&output, &mut meter, metrics);
                }
                Err(error) => Err(error),
            }
        } else {
            objects::build(&product, entry, &mut reach, reach_native.take(), options)
        };
        output::finish_assembled(
            assembled,
            &bundle,
            product.as_ref(),
            entry,
            options,
            &mut module_unsupported,
            &mut stopped,
            &mut undelivered,
        )?
    } else {
        None
    };
    let mut output = output::Output::checked(
        &product,
        reach.as_ref(),
        accepted,
        json,
        image.map(|i| i.identity.to_string()),
        native,
        module_unsupported,
        fix.as_deref(),
        stopped,
    )?;
    output.driver_view = driver_view;
    output.size_for_check(&product, sizing_check, &target, root_limit);
    output.measure_build(command, undelivered.as_ref(), &mut meter);
    output.publish_record(
        key,
        record,
        &product,
        reach.as_ref(),
        undelivered.as_ref(),
        &mut meter,
    )?;
    minimum.append(&product, &mut output)?;
    finish_build(&output, &mut meter, metrics)
}
#[path = "request_launch.rs"]
pub(crate) mod launch;
pub use launch::{Launch, Outcome};
use launch::{conclude, finish};
pub(crate) use launch::{report_request_error, serve};
#[cfg(test)]
mod net_grant_tests;

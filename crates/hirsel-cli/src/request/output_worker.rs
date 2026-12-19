use super::Opt;
use super::flags::CompilerFlags;
use super::{Meter, Outcome, PathBuf};
use hirsel_core_driver::installation::{Flavour, Observation};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::request_record::Request as RecordRequest;
use hirsel_core_driver::{BuildProduct, native::Backend};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ids::launch::TestSweep;
use hirsel_core_layout::OutputKind;
use serde::Serialize;
use std::sync::LazyLock;

#[path = "output/fix_worker.rs"]
pub(super) mod fix;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.request-output-plan.v1",
                include_bytes!(concat!("../../request-output-plan.", "ir")),
                include_bytes!(concat!("../../request-output-plan.", "digest")),
            )
            .expect("sealed request output plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("request output plan input");
    read_fixed(&PROGRAM(bytes).expect("request output plan worker"))
        .expect("sealed request output plan reply")
}

fn kind_tag(kind: OutputKind) -> u8 {
    match kind {
        OutputKind::Executable => 0,
        OutputKind::StaticLibrary => 1,
        OutputKind::Module => 2,
    }
}

fn tag_kind(tag: u8) -> OutputKind {
    [
        OutputKind::Executable,
        OutputKind::StaticLibrary,
        OutputKind::Module,
    ][tag as usize]
}

fn bits(flags: &[bool]) -> u32 {
    flags
        .iter()
        .enumerate()
        .fold(0u32, |m, (i, &b)| m | (u32::from(b) << i))
}

pub(super) fn diagnostic_program() -> Result<impl Fn(Vec<u8>) -> Result<Vec<u8>, String>, String> {
    hirsel_core_eval::validate::prepare_program(
        "hirsel.diagnostic.v1",
        include_bytes!(concat!("../../diagnostic.", "ir")),
        include_bytes!(concat!("../../diagnostic.", "digest")),
    )
}

pub(super) fn build_request_key(
    command: &str,
    variant: (bool, bool, bool),
    recordable: bool,
    is_dev: bool,
    prepared: &mut Option<
        Result<hirsel_core_driver::native::NativeOptions, Box<dyn std::error::Error>>,
    >,
) -> Result<Option<RecordRequest>, Box<dyn std::error::Error>> {
    Ok(match prepared {
        Some(Ok(options)) if is_dev || recordable => {
            hirsel_core_driver::native::record_request(command, variant, Some(options)).ok()
        }
        None if recordable => Some(RecordRequest::new(command, variant, None)?),
        _ => None,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn finish_assembled(
    assembled: Result<BuildProduct, hirsel_core_driver::NativeStop>,
    bundle: &super::debug_bundle::Beside,
    product: &hirsel_core_driver::CheckProduct,
    entry: &hirsel_core_ids::DefPath,
    options: &hirsel_core_driver::native::NativeOptions,
    module_unsupported: &mut Option<String>,
    stopped: &mut Option<String>,
    undelivered: &mut Option<BuildProduct>,
) -> Result<Option<BuildProduct>, Box<dyn std::error::Error>> {
    match assembled.inspect_err(|_| bundle.clear()) {
        Ok(native) => {
            bundle.finish(bundle.stage(product, entry, options), Some(&native))?;
            Ok(Some(native))
        }
        Err(hirsel_core_driver::NativeStop::Output { product, error }) => {
            *stopped = Some(hirsel_core_driver::executable::output_stop(&error));
            *undelivered = Some(*product);
            Ok(None)
        }
        Err(e) => {
            *stopped = Some(super::launch::handle_native_stop(&e, module_unsupported)?);
            Ok(None)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn is_recordable(
    dir_rebind_empty: bool,
    sizing_check_none: bool,
    command: &str,
    archive_or_pack_or_module: bool,
    test_command: bool,
    recipe_or_dev_ok: bool,
    foreign_empty: bool,
    inspection_none: bool,
    foreign_replay: bool,
    charge_or_fix: bool,
) -> bool {
    call((
        0u8,
        command,
        bits(&[
            dir_rebind_empty,
            sizing_check_none,
            archive_or_pack_or_module,
            test_command,
            recipe_or_dev_ok,
            foreign_empty,
            inspection_none,
            foreign_replay,
            charge_or_fix,
        ]),
    ))
}

#[derive(Serialize)]
pub(super) struct Output<'a> {
    pub(super) accepted: bool,
    pub(super) root: String,
    pub(super) files: usize,
    pub(super) checked_definitions: usize,
    pub(super) rechecked: usize,
    pub(super) source_bytes: usize,
    // Diagnostics live at top-level `Envelope.diagnostics`, never duplicated in `result`.
    #[serde(skip)]
    pub(super) diagnostics: Vec<hirsel_core_driver::Diagnostic>,
    #[serde(skip)]
    pub(super) incomplete: Vec<hirsel_core_driver::Diagnostic>,
    #[serde(skip)]
    pub(super) resources: Vec<hirsel_core_driver::Diagnostic>,
    pub(super) image: Option<String>,
    pub(super) native: Option<BuildProduct>,
    #[serde(skip)]
    pub(super) module_unsupported: Option<String>,
    #[serde(skip)]
    pub(super) fix: Option<&'a fix::Run>,
    #[serde(skip)]
    pub(super) stopped: Option<String>,
    #[serde(skip)]
    pub(super) sizing: Option<crate::sizing::Evidence>,
    /// `inspect --driver` over a refused check: the partial inventory is the
    /// result beside the check's diagnostics.
    #[serde(skip)]
    pub(super) driver_view: Option<serde_json::Value>,
    pub(super) reachable: Option<ReachableOutput<'a>>,
}

#[derive(Serialize)]
pub(super) struct ReachableOutput<'a> {
    pub(super) bodies: usize,
    pub(super) declarations: usize,
    pub(super) census: std::collections::BTreeMap<&'a str, usize>,
    pub(super) first_stops: &'a [hirsel_core_driver::GapStop],
}

pub(super) fn meter(
    metrics: bool,
    profile_front: bool,
) -> Result<Meter, Box<dyn std::error::Error>> {
    let profile = call::<Result<bool, String>>((
        1u8,
        metrics,
        profile_front,
        hirsel_core_ids::published::FRONT_OBSERVER_AVAILABLE,
    ))?;
    let mut meter = Meter::new(metrics);
    if profile {
        meter.profile_image_index();
    }
    Ok(meter)
}

impl<'a> Output<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn checked(
        product: &'a hirsel_core_driver::CheckProduct,
        reach: Option<&'a hirsel_core_driver::Reachable<'a>>,
        accepted: bool,
        json: bool,
        image: Option<String>,
        native: Option<BuildProduct>,
        module_unsupported: Option<String>,
        fix: Option<&'a fix::Run>,
        stopped: Option<String>,
    ) -> std::io::Result<Self> {
        let mut output = Self {
            accepted,
            root: if json {
                product.root.to_string()
            } else {
                String::new()
            },
            files: product.files.len(),
            checked_definitions: product.checked_definitions(),
            rechecked: product.rechecked.len(),
            source_bytes: product.bytes,
            diagnostics: if let Some(r) = reach {
                product.diagnostics_for(r.diagnostics.iter().copied())?
            } else {
                product.machine_diagnostics()?
            },
            incomplete: if let Some(r) = reach {
                product.incomplete_for(r.incomplete.iter().copied())?
            } else {
                product.machine_incomplete()?
            },
            resources: if let Some(r) = reach {
                product.resources_for(&r.resources)?
            } else {
                product.machine_resources()?
            },
            image,
            native,
            module_unsupported,
            fix,
            stopped: stopped.or_else(|| {
                reach
                    .and_then(|r| r.instances.as_ref().err())
                    .filter(|e| e.resource_instance().is_none())
                    .map(|e| match e {
                        hirsel_core_driver::InstanceStop::Unsupported(_) => e.to_string(),
                        _ => format!("instances: {e}"),
                    })
            }),
            sizing: None,
            driver_view: None,
            reachable: reach.map(|r| ReachableOutput {
                bodies: r.bodies,
                declarations: r.declarations,
                census: r.census(),
                first_stops: &r.first_stops,
            }),
        };
        if json && let Some(run) = fix {
            run.decorate(&mut output.diagnostics);
        }
        Ok(output)
    }
}

impl Output<'_> {
    pub(super) fn size_for_check(
        &mut self,
        product: &hirsel_core_driver::CheckProduct,
        sizing: Option<&hirsel_core_ids::DefPath>,
        target: &str,
        root_limit: Option<u64>,
    ) {
        let Some(sizing) = sizing.filter(|_| self.accepted) else {
            return;
        };
        let evidence = product
            .sizing_evidence(sizing, target, root_limit)
            .map_err(|problem| -> Box<dyn std::error::Error> { problem.into() })
            .and_then(|raw| crate::sizing::read(&raw));
        match evidence {
            Ok(evidence) => self.sizing = Some(evidence),
            Err(problem) => {
                self.accepted = false;
                self.stopped = Some(format!("sizing: {problem}"));
            }
        }
    }

    pub(super) fn measure_build(
        &self,
        command: &str,
        undelivered: Option<&BuildProduct>,
        meter: &mut Meter,
    ) {
        if let Some(build) = self.native.as_ref().or(undelivered) {
            match call::<u8>((
                2u8,
                command,
                build.compiled as u64,
                build.linked,
                build.reach.std_lowered as u64,
            )) {
                1 => meter.finish("build store/hit"),
                2 => meter.finish("build store/miss"),
                _ => {}
            }
        }
    }

    pub(super) fn publish_record(
        &self,
        key: Option<hirsel_core_ids::ContentHash>,
        record: Option<&hirsel_core_driver::request_record::Request>,
        product: &hirsel_core_driver::CheckProduct,
        reach: Option<&hirsel_core_driver::Reachable<'_>>,
        undelivered: Option<&BuildProduct>,
        meter: &mut Meter,
    ) -> std::io::Result<()> {
        use hirsel_core_driver::request_record::{Answer, Value, publish};
        // A stopped request records only a failed output write after a stored build.
        if let (Some(key), Some(record)) = (key, record)
            && (self.stopped.is_none() || undelivered.is_some())
            && let Some(value) = Value::of(Answer {
                product,
                diagnostics: &self.diagnostics,
                incomplete: &self.incomplete,
                resources: &self.resources,
                reach,
                native: self.native.as_ref().or(undelivered),
            })
        {
            publish(record.cas(), record.remote(), key, value)?;
            meter.finish("request record/publish");
        }
        Ok(())
    }
}

/// Answer `inspect --foreign-header` or `--foreign-abi`, which read the
/// request alone, before any check; whether `query` asked for one.
pub(super) fn foreign_header(
    query: Option<(
        &hirsel_core_ids::DefPath,
        hirsel_core_driver::foreign_header::Print,
    )>,
    request: &hirsel_core_driver::CheckRequest,
    manifested: Option<hirsel_core_driver::foreign_header::Manifested>,
    paths: &hirsel_core_driver::diagnostics::DiagnosticPaths,
) -> Result<bool, Box<dyn std::error::Error>> {
    let Some((module, print)) = query else {
        return Ok(false);
    };
    let manifested = manifested.ok_or("inspect --foreign-header requires a foreign manifest")?;
    let facts = hirsel_core_driver::foreign_header::header_facts(
        request.inputs.clone(),
        module,
        &manifested,
        print,
        paths,
    )?;
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.foreign-header.v1",
        include_bytes!(concat!("../../foreign-header.", "ir")),
        include_bytes!(concat!("../../foreign-header.", "digest")),
        facts,
    )?;
    print!("{}", std::str::from_utf8(&bytes)?);
    Ok(true)
}

pub(super) fn render_check_diagnostics(
    product: &hirsel_core_driver::CheckProduct,
    sources: &hirsel_core_driver::SourceFiles,
) -> std::io::Result<()> {
    super::launch::render_diagnostics(
        sources,
        &product.machine_diagnostics()?,
        &product.machine_incomplete()?,
        &product.machine_resources()?,
    )
}

pub(super) fn check_result(
    checked: std::io::Result<hirsel_core_driver::checked::Checked>,
    sources: &hirsel_core_driver::SourceFiles,
    _command: &str,
    json: bool,
) -> std::io::Result<hirsel_core_driver::checked::Checked> {
    if let Err(error) = &checked
        && let Some(refusal) = error
            .get_ref()
            .and_then(|cause| cause.downcast_ref::<hirsel_core_driver::checked::RejectedCheck>())
        && !json
    {
        render_check_diagnostics(&refusal.product, sources)?;
    }
    checked
}

pub(super) fn output_kind(command: &str, emit: Option<&str>) -> Result<OutputKind, String> {
    call::<Result<u8, String>>((3u8, command, emit)).map(tag_kind)
}

pub(super) fn admit_target(target: &str, output: OutputKind) -> Result<(), String> {
    let target = crate::toolchain::native_target(target)?;
    target
        .admits(output)
        .map_err(|reason| format!("{}: {reason}", target.triple()))
}

pub(super) fn launch_scratch(
    store: &hirsel_store::Store,
    command: &str,
    private: bool,
) -> std::io::Result<Option<hirsel_store::Scratch>> {
    (private && matches!(command, "run" | "test"))
        .then(|| store.scratch())
        .transpose()
}

pub(super) fn default_path(kind: OutputKind) -> PathBuf {
    call::<String>((4u8, kind_tag(kind))).into()
}

pub(super) fn take_emit(options: &mut Vec<Opt>) -> Result<Option<String>, String> {
    let emit = options
        .extract_if(.., |option| matches!(option, Opt::Emit(_)))
        .filter_map(|option| match option {
            Opt::Emit(value) => Some(value),
            _ => None,
        })
        .last();
    let has_opt_goal = options.iter().any(|o| matches!(o, Opt::OptGoal(_)));
    call::<Result<(), String>>((5u8, emit.as_deref(), has_opt_goal))?;
    Ok(emit)
}

impl CompilerFlags {
    pub(super) fn test_recording(&self) -> bool {
        self.test_replay || self.test_laws || self.test_schedule.debug
    }

    pub(super) fn admit_opt_goal(
        &self,
        specialized: bool,
        output_kind: OutputKind,
    ) -> Result<(), String> {
        let disallowed = bits(&[
            specialized,
            self.recipe_root.is_some(),
            self.release_manifest.is_some(),
            self.coverage.on(),
            self.test_schedule.test_sweep.is_some(),
            self.test_schedule
                .engines
                .contains(&hirsel_test_runner::test_run::Engine::Eval),
            self.test_recording(),
            self.recording_build == Some(true),
            self.logical_charge_report.is_some(),
        ]);
        call((
            6u8,
            self.opt_goal.is_some(),
            kind_tag(output_kind),
            disallowed,
        ))
    }
}

pub(super) fn validate_target_and_flags(
    command: &str,
    output: OutputKind,
    flags: &CompilerFlags,
) -> Result<(), String> {
    let mask = bits(&[
        flags.install_root.is_some(),
        flags.store.is_some(),
        flags.image_path.is_some(),
        flags.explicit_runtime,
        flags.explicit_target,
        !flags.additional_runtimes.is_empty(),
        flags.additional_runtimes.contains_key(&Flavour::EMBEDDED),
        flags.no_debug_bundle,
        flags.recipe_root.is_some(),
        flags.replay_view.telemetry.is_some(),
        flags.emulator.is_some(),
        flags.sysroot.is_some(),
        flags.link_kit.is_some(),
        flags.exec_helper.is_some(),
        flags.recording_build.unwrap_or(false),
        flags.workers.is_some(),
        flags.release_manifest.is_some(),
        flags.logical_charge_report.is_some(),
        flags.release,
    ]);
    let effective = call::<Result<u8, String>>((7u8, command, kind_tag(output), mask))?;
    admit_target(&flags.target, tag_kind(effective))?;
    call((8u8, kind_tag(output), mask))
}

/// The request record a build reads and writes, when its result is recordable
/// and the build is not repairing a damaged body.
pub(super) fn active_record(
    request_key: &Option<hirsel_core_driver::request_record::Request>,
    recordable: bool,
) -> Option<&hirsel_core_driver::request_record::Request> {
    request_key
        .as_ref()
        .filter(|_| recordable && !super::launch::repairing_damaged_body())
}

#[allow(clippy::type_complexity)]
pub(super) fn answer_hit(
    hit: &hirsel_core_driver::request_record::Hit,
    (command, json, sources): (&str, bool, &hirsel_core_driver::SourceFiles),
    options: Option<&hirsel_core_driver::native::NativeOptions>,
    (runner, run_args, record_path, replay_view): (
        &hirsel_test_runner::test_run::Runner,
        Vec<String>,
        Option<&str>,
        &super::launch::ReplayView,
    ),
    (profile, streams, run_output): (
        Option<&crate::prof_command::Run>,
        Option<&[std::fs::File; 2]>,
        Option<hirsel_store::Scratch>,
    ),
    (meter, metrics, remote): (
        &mut Meter,
        Option<PathBuf>,
        Option<&hirsel_core_driver::remote::Remote>,
    ),
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let rendered = hit.render();
    let mut stopped = None;
    let native = match options.and_then(|options| hit.deliver(&options.output)) {
        Some(Ok(product)) => Some(product),
        Some(Err(error)) => {
            stopped = Some(hirsel_core_driver::executable::output_stop(&error));
            None
        }
        None => None,
    };
    meter.finish("request record/deliver");
    let reachable = rendered
        .reach
        .as_ref()
        .map(
            |(bodies, declarations, census, first_stops)| ReachableOutput {
                bodies: *bodies,
                declarations: *declarations,
                census: census.clone(),
                first_stops,
            },
        );
    let output = Output {
        accepted: rendered.accepted,
        root: if json {
            rendered.root.to_string()
        } else {
            String::new()
        },
        files: rendered.files,
        checked_definitions: rendered.checked_definitions,
        rechecked: 0,
        source_bytes: rendered.source_bytes,
        diagnostics: rendered.diagnostics,
        incomplete: rendered.incomplete,
        resources: rendered.resources,
        image: None,
        native,
        stopped,
        module_unsupported: None,
        fix: None,
        sizing: None,
        driver_view: None,
        reachable,
    };
    super::finish(
        &output,
        command,
        json,
        sources,
        runner,
        run_args,
        record_path,
        replay_view,
        profile,
        streams,
        run_output,
        None,
        None,
        meter,
        metrics,
        remote,
    )
}

pub(super) fn flavour(
    observe: bool,
    charge_observation: bool,
    test_sweep: Option<TestSweep>,
    needs_recording: bool,
    output_kind: OutputKind,
) -> Result<Flavour, String> {
    let (obs, record, embedded) = call::<Result<(u8, bool, bool), String>>((
        9u8,
        observe,
        charge_observation,
        test_sweep.map(TestSweep::name),
        needs_recording,
        kind_tag(output_kind),
    ))?;
    Ok(Flavour {
        observation: [Observation::None, Observation::Observed, Observation::Prof][obs as usize],
        record,
        embedded,
    })
}

pub(super) fn installed_std_image(
    compiler: hirsel_core_ids::CompilerIdentity,
    meter: &mut hirsel_core_driver::Meter,
    source_libraries: bool,
    image_path: Option<&std::path::Path>,
    workspace_app: Option<&hirsel_pkg::package_dir::PackageDir>,
    installed: Option<&hirsel_core_driver::installation::Installed>,
    dev: Option<&mut hirsel_core_driver::dev_build::Build<'_>>,
) -> std::io::Result<Option<std::sync::Arc<hirsel_core_driver::CoreImage>>> {
    let installed_std = if !source_libraries
        && image_path.is_none()
        && workspace_app
            .map(|app| app.needs_std())
            .transpose()?
            .unwrap_or(true)
        && let Some(installed) = installed
    {
        if let Some(build) = dev {
            build.installed_product(installed, compiler, "std")?
        } else {
            installed.product(compiler, "std")?
        }
    } else {
        None
    };
    meter.result.image_selection = Some(call((
        10u8,
        image_path.is_some(),
        installed_std.is_some(),
        source_libraries,
        installed.is_some(),
    )));
    Ok(installed_std)
}

pub(super) fn emit_product(command: &str, value: serde_json::Value, rebuilt: bool, json: bool) {
    if json {
        use hirsel_cli_output::{ContractMode, Effect, Envelope};
        let mut env = Envelope::read(command.to_owned());
        env.contract = ContractMode::Execute;
        env.set_result(value);
        let effect = if rebuilt {
            Effect::Committed
        } else {
            Effect::None
        };
        env.set_outcome("Published", effect);
        env.render(true);
    } else {
        println!("{value}");
    }
}

pub(super) fn recipe_backend(
    recipe: hirsel_core_ir::release_recipe::Backend,
    flag: Option<Backend>,
) -> Result<Backend, String> {
    let recipe_tag = u8::from(matches!(
        recipe,
        hirsel_core_ir::release_recipe::Backend::Llvm
    ));
    let flag_tag = flag.map(|b| u8::from(b == Backend::Llvm));
    let tag = call::<Result<u8, String>>((11u8, recipe_tag, flag_tag))?;
    Ok([Backend::Cranelift, Backend::Llvm][tag as usize])
}

pub(super) fn compute_product(
    swift: bool,
    written: Option<&str>,
    flag: bool,
) -> Result<bool, String> {
    call((12u8, swift, written, flag))
}

pub(super) fn compute_emit(
    kind: Option<&str>,
    target_kind: u8,
    triple: Option<&str>,
    sdk: bool,
    has_cc: bool,
) -> Result<(bool, String), String> {
    call((13u8, kind, target_kind, triple, sdk, has_cc))
}

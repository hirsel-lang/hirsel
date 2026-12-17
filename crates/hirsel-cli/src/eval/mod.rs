pub(crate) mod desk;
pub(crate) mod desk_host;
mod reply;

pub(crate) use reply::{
    EvalDiagnostic, EvalReceipt, EvalWireReply, OverlayDiffEntry, ReplayEventEntry,
    reply_to_lsp_json,
};

use crate::launcher::session::DeskTarget;
use desk_host::{
    DESK_EXCHANGE_DEF, DESK_HISTORY_DEF, DESK_WRITE_DEF, DeskHost, DeskState, DeskTransport,
    DevDeskTransport, plan_eval_desk_package,
};
use hirsel_cli_args::{EvalOption as Opt, Request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::validation::EvaluateRefused;
use hirsel_core_driver::{
    CheckProduct, CheckRequest, CoreImage, Driver, LibraryInput, Meter, PackageProduct,
    dev_build::{Build, Session},
};
use hirsel_core_eval::eval_host::{EvalStatus, run_eval};
use hirsel_core_ids::{CompilerIdentity, DefPath, PackageId};
use hirsel_core_resolve::{CapturedSource, CorpusManifest, ModuleSource, PackageManifest};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

const DEFAULT_ACTIVATIONS: usize = 64;

const EVAL_MODULE: &str = "__hirsel_eval";
const EVAL_ENTRY: &str = "__eval_main";
const EVAL_SINK: &str = "__eval_sink";
const EVAL_EVENT_SINK: &str = "__eval_event_sink";

fn cached_std_image(compiler: CompilerIdentity) -> Result<(Arc<CoreImage>, bool), String> {
    static CACHE: OnceLock<Mutex<Option<(CompilerIdentity, Arc<CoreImage>)>>> = OnceLock::new();
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap();
    if let Some((id, image)) = guard.as_ref()
        && *id == compiler
    {
        return Ok((Arc::clone(image), true));
    }
    let store = std::env::temp_dir().join(format!("hirsel-eval-std-{}", std::process::id()));
    let image = PackageProduct::bundled_std(compiler, &store, &mut Meter::new(false))
        .map_err(|e| e.to_string())?
        .image;
    *guard = Some((compiler, Arc::clone(&image)));
    Ok((image, false))
}

fn eval_program(input: Vec<u8>) -> Result<Vec<u8>, String> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: OnceLock<Result<Box<Program>, String>> = OnceLock::new();
    let run = PROGRAM
        .get_or_init(|| {
            hirsel_core_eval::validate::prepare_program(
                "hirsel.eval-desk-package.v1",
                include_bytes!(concat!("../../eval-desk-package.", "ir")),
                include_bytes!(concat!("../../eval-desk-package.", "digest")),
            )
            .map(|f| Box::new(f) as Box<Program>)
        })
        .as_ref()
        .map_err(Clone::clone)?;
    run(input)
}

fn report<T: serde::de::DeserializeOwned>(facts: &impl serde::Serialize) -> Result<T, String> {
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    let input = encode_fixed(facts).map_err(|e| e.to_string())?;
    read_fixed(&eval_program(input)?).map_err(|e| e.to_string())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct EvalReplaySpec {
    pub(crate) entry_path: String,
    pub(crate) entry_kind: String,
    pub(crate) args_hex: String,
    pub(crate) caller_issuer: u8,
    pub(crate) caller_subject_hex: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) history: Option<EvalHistory>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) event_meta_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) event_meta_error: Option<String>,
}

/// The dev history reader lease a replay reads through, and the call context it replays with.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct EvalHistory {
    pub(crate) token: u64,
    pub(crate) version: u64,
    pub(crate) at: u64,
    pub(crate) seed: u64,
    pub(crate) trace_hex: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct EvalWireRequest {
    pub(crate) source: String,
    pub(crate) is_module: bool,
    pub(crate) in_package: Option<String>,
    pub(crate) dev_dir: Option<String>,
    pub(crate) at_selector: Option<String>,
    pub(crate) step_limit: u64,
    pub(crate) byte_limit: u64,
    pub(crate) row_limit: u64,
    pub(crate) read_limit: u64,
    pub(crate) trace: bool,
    #[serde(default)]
    pub(crate) what_if: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) replay: Option<EvalReplaySpec>,
    pub(crate) libraries: Option<String>,
}

impl Default for EvalWireRequest {
    fn default() -> Self {
        serde_json::from_slice(&eval_program(vec![5]).expect("sealed eval defaults"))
            .expect("eval request")
    }
}

fn parse_u64_flag(name: &str, text: &str) -> Result<u64, Box<dyn std::error::Error>> {
    let val = text
        .parse::<u64>()
        .map_err(|_| format!("{name} expects a positive integer, got `{text}`"))?;
    if val == 0 {
        return Err(format!("{name} must be at least 1").into());
    }
    Ok(val)
}

fn parse_dev_target(selector: Option<&str>) -> Result<DeskTarget, String> {
    let Some(text) = selector else {
        return Ok(DeskTarget::Latest);
    };
    if text == "latest" {
        return Ok(DeskTarget::Latest);
    }
    if let Some(rest) = text.strip_prefix("version:") {
        if let Some((b, v)) = rest.split_once(',') {
            let branch = b
                .parse::<u32>()
                .map_err(|_| format!("invalid selector `{text}`"))?;
            let ver = v
                .parse::<u64>()
                .map_err(|_| format!("invalid selector `{text}`"))?;
            return Ok(DeskTarget::Version(branch, ver));
        }
        let ver = rest
            .parse::<u64>()
            .map_err(|_| format!("invalid selector `{text}`"))?;
        return Ok(DeskTarget::Version(0, ver));
    }
    if let Some(rest) = text.strip_prefix("at:")
        && let Some((b, ms)) = rest.split_once(',')
    {
        let branch = b
            .parse::<u32>()
            .map_err(|_| format!("invalid selector `{text}`"))?;
        let millis = ms
            .parse::<u64>()
            .map_err(|_| format!("invalid selector `{text}`"))?;
        return Ok(DeskTarget::At(branch, millis));
    }
    Err(format!(
        "unsupported --at selector `{text}`; expected latest, version:[BRANCH,]V or at:BRANCH,MS"
    ))
}

pub(crate) fn run(
    compiler: CompilerIdentity,
    request: Request<Opt>,
) -> Result<i32, Box<dyn std::error::Error>> {
    let Some(input) = request.positional else {
        return Err("hirsel eval requires an expression, FILE.hirsel, or -".into());
    };
    let mut wire = EvalWireRequest::default();
    let mut use_dev = false;
    let mut store_source: Option<String> = None;
    let mut json_output = false;

    for opt in request.options {
        match opt {
            Opt::EvalDev => use_dev = true,
            Opt::InPackage(dir) => wire.in_package = Some(dir),
            Opt::EvalStore(src) => store_source = Some(src),
            Opt::DeskAt(sel) => wire.at_selector = Some(sel),
            Opt::StepLimit(n) => wire.step_limit = parse_u64_flag("--step-limit", &n)?,
            Opt::ByteLimit(n) => wire.byte_limit = parse_u64_flag("--byte-limit", &n)?,
            Opt::RowLimit(n) => wire.row_limit = parse_u64_flag("--row-limit", &n)?,
            Opt::ReadLimit(n) => wire.read_limit = parse_u64_flag("--read-limit", &n)?,
            Opt::EvalTrace => wire.trace = true,
            Opt::EvalWhatIf => wire.what_if = true,
            Opt::Libraries(root) => wire.libraries = Some(root),
            Opt::Json => json_output = true,
        }
    }

    if input == "-" {
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf)?;
        wire.source = buf;
        wire.is_module = true;
    } else if input.ends_with(".hirsel") && Path::new(&input).is_file() {
        wire.source = std::fs::read_to_string(&input)?;
        wire.is_module = true;
    } else {
        wire.source = input;
        wire.is_module = false;
    }

    if let Some(src) = &store_source {
        if src == "dev" {
            use_dev = true;
            wire.dev_dir = Some(wire.in_package.clone().unwrap_or_else(|| ".".into()));
        } else if let Some(dir) = src.strip_prefix("dev:") {
            use_dev = true;
            let chosen = if dir.is_empty() { "." } else { dir };
            wire.dev_dir = Some(chosen.to_owned());
        } else {
            return Err(format!("eval --store currently supports dev[:DIR]; got `{src}`").into());
        }
    } else if use_dev {
        wire.dev_dir = Some(wire.in_package.clone().unwrap_or_else(|| ".".into()));
    }

    if wire.what_if && !use_dev {
        return Err("--what-if requires --dev or --store".into());
    }

    if let Some(dir) = &wire.in_package {
        wire.in_package = Some(
            std::fs::canonicalize(dir)
                .map_err(|e| format!("invalid --in-package `{dir}`: {e}"))?
                .to_string_lossy()
                .into_owned(),
        );
    }
    if let Some(dir) = &wire.dev_dir {
        let canon = std::fs::canonicalize(dir)
            .map_err(|e| format!("invalid dev directory `{dir}`: {e}"))?;
        wire.dev_dir = Some(canon.to_string_lossy().into_owned());
        if wire.in_package.is_none() {
            wire.in_package = wire.dev_dir.clone();
        }
    }

    let reply = if use_dev {
        let dev_dir = wire.dev_dir.as_deref().unwrap_or(".");
        crate::request::launch::dev::control::eval_on_dev(Path::new(dev_dir), &wire)
            .map_err(|why| format!("eval --dev: {why}"))?
    } else {
        execute_standalone(compiler, &wire)
    };

    let (stdout, stderr) = reply.terminal(json_output)?;
    print!("{stdout}");
    eprint!("{stderr}");
    Ok(reply.exit_code)
}

/// Execute inside `--dev-build-worker`, reusing `session`'s cached `CoreImage`,
/// `PackageCache`, and `WorkspaceCache` WITHOUT touching `session.place_link`,
/// `bodies`, `signatures`, `rows`, `headers`, or `declared`.
pub(crate) fn execute_warm(
    compiler: CompilerIdentity,
    session: &mut Session,
    req: &EvalWireRequest,
) -> EvalWireReply {
    let mut build = Build::new(session, None);
    let installed = hirsel_host_tools::compiler_executable()
        .ok()
        .and_then(|exe| {
            hirsel_core_driver::installation::Installed::discover(&exe)
                .ok()
                .flatten()
        });
    let image = if req.libraries.is_none() {
        match installed.as_ref().and_then(|inst| {
            build
                .installed_product(inst, compiler, "std")
                .ok()
                .flatten()
        }) {
            Some(img) => Ok((img, true)),
            None => cached_std_image(compiler),
        }
    } else {
        Err(String::new())
    };
    let (std_image, warm) = match image {
        Ok((img, w)) => (Some(img), w),
        Err(_) => (None, true),
    };
    let mut driver = Driver::new(compiler);
    let mut dev_transport = req.dev_dir.as_ref().map(|dir| DevDeskTransport {
        directory: dir.clone(),
    });
    let transport: Option<&mut dyn DeskTransport> =
        dev_transport.as_mut().map(|t| t as &mut dyn DeskTransport);
    execute_with_driver(
        &mut driver,
        std_image,
        warm,
        req,
        &BTreeMap::new(),
        transport,
        None,
    )
}

pub(crate) fn execute_standalone(
    compiler: CompilerIdentity,
    req: &EvalWireRequest,
) -> EvalWireReply {
    let (std_image, warm) = if req.libraries.is_none() {
        match cached_std_image(compiler) {
            Ok((img, w)) => (Some(img), w),
            Err(e) => return EvalWireReply::error_reply(1, e, "EVAL"),
        }
    } else {
        (None, false)
    };
    let mut driver = Driver::new(compiler);
    let mut dev_transport = req.dev_dir.as_ref().map(|dir| DevDeskTransport {
        directory: dir.clone(),
    });
    let transport: Option<&mut dyn DeskTransport> =
        dev_transport.as_mut().map(|t| t as &mut dyn DeskTransport);
    execute_with_driver(
        &mut driver,
        std_image,
        warm,
        req,
        &BTreeMap::new(),
        transport,
        None,
    )
}

pub(crate) fn eval_in_editor(
    driver: &mut Driver,
    std_image: Option<&Arc<CoreImage>>,
    package_dir: Option<&Path>,
    overlays: &BTreeMap<PathBuf, Vec<u8>>,
    store_dir: &Path,
    expr: &str,
) -> EvalWireReply {
    let req = EvalWireRequest {
        source: expr.to_owned(),
        is_module: false,
        in_package: package_dir.map(|p| p.to_string_lossy().into_owned()),
        step_limit: 2_000_000,
        byte_limit: 16 << 20,
        ..EvalWireRequest::default()
    };
    execute_with_driver(
        driver,
        std_image.cloned(),
        std_image.is_some(),
        &req,
        overlays,
        None,
        Some(store_dir),
    )
}

pub(crate) fn execute_with_driver(
    driver: &mut Driver,
    std_image: Option<Arc<CoreImage>>,
    warm: bool,
    req: &EvalWireRequest,
    overlays: &BTreeMap<PathBuf, Vec<u8>>,
    transport: Option<&mut dyn DeskTransport>,
    store_dir: Option<&Path>,
) -> EvalWireReply {
    let mut desk_head = None;
    let mut reply = execute_at_head(
        driver,
        std_image,
        warm,
        req,
        overlays,
        transport,
        store_dir,
        &mut desk_head,
    );
    reply.desk_head = desk_head;
    reply
}

#[allow(clippy::too_many_arguments)]
fn execute_at_head(
    driver: &mut Driver,
    std_image: Option<Arc<CoreImage>>,
    warm: bool,
    req: &EvalWireRequest,
    overlays: &BTreeMap<PathBuf, Vec<u8>>,
    transport: Option<&mut dyn DeskTransport>,
    store_dir: Option<&Path>,
    desk_head: &mut Option<u64>,
) -> EvalWireReply {
    let check_started = Instant::now();
    let target_boundary = match parse_dev_target(req.at_selector.as_deref()) {
        Ok(t) => t,
        Err(msg) => return EvalWireReply::error_reply(1, msg, "EVAL"),
    };
    let mut desk_state = transport.map(|t| {
        let desk = DeskState::new(
            t,
            target_boundary,
            req.row_limit,
            req.read_limit,
            req.trace,
            req.what_if,
        );
        match req.replay.as_ref().and_then(|spec| spec.history.as_ref()) {
            Some(history) => desk.with_history(history.token, req.byte_limit),
            None => desk,
        }
    });
    let catalog_collections = if let Some(desk) = desk_state.as_mut() {
        match desk.fetch_catalog() {
            Ok((head, cols)) => {
                *desk_head = Some(head);
                Some(cols)
            }
            Err(err) => return EvalWireReply::error_reply(1, err, "DESK"),
        }
    } else {
        None
    };

    let has_desk = desk_state.is_some();
    let (mut check_request, entry_def, sink_def, event_sink_def, _temp_store) =
        match build_check_request(
            req,
            has_desk,
            catalog_collections.as_deref(),
            overlays,
            store_dir,
        ) {
            Ok(built) => built,
            Err(err) => return EvalWireReply::error_reply(1, err, "EVAL"),
        };

    if let Some(image) = std_image
        && req.libraries.is_none()
    {
        let _ = check_request.use_image(image);
    }

    let product = match driver.check(check_request, &mut Meter::new(false)) {
        Ok(product) => product,
        Err(error) => {
            if let Some(rejected) = error
                .get_ref()
                .and_then(|e| e.downcast_ref::<hirsel_core_driver::checked::RejectedCheck>())
            {
                return diagnostics_reply(&rejected.product, check_started, warm);
            }
            return EvalWireReply::error_reply(1, error.to_string(), "EVAL");
        }
    };
    if !product.accepted() {
        return diagnostics_reply(&product, check_started, warm);
    }

    let sink_str = sink_def.to_string();
    let event_sink_str = event_sink_def.as_ref().map(ToString::to_string);
    let mut allowed: Vec<&str> = vec![sink_str.as_str()];
    if let Some(event_sink) = event_sink_str.as_deref() {
        allowed.push(event_sink);
    }
    if has_desk {
        allowed.push(DESK_EXCHANGE_DEF);
        allowed.push(DESK_WRITE_DEF);
        if req.replay.is_some() {
            allowed.push(DESK_HISTORY_DEF);
        }
    }
    let host_target = hirsel_core_driver::host::HOST_TARGET.into();
    let (module, entry_func, revisions) = match product.eval_code_with_scopes(
        &entry_def,
        host_target,
        &allowed,
        req.replay.is_some(),
    ) {
        Ok(admitted) => admitted,
        Err(EvaluateRefused::Code(cause)) => {
            return EvalWireReply::error_reply(1, format!("eval refused: {cause}"), "EVAL-ADMIT");
        }
        Err(EvaluateRefused::Unbuilt(why)) => {
            return EvalWireReply::error_reply(1, why, "EVAL");
        }
    };
    let check_ms = check_started.elapsed().as_secs_f64() * 1000.0;

    let eval_started = Instant::now();
    let mut host = match desk_state {
        Some(desk) => DeskHost::with_desk(sink_def, event_sink_def, desk),
        None => DeskHost::pure(sink_def),
    };
    let outcome = run_eval(
        module,
        entry_func,
        req.step_limit,
        req.byte_limit,
        DEFAULT_ACTIVATIONS,
        &mut host,
        &revisions,
    );
    let eval_ms = eval_started.elapsed().as_secs_f64() * 1000.0;

    let (rows_read, bytes_read, exchanges, serial_gets, desk_cap, trace, diff) = match host.desk {
        Some(desk) => {
            let diff = desk.overlay_diff();
            (
                desk.rows_read,
                desk.bytes_read,
                desk.exchanges,
                desk.serial_gets,
                desk.capped,
                desk.trace,
                diff,
            )
        }
        None => (0, 0, 0, 0, None, Vec::new(), Vec::new()),
    };
    let (kind, causes, stop, reached) = match outcome.status {
        EvalStatus::Returned => (0u8, vec![], None, None),
        EvalStatus::OutOfTime => (1, vec![], None, None),
        EvalStatus::Capacity => (2, vec![], None, None),
        EvalStatus::Activations => (3, vec![], None, None),
        EvalStatus::HostMemory => (4, vec![], None, None),
        EvalStatus::Failed(causes) => (5, causes, None, None),
        EvalStatus::Stopped(stop, at) => (6, vec![], Some(format!("{stop:?}")), at),
    };
    #[derive(Deserialize)]
    struct Outcome {
        exit: u8,
        status: String,
        cap: Option<String>,
        notes: Vec<String>,
        causes: Vec<String>,
    }
    let Outcome {
        exit,
        status,
        cap,
        notes,
        causes,
    } = report(&(3u8, kind, desk_cap, serial_gets, causes, stop, reached))
        .expect("sealed eval outcome");
    let mut reply = EvalWireReply {
        exit_code: exit.into(),
        causes,
        trace,
        receipt: EvalReceipt {
            status,
            cap,
            steps: outcome.steps,
            peak_bytes: outcome.peak_bytes,
            rows_read,
            bytes_read,
            exchanges,
            check_ms,
            eval_ms,
            warm,
            notes,
        },
        ..Default::default()
    };
    if exit == 0 {
        let (value, json) = host.captured.unwrap_or_else(|| ("()".into(), Value::Null));
        reply.value = Some(value);
        reply.json = Some(json);
        reply.diff = diff;
        reply.events = host.events;
    }
    reply
}

fn diagnostics_reply(product: &CheckProduct, started: Instant, warm: bool) -> EvalWireReply {
    let mut diagnostics = Vec::new();
    if let Ok(list) = product.machine_diagnostics() {
        for d in list {
            let (file, line, column) = d
                .primary
                .as_ref()
                .map(|site| (Some(site.module.clone()), site.line, site.column))
                .unwrap_or((None, None, None));
            diagnostics.push(EvalDiagnostic {
                rule: d.rule.unwrap_or_default(),
                message: d.message,
                file,
                line,
                column,
            });
        }
    }
    if diagnostics.is_empty()
        && let Ok(list) = product.machine_resources()
    {
        for d in list {
            diagnostics.push(EvalDiagnostic {
                rule: "PROG-6".into(),
                message: d.message,
                file: d.primary.as_ref().map(|s| s.module.clone()),
                line: d.primary.as_ref().and_then(|s| s.line),
                column: d.primary.as_ref().and_then(|s| s.column),
            });
        }
    }
    if diagnostics.is_empty() {
        diagnostics.push(EvalDiagnostic {
            rule: "EVAL".into(),
            message: "the compiler refused the eval source".into(),
            file: None,
            line: None,
            column: None,
        });
    }
    let mut reply = EvalWireReply::diagnostics(1, diagnostics);
    reply.receipt.check_ms = started.elapsed().as_secs_f64() * 1000.0;
    reply.receipt.warm = warm;
    reply
}

fn build_check_request(
    req: &EvalWireRequest,
    has_desk: bool,
    collections: Option<&[desk::Collection]>,
    overlays: &BTreeMap<PathBuf, Vec<u8>>,
    store_dir: Option<&Path>,
) -> Result<
    (
        CheckRequest,
        DefPath,
        DefPath,
        Option<DefPath>,
        Option<tempfile::TempDir>,
    ),
    String,
> {
    let (temp_store, store_path) = match store_dir {
        Some(dir) => (None, dir.to_path_buf()),
        None => {
            let td = tempfile::tempdir().map_err(|e| e.to_string())?;
            let path = td.path().to_path_buf();
            (Some(td), path)
        }
    };
    let libraries = req.libraries.as_deref().map(Path::new);
    let (mut check_req, head_pkg) = if let Some(dir) = &req.in_package {
        let app = hirsel_pkg_registry::package_resolve::open_directory(
            Path::new(dir),
            libraries,
            hirsel_core_driver::installation::installed_packages,
        )
        .map_err(|e| e.to_string())?;
        let head_id = app.package.package.clone();
        let mut cr =
            CheckRequest::from_app(app, libraries, &store_path).map_err(|e| e.to_string())?;
        cr.entry = None;
        if !overlays.is_empty() {
            for pkg in &mut cr.inputs.packages {
                for src in &mut pkg.sources {
                    if let Some(bytes) = overlays.get(&src.file) {
                        src.captured = Some(CapturedSource {
                            on_disk: false,
                            bytes: bytes.clone().into(),
                            name: src
                                .file
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned()),
                            test: false,
                        });
                    }
                }
            }
        }
        (cr, head_id)
    } else {
        let core = match libraries {
            Some(root) => PackageManifest::directory(
                &root.join("core"),
                hirsel_core_driver::package("core"),
                true,
            )
            .map_err(|e| e.to_string())?,
            None => PackageProduct::bundled_manifest(Path::new("core/core")),
        };
        let std = match libraries {
            Some(root) => CheckRequest::source_std(&root.join("std")).map_err(|e| e.to_string())?,
            None => PackageProduct::bundled_std_manifest(Path::new("core/std")),
        };
        let head_id = PackageId::v1("local/eval");
        let head = PackageManifest {
            comptime: Default::default(),
            package: head_id.clone(),
            sources: Vec::new(),
            dependencies: vec![
                hirsel_core_driver::package("core"),
                hirsel_core_driver::package("std"),
            ],
            namespace: None,
            toolchain: false,
        };
        (
            CheckRequest {
                inputs: CorpusManifest {
                    core: hirsel_core_driver::package("core"),
                    packages: vec![core, std, head],
                },
                store: store_path,
                library: LibraryInput::Sources,
                entry: None,
                manifest: None,
            },
            head_id,
        )
    };

    if has_desk {
        let (desk_pkg, schema_src) = plan_eval_desk_package(collections)?;
        let desk_id = PackageId::v1("desk");
        let std_pos = check_req
            .inputs
            .packages
            .iter()
            .position(|p| p.package == PackageId::v1("std"))
            .map(|i| i + 1)
            .unwrap_or_else(|| check_req.inputs.packages.len().saturating_sub(1));
        check_req.inputs.packages.insert(std_pos, desk_pkg);
        if let Some(head) = check_req.inputs.packages.last_mut() {
            if !head.dependencies.contains(&desk_id) {
                head.dependencies.push(desk_id.clone());
            }
            if let Some(ns) = head.namespace.as_mut() {
                ns.aliases.insert("desk".into(), desk_id);
            }
            if let Some(schema_src) = schema_src {
                head.sources.push(ModuleSource {
                    file: PathBuf::from("__hirsel_eval_schema.hirsel"),
                    package_path: None,
                    modules: vec!["schema".into()],
                    signatures: false,
                    foreign: None,
                    captured: Some(CapturedSource {
                        on_disk: false,
                        bytes: schema_src.into(),
                        name: Some("schema.hirsel".into()),
                        test: false,
                    }),
                });
            }
        }
    }

    let (target_module, has_event_sink) = if let Some(spec) = &req.replay {
        let need_store_helper = has_desk && spec.entry_kind != "Compute";
        let head = check_req
            .inputs
            .packages
            .last()
            .ok_or_else(|| "missing head package for replay".to_owned())?;
        let (module, wrapper, store_helper, runner_helper) =
            plan_eval_replay(head, spec, need_store_helper)?;
        let inject = |packages: &mut [PackageManifest], pkg_name: &str, helper: String| {
            let desk_id = PackageId::v1("desk");
            if let Some(pkg) = packages
                .iter_mut()
                .find(|p| p.package == PackageId::v1(pkg_name))
            {
                if !pkg.dependencies.contains(&desk_id) {
                    pkg.dependencies.push(desk_id.clone());
                }
                if let Some(ns) = pkg.namespace.as_mut() {
                    ns.aliases.insert("desk".into(), desk_id);
                }
                let file_name = format!("__hirsel_dev_replay_{pkg_name}.hirsel");
                pkg.sources.push(ModuleSource {
                    file: PathBuf::from(&file_name),
                    package_path: None,
                    modules: vec![pkg_name.into()],
                    signatures: false,
                    foreign: None,
                    captured: Some(CapturedSource {
                        on_disk: false,
                        bytes: helper.into_bytes().into(),
                        name: Some(file_name),
                        test: false,
                    }),
                });
            }
        };
        if !store_helper.is_empty() {
            inject(&mut check_req.inputs.packages, "store", store_helper);
        }
        let has_event_sink = !runner_helper.is_empty();
        if has_event_sink {
            inject(&mut check_req.inputs.packages, "runner", runner_helper);
        }
        let head = check_req.inputs.packages.last_mut().unwrap();
        head.sources.push(ModuleSource {
            file: PathBuf::from("__hirsel_replay.hirsel"),
            package_path: None,
            modules: vec![module.clone()],
            signatures: true,
            foreign: None,
            captured: Some(CapturedSource {
                on_disk: false,
                bytes: wrapper.into_bytes().into(),
                name: Some("<replay>".into()),
                test: false,
            }),
        });
        (module, has_event_sink)
    } else {
        let wrapper = build_wrapper_source(&req.source, req.is_module, has_desk);
        if let Some(head) = check_req.inputs.packages.last_mut() {
            head.sources.push(ModuleSource {
                file: PathBuf::from(format!("{EVAL_MODULE}.hirsel")),
                package_path: None,
                modules: vec![EVAL_MODULE.into()],
                signatures: true,
                foreign: None,
                captured: Some(CapturedSource {
                    on_disk: false,
                    bytes: wrapper.into_bytes().into(),
                    name: Some("<expr>".into()),
                    test: false,
                }),
            });
        }
        (EVAL_MODULE.to_owned(), false)
    };

    let entry_def = DefPath::from_full(&format!(
        "{}@{}/{target_module}/{EVAL_ENTRY}",
        head_pkg.name, head_pkg.version
    ))
    .ok_or_else(|| "failed to build eval entry path".to_owned())?;
    let sink_def = DefPath::from_full(&format!(
        "{}@{}/{target_module}/{EVAL_SINK}",
        head_pkg.name, head_pkg.version
    ))
    .ok_or_else(|| "failed to build eval sink path".to_owned())?;
    let event_sink_def = if has_event_sink {
        Some(
            DefPath::from_full(&format!(
                "{}@{}/{target_module}/{EVAL_EVENT_SINK}",
                head_pkg.name, head_pkg.version
            ))
            .ok_or_else(|| "failed to build eval event sink path".to_owned())?,
        )
    } else {
        None
    };

    Ok((check_req, entry_def, sink_def, event_sink_def, temp_store))
}

fn build_wrapper_source(source: &str, is_module: bool, has_desk: bool) -> String {
    if is_module {
        let call = if has_desk {
            "main(desk.Db(id: 0u64))"
        } else {
            "main()"
        };
        format!(
            "pub fn {EVAL_SINK}[T](_value: T) {{}}\n{source}\npub fn {EVAL_ENTRY}() {{\n    {EVAL_SINK}({call})\n}}\n"
        )
    } else if has_desk {
        format!(
            "pub fn {EVAL_SINK}[T](_value: T) {{}}\npub fn {EVAL_ENTRY}() {{\n    let db = desk.Db(id: 0u64)\n    let _ = db.id\n    {EVAL_SINK}({{\n{source}\n    }})\n}}\n"
        )
    } else {
        format!(
            "pub fn {EVAL_SINK}[T](_value: T) {{}}\npub fn {EVAL_ENTRY}() {{\n    {EVAL_SINK}({{\n{source}\n    }})\n}}\n"
        )
    }
}

fn plan_eval_replay(
    head: &PackageManifest,
    spec: &EvalReplaySpec,
    need_store_helper: bool,
) -> Result<(String, String, String, String), String> {
    let mut input = Vec::new();
    let push_bytes = |buf: &mut Vec<u8>, b: &[u8]| {
        buf.extend_from_slice(&(b.len() as u64).to_le_bytes());
        buf.extend_from_slice(b);
    };
    let push_str = |buf: &mut Vec<u8>, s: &str| {
        push_bytes(buf, s.as_bytes());
    };
    push_str(&mut input, &spec.entry_path);
    push_str(&mut input, &spec.entry_kind);
    push_str(&mut input, &spec.args_hex);
    input.push(spec.caller_issuer);
    push_str(&mut input, &spec.caller_subject_hex);
    if let Some(history) = &spec.history {
        input.push(1);
        input.extend_from_slice(&history.version.to_le_bytes());
        input.extend_from_slice(&history.at.to_le_bytes());
        input.extend_from_slice(&history.seed.to_le_bytes());
        push_str(&mut input, &history.trace_hex);
    } else {
        input.push(0);
    }
    push_str(&mut input, EVAL_ENTRY);
    push_str(&mut input, EVAL_SINK);
    input.push(u8::from(need_store_helper));
    let sources: Vec<(String, &str)> = head
        .sources
        .iter()
        .filter_map(|src| {
            let bytes = &src.captured.as_ref()?.bytes;
            let text = std::str::from_utf8(bytes).ok()?;
            Some((src.modules.join("."), text))
        })
        .collect();
    input.extend_from_slice(&(sources.len() as u64).to_le_bytes());
    for (src_mod, text) in sources {
        push_str(&mut input, &src_mod);
        push_str(&mut input, text);
    }
    push_str(&mut input, EVAL_EVENT_SINK);
    if let Some(hex_meta) = &spec.event_meta_hex {
        let raw = hirsel_core_ids::hex::decode(hex_meta)
            .ok_or_else(|| "malformed serving Place event metadata hex".to_owned())?;
        input.push(1);
        push_bytes(&mut input, &raw);
    } else {
        input.push(0);
        push_str(
            &mut input,
            spec.event_meta_error.as_deref().unwrap_or_default(),
        );
    }
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.eval-replay.v1",
        include_bytes!(concat!("../../eval-replay.", "ir")),
        include_bytes!(concat!("../../eval-replay.", "digest")),
        input,
    )
    .map_err(|err| format!("eval replay planner failed: {err}"))?;
    let bad = || "malformed eval replay reply".to_owned();
    let mut at = 0usize;
    let take_str = |at: &mut usize| -> Result<String, String> {
        let len_bytes: [u8; 8] = reply
            .get(*at..*at + 8)
            .ok_or_else(bad)?
            .try_into()
            .map_err(|_| bad())?;
        *at += 8;
        let len = usize::try_from(u64::from_le_bytes(len_bytes)).map_err(|_| bad())?;
        let text = std::str::from_utf8(reply.get(*at..*at + len).ok_or_else(bad)?)
            .map_err(|_| bad())?
            .to_owned();
        *at += len;
        Ok(text)
    };
    let status = *reply.first().ok_or_else(bad)?;
    at += 1;
    if status == 1 {
        return Err(take_str(&mut at)?);
    }
    if status != 0 {
        return Err(bad());
    }
    let module = take_str(&mut at)?;
    let wrapper = take_str(&mut at)?;
    let store_helper = take_str(&mut at)?;
    let runner_helper = take_str(&mut at)?;
    if at != reply.len() {
        return Err(bad());
    }
    Ok((module, wrapper, store_helper, runner_helper))
}

#[cfg(test)]
mod eval_tests;

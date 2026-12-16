use super::{
    ARTIFACT_BYTES, ARTIFACT_TOTAL, Artifact, Error, Opt, RESULTS_BYTES, Row, Selection, Terminal,
    forwarded, snapshot,
};
use crate::request::{Outcome, launch, output, packages, run_compiler_request};
use hirsel_cli_args::{Action, Invocation};
use hirsel_config_schema::user_v1::Remote;
use hirsel_core_driver::host::HOST_TARGET;
use hirsel_core_ids::{
    CodegenProfile, CompilerIdentity, ContentHash, DefPath,
    encoding::{encode_fixed, read_fixed},
    launch::{read_only_dir_path, read_only_dir_slot},
};
use hirsel_pkg::{
    package_dir::{Grants, private_directory},
    package_files::open_directory,
    package_workspace::Workspace,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub(in crate::request) const WORKER: &str = "--remote-test-worker";
pub(in crate::request) const BUILD_WORKER: &str = "--remote-build-worker";
pub(in crate::request) const DEPOT: &str = "HIRSEL_TEST_DEPOT";
pub(in crate::request) const TRUST: &str = "trust.hcfg";
pub(in crate::request) const MIRROR: &str = "depot";

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.remote-test-worker-plan.v1",
                include_bytes!(concat!("../../../remote-test-worker-plan.", "ir")),
                include_bytes!(concat!("../../../remote-test-worker-plan.", "digest")),
            )
            .expect("sealed remote test worker plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("remote test worker input");
    read_fixed(&PROGRAM(bytes).expect("remote test worker"))
        .expect("sealed remote test worker reply")
}

fn check<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> Result<T, Error> {
    call::<Result<T, String>>(input).map_err(Into::into)
}

fn limit(kind: u8, n: u64, lim: u64, text: &str) -> Result<String, String> {
    call((8u8, kind, n, lim, text))
}

pub(super) fn reader(mut cache: Remote, root: &Path) -> Result<Remote, Error> {
    cache.url = check((6u8, 1u8, false, path(&root.join(MIRROR))?))?;
    (cache.signing_key, cache.read_auth, cache.write_auth) = (None, None, None);
    Ok(cache)
}

pub(crate) fn leaf_reader(configured: Option<Remote>) -> Result<Option<Remote>, Error> {
    let Some(raw) = std::env::var_os("HIRSEL_DEPOT_CONFIG").filter(|_| configured.is_none()) else {
        return Ok(configured);
    };
    let p = Path::new(&raw);
    let _: String = check((6u8, 0u8, p.is_absolute(), p.ends_with(TRUST)))?;
    let root = p
        .parent()
        .ok_or("HIRSEL_DEPOT_CONFIG requires an absolute trust.hcfg path")?;
    let mut config = hirsel_config_schema::user_config::decode(File::open(p)?)?
        .cache
        .ok_or("test Depot trust file is missing its cache policy")?;
    config.url = check((
        6u8,
        1u8,
        config.namespace.is_some(),
        path(&root.join(MIRROR))?,
    ))?;
    (config.signing_key, config.read_auth, config.write_auth) = (None, None, None);
    Ok(Some(config))
}

pub(in crate::request) struct TargetRequest {
    pub failed: Option<Vec<Selection>>,
    pub(in crate::request) collection: Option<hirsel_test_runner::test_run::candidate::Collection>,
    fixtures: BTreeMap<String, PathBuf>,
}

impl TargetRequest {
    pub(in crate::request) fn bind_grants(&self, grants: &mut Grants) -> Result<(), Error> {
        validate_grants(grants, |name| {
            self.fixtures.contains_key(name) || self.fixtures.values().any(|p| p == Path::new(name))
        })?;
        for dir in &mut grants.directories {
            if let Some(p) = read_only_dir_path(dir).and_then(|n| self.fixtures.get(n)) {
                *dir = read_only_dir_slot(path(p)?)?;
            }
        }
        Ok(())
    }
}

pub(super) fn validate_grants(
    grants: &Grants,
    fixture: impl Fn(&str) -> bool,
) -> Result<(), Error> {
    let safe = [
        "Clock",
        "Random",
        "Stdin",
        "Stdout",
        "Stderr",
        "Tasks",
        "Telemetry",
    ]
    .into_iter()
    .fold(0u64, |m, n| {
        m | (1u64 << hirsel_pkg::grant::kind(n).unwrap())
    });
    let restricted = !grants.foreign.is_empty()
        || !grants.exec.is_empty()
        || !grants.loader_pools.is_empty()
        || !grants.secrets.is_empty()
        || !grants.creds.is_empty()
        || !grants.delegated_places.is_empty()
        || !grants.hub_entries.is_empty()
        || !grants.child_calls.is_empty();
    let dirs: Vec<_> = grants
        .directories
        .iter()
        .map(|d| {
            let ro = read_only_dir_path(d);
            (
                ro.is_some_and(&fixture),
                d.starts_with('\0') && ro.is_none(),
                private_directory(d),
            )
        })
        .collect();
    check((0u8, grants.mask(), safe, restricted, dirs))
}

pub(in crate::request) fn worker(compiler: CompilerIdentity, spool: &Path) -> Result<(), Error> {
    let spool = fs::canonicalize(spool)?;
    let sandbox = tempfile::Builder::new()
        .prefix("test-")
        .tempdir_in(&spool)?;
    let root = sandbox.path();
    let mut body = io::stdin().lock().take(snapshot::WIRE_BYTES as u64 + 1);
    let (input, snapshot) = snapshot::Input::materialize(root, &mut body)?;
    let terminal = Terminal {
        rows: 0,
        status: 0,
        diagnostic: None,
        target: HOST_TARGET.triple().to_owned(),
        snapshot,
        compiler: compiler.0.to_string(),
        checker: compiler.checker().0.to_string(),
    };
    if input.checker != terminal.checker {
        return refused(
            &spool,
            terminal,
            75,
            "the runner has no matching compiler revision",
        );
    }
    let debug = input.options.iter().any(|arg| arg == "--debug");
    match launch::as_step(|| plan(compiler, root, input)) {
        Ok(Outcome::Test(session)) => {
            session.conclude_report(64 << 10, 4 << 20, |status, rows| {
                publish(&spool, rows, status, terminal, root, debug)
            })?;
        }
        Ok(Outcome::Exit(status @ 1..=2)) => {
            refused(
                &spool,
                terminal,
                status,
                "target check refused the workspace",
            )?;
        }
        Err(error) => {
            let diag = crate::toolchain::diagnostic(error.as_ref());
            let text: String = call((5u8, diag, root.to_str().unwrap_or_default()));
            refused(&spool, terminal, 2, &text)?;
        }
        _ => return Err("the remote test request produced no execution session".into()),
    }
    let _ = hirsel_store::commit_all();
    Ok(())
}

pub(in crate::request) fn build_worker(
    compiler: CompilerIdentity,
    spool: &Path,
) -> Result<(), Error> {
    use super::server::build::{DIAGNOSTIC, DIAGNOSTIC_BYTES, REQUEST_BYTES, RESULT, RESULT_BYTES};
    let spool = fs::canonicalize(spool)?;
    let mut request = Vec::new();
    io::stdin()
        .lock()
        .take(REQUEST_BYTES as u64 + 1)
        .read_to_end(&mut request)?;
    let built = limit(0, request.len() as u64, REQUEST_BYTES as u64, "")
        .map_err(io::Error::other)
        .and_then(|_| hirsel_core_driver::remote::build::compile(compiler, &request))
        .and_then(|res| {
            limit(1, res.len() as u64, RESULT_BYTES as u64, "").map_err(io::Error::other)?;
            Ok(res)
        });
    match built {
        Ok(result) => spool_file(&spool, RESULT, &result),
        Err(error) => {
            let text = limit(2, 0, DIAGNOSTIC_BYTES as u64, &error.to_string())?;
            spool_file(&spool, DIAGNOSTIC, text.as_bytes())?;
            Err(error.into())
        }
    }
}

fn spool_file(spool: &Path, name: &str, bytes: &[u8]) -> Result<(), Error> {
    let staging = spool.join(format!("{name}.partial"));
    let mut file = File::create_new(&staging)?;
    file.write_all(bytes)?;
    file.flush()?;
    hirsel_durable_publish::durable_publish(&staging, &spool.join(name))?;
    Ok(())
}

pub(super) fn plan_options(
    invocation: &mut hirsel_cli_args::Request<Opt>,
    goal: Option<CodegenProfile>,
    failed: Option<&[Selection]>,
    fixtures: &BTreeMap<String, PathBuf>,
    host_target: &str,
    affinity_max: Option<u64>,
) -> Result<(), Error> {
    let goal_tag = match goal {
        None => 0u8,
        Some(CodegenProfile::Speed) => 1,
        Some(CodegenProfile::Size) => 2,
        Some(CodegenProfile::Dev) => 3,
    };
    let failed_ok = failed.is_none_or(|f| f.iter().all(|(n, _)| DefPath::from_full(n).is_some()));
    let pairs = fixtures
        .iter()
        .map(|(k, v)| Ok((k.as_str(), path(v)?)))
        .collect::<Result<Vec<_>, Error>>()?;
    let entries: Vec<_> = invocation
        .options
        .iter()
        .map(|o| match o {
            Opt::Grant(v) => (0u8, v.as_str()),
            Opt::Target(v) => (1u8, v.as_str()),
            Opt::TestJobs(v) => (2u8, v.as_str()),
            _ => (3u8, ""),
        })
        .collect();
    let (goal_opt, rewrites): (Option<String>, Vec<(u64, String)>) = check((
        1u8,
        !invocation.arguments.is_empty(),
        invocation.options.iter().any(|o| !forwarded(o)),
        goal_tag,
        failed_ok,
        host_target,
        affinity_max,
        pairs,
        entries,
    ))?;
    for (idx, rewritten) in rewrites {
        invocation.options[idx as usize] = Opt::Grant(rewritten);
    }
    if let Some(value) = goal_opt {
        invocation.options.push(Opt::OptGoal(value));
    }
    if failed.is_some() {
        invocation.options.push(Opt::TestFailed);
    }
    Ok(())
}

fn plan(compiler: CompilerIdentity, root: &Path, input: snapshot::Input) -> Result<Outcome, Error> {
    let workspace_root = root.join("workspace");
    let dir = workspace_root.join(input.member);
    let mut args = vec!["test".to_owned(), path(&dir)?.to_owned()];
    args.extend(input.options);
    let Action::Invoke(Invocation::Compiler(mut invocation)) = hirsel_cli_args::parse(args)? else {
        return Err("invalid target test options".into());
    };
    let fixtures: BTreeMap<String, PathBuf> = input
        .fixtures
        .into_iter()
        .map(|name| (name.clone(), root.join("fixtures").join(name)))
        .collect();
    let affinity = hirsel_test_runner::test_run::affinity_jobs()
        .ok()
        .map(|n| n.get() as u64);
    plan_options(
        &mut invocation,
        input.goal,
        input.failed.as_deref(),
        &fixtures,
        HOST_TARGET.triple(),
        affinity,
    )?;
    let collection = if std::env::var_os("HIRSEL_TEST_COLLECT_VERDICTS").is_some() {
        // SAFETY: fcntl only inspects descriptor 3's close-on-exec flag.
        let flags = unsafe { libc::fcntl(3, libc::F_GETFD) };
        let _: () = check((
            7u8,
            std::env::var("LISTEN_FDNAMES").ok(),
            std::env::var("LISTEN_FDS").ok(),
            std::env::var("LISTEN_PID").ok() == Some(std::process::id().to_string()),
            flags >= 0 && (flags & libc::FD_CLOEXEC) != 0,
        ))?;
        let file = File::from(crate::launcher::above_launch_slots(3)?);
        // SAFETY: systemd assigned descriptor 3 at entry; the duplicate now owns it.
        unsafe { libc::close(3) };
        Some(hirsel_test_runner::test_run::candidate::Collection::new(
            file,
        ))
    } else {
        None
    };
    let target = TargetRequest {
        collection,
        failed: input.failed,
        fixtures,
    };
    invocation.options.extend([
        Opt::Json,
        Opt::Store(path(&root.join("build-cache"))?.to_owned()),
        Opt::TestCache(path(&root.join("cache"))?.to_owned()),
    ]);
    invocation.typed.clear();
    let (mode, _, _) = packages::options(&mut invocation, "test");
    let (remote, verdict_epochs) = match std::env::var_os(DEPOT) {
        Some(mirror) => {
            let mirror = Path::new(&mirror);
            let cache = hirsel_config_schema::user_config::decode(File::open(mirror.join(TRUST))?)?
                .cache
                .ok_or("the runner's verdict trust names no Depot")?;
            crate::request::flags::remote_session(
                &mode.transport(),
                Some(reader(cache, mirror)?),
                &invocation.options,
                Default::default(),
                compiler,
            )?
        }
        None => (None, Default::default()),
    };
    let store = hirsel_pkg_registry::package_sources::PackageSources::with_transport(
        None,
        mode.transport(),
    )?;
    let workspace = Workspace::discover_remote_test(
        &dir,
        Some(&open_directory(&workspace_root)?),
        snapshot::FILES,
        snapshot::BYTES,
    )?
    .map(Box::new);
    let kind = output::output_kind("test", None)?;
    run_compiler_request(
        compiler,
        invocation,
        "test",
        kind,
        false,
        None,
        None,
        packages::PackageInput::RemoteTest {
            mode,
            store,
            workspace,
            test: target,
        },
        remote,
        verdict_epochs,
        None,
        None,
        None,
    )
}

fn path(path: &Path) -> Result<&str, Error> {
    path.to_str()
        .ok_or_else(|| "target attempt directory is not UTF-8".into())
}

fn refused(
    spool: &Path,
    mut terminal: Terminal,
    status: i32,
    diagnostic: &str,
) -> Result<(), Error> {
    terminal.status = status;
    terminal.diagnostic = Some(limit(3, 0, 0, diagnostic)?);
    spool_file(spool, "terminal.json", &serde_json::to_vec(&terminal)?)
}

pub(super) fn publish(
    spool: &Path,
    rows: Vec<Value>,
    status: i32,
    mut terminal: Terminal,
    root: &Path,
    debug: bool,
) -> Result<(), Error> {
    let row_count = rows.len();
    limit(5, row_count as u64, 0, "")?;
    let (artifacts, output) = (spool.join("artifacts"), spool.join("rows"));
    fs::create_dir(&artifacts)?;
    fs::create_dir(&output)?;
    let (mut remaining, mut tapes) = (RESULTS_BYTES as u64, ARTIFACT_TOTAL as u64);
    for (sequence, mut result) in rows.into_iter().enumerate() {
        let row = result.as_object_mut().ok_or("invalid target test report")?;
        for key in ["repro", "sim_replay", "replay", "tape_release"] {
            row.remove(key);
        }
        let kept = row.remove("tape");
        let (tape, outcome, tape_err) = match kept
            .as_ref()
            .and_then(Value::as_str)
            .map(|name| keep_tape(&artifacts, Path::new(name), &mut tapes))
            .transpose()
        {
            Ok(Some(artifact)) => (Some(artifact), 1u8, String::new()),
            Ok(None) => (None, 0u8, String::new()),
            Err(error) => (None, 2u8, error.to_string()),
        };
        if let Some(note) = check::<Option<String>>((
            2u8,
            debug,
            row_count as u64,
            row.get("passed") == Some(&Value::Bool(false)),
            row.get("refusal") == Some(&Value::Bool(true)),
            row.get("not_run") == Some(&Value::Bool(true)),
            row.contains_key("tape_unrecorded"),
            outcome,
            tape_err,
        ))? {
            row.insert("tape_unrecorded".into(), note.into());
        }
        if let Some(mut failure) = row.remove("failure") {
            redact(&mut failure, path(root)?);
            row.insert("failure".into(), failure);
        }
        let bytes = serde_json::to_vec(&Row {
            sequence,
            result,
            tape,
        })?;
        remaining = check((3u8, bytes.len() as u64, remaining))?;
        fs::write(output.join(format!("{sequence}.json")), bytes)?;
    }
    terminal.rows = row_count;
    terminal.status = status;
    let diag = limit(4, status as i64 as u64, 0, "")?;
    terminal.diagnostic = (!diag.is_empty()).then_some(diag);
    spool_file(spool, "terminal.json", &serde_json::to_vec(&terminal)?)
}

fn redact(value: &mut Value, root: &str) {
    match value {
        Value::String(text) => *text = call((5u8, text.as_str(), root)),
        Value::Array(values) => values.iter_mut().for_each(|v| redact(v, root)),
        Value::Object(object) => object.values_mut().for_each(|v| redact(v, root)),
        _ => {}
    }
}

fn keep_tape(directory: &Path, original: &Path, remaining: &mut u64) -> Result<Artifact, Error> {
    let limit = (*remaining).min(ARTIFACT_BYTES as u64);
    let mut bytes = Vec::new();
    File::open(original)?
        .take(limit + 1)
        .read_to_end(&mut bytes)?;
    let digest = ContentHash::of_bytes(&bytes).to_string();
    let dest = directory.join(format!("{digest}.tape"));
    let exists = dest.exists();
    let next = check((4u8, bytes.len() as u64, *remaining, exists))?;
    if !exists {
        fs::write(dest, &bytes)?;
    }
    *remaining = next;
    Ok(Artifact {
        bytes: bytes.len(),
        digest,
    })
}

use super::remote_runner::{
    Failure, Runner, Signals, custody_deadline, network, poll_pause, request_timeout, token,
};
use super::{Opt, Outcome};
use hirsel_cli_args::Request;
use hirsel_cli_output::{ExitClass, RefusalCode, RetryPolicy};
use hirsel_core_driver::remote::build::REQUEST as REQUEST_BYTES;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use std::io::{self, Write};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub(super) const ROUTE: &str = "/v1/build-attempts";
pub(super) const CONTENT_TYPE: &str = "application/vnd.hirsel.build.v1";
pub(super) const DIAGNOSTIC_BYTES: usize = 64 << 10;
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const TOKEN: &str = "HIRSEL_BUILD_REMOTE_TOKEN";

type Error = Box<dyn std::error::Error>;
type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.remote-build-plan.v1",
                include_bytes!(concat!("../../remote-build-plan.", "ir")),
                include_bytes!(concat!("../../remote-build-plan.", "digest")),
            )
            .expect("sealed remote build plan"),
        )
    });
    let bytes = encode_fixed(&input).expect("remote build input");
    read_fixed(&PROGRAM(bytes).expect("remote build worker")).expect("sealed remote build reply")
}

fn has_remote(request: &Request<Opt>) -> bool {
    request.options.iter().any(|o| matches!(o, Opt::Remote(_)))
}

pub(super) fn requested(request: &Request<Opt>) -> bool {
    call((0u8, request.command.name, has_remote(request)))
}

pub(super) fn admit(request: &Request<Opt>) -> Result<Option<String>, Error> {
    let entries: Vec<(u8, &str, &str)> = request
        .typed
        .iter()
        .map(|(opt, words)| {
            let w0 = words[0].as_str();
            match opt {
                Opt::Remote(v) => (1u8, v.as_str(), w0),
                Opt::Release => (2u8, "", w0),
                Opt::Json
                | Opt::Output(_)
                | Opt::Entry(_)
                | Opt::Locked
                | Opt::PackageStore(_)
                | Opt::Store(_)
                | Opt::Dir(_)
                | Opt::Metrics(_)
                | Opt::NoDebugBundle => (3u8, "", w0),
                Opt::Grant(v) => (4u8, v.as_str(), w0),
                Opt::Setting(v) => (5u8, v.as_str(), w0),
                _ => (0u8, "", w0),
            }
        })
        .collect();
    call::<Result<Option<String>, String>>((
        1u8,
        request.command.name,
        has_remote(request),
        entries,
    ))
    .map_err(Into::into)
}

pub(super) fn admit_launch(
    recording: bool,
    grants: &hirsel_pkg::package_dir::Grants,
) -> Result<(), Error> {
    call::<Result<(), String>>((2u8, recording, !grants.foreign.is_empty())).map_err(Into::into)
}

pub(super) fn builder(
    cache: Option<&hirsel_config_schema::user_v1::Remote>,
) -> Result<String, Error> {
    let input = cache.map(|c| (c.url.as_str(), &c.trusted));
    call::<Result<String, String>>((3u8, input)).map_err(Into::into)
}

pub(super) fn install(
    origin: &str,
    builder: String,
    remote: Option<&hirsel_core_driver::remote::Remote>,
    compiler: hirsel_core_ids::CompilerIdentity,
) -> Result<(), Error> {
    let remote = remote.ok_or("build --remote requires an online signed cache session")?;
    let runner = Runner::new(origin, ROUTE, token(TOKEN)?, "remote build")?;
    remote.set_executor(Arc::new(Client {
        runner,
        compiler: compiler.0.to_string(),
        builder,
        serial: Mutex::new(()),
    }))?;
    Ok(())
}

struct Client {
    runner: Runner,
    compiler: String,
    builder: String,
    serial: Mutex<()>,
}

fn step((tag, msg): (u8, String)) -> Result<bool, Failure> {
    match tag {
        0 => Ok(true),
        1 => Ok(false),
        2 => Err(Failure::Unavailable(msg)),
        _ => Err(Failure::Invalid(msg.into())),
    }
}

impl hirsel_core_driver::remote::build::Executor for Client {
    fn execute(&self, request: &[u8]) -> io::Result<()> {
        let _serial = self.serial.lock().unwrap_or_else(PoisonError::into_inner);
        call::<Result<(), String>>((4u8, request.len() as u64, REQUEST_BYTES as u64))
            .map_err(|msg| io::Error::new(io::ErrorKind::InvalidInput, msg))?;
        let _signals = Signals::install()?;
        self.attempt(request).map_err(into_io)
    }
}

impl Client {
    fn attempt(&self, request: &[u8]) -> Result<(), Failure> {
        let runner = &self.runner;
        let attempt = runner.attempt()?;
        let target = hirsel_core_driver::host::HOST_TARGET.triple();
        let mut resp = runner
            .agent
            .get(format!("{}/admission", attempt.url()))
            .header("Authorization", runner.authorization())
            .header("Hirsel-Compiler", &self.compiler)
            .header("Hirsel-Target", target)
            .header("Hirsel-Builder", &self.builder)
            .call()
            .map_err(network)?;
        let status = resp.status().as_u16();
        let body = if status == 412 {
            resp.body_mut()
                .with_config()
                .limit(16)
                .read_to_string()
                .unwrap_or_default()
        } else {
            String::new()
        };
        step(call((5u8, status, body)))?;

        let resp = runner
            .agent
            .put(attempt.url())
            .config()
            .timeout_global(Some(UPLOAD_TIMEOUT))
            .build()
            .header("Authorization", runner.authorization())
            .header("Content-Type", CONTENT_TYPE)
            .header("Hirsel-Compiler", &self.compiler)
            .header("Hirsel-Target", target)
            .header("Hirsel-Builder", &self.builder)
            .send(request)
            .map_err(network)?;
        let has_custody = resp
            .headers()
            .contains_key(super::remote_runner::CUSTODY_REMAINING_MS);
        step(call((6u8, resp.status().as_u16(), has_custody)))?;
        let deadline = custody_deadline(resp.headers(), Instant::now())?;

        loop {
            let mut resp = runner
                .agent
                .get(attempt.url())
                .header("Authorization", runner.authorization())
                .config()
                .timeout_global(Some(request_timeout(deadline)?))
                .build()
                .call()
                .map_err(network)?;
            let status = resp.status().as_u16();
            let body = match status {
                200 => match resp.body_mut().with_config().limit(1).read_to_vec() {
                    Ok(bytes) if bytes.is_empty() => String::new(),
                    Ok(_) | Err(ureq::Error::BodyExceedsLimit(_)) => "x".into(),
                    Err(e) => return Err(network(e)),
                },
                422 => {
                    let bytes = resp
                        .body_mut()
                        .with_config()
                        .limit(DIAGNOSTIC_BYTES as u64)
                        .read_to_vec()
                        .map_err(network)?;
                    String::from_utf8_lossy(&bytes).into_owned()
                }
                _ => String::new(),
            };
            if step(call((7u8, status, body)))? {
                return Ok(());
            }
            poll_pause(deadline)?;
        }
    }
}

#[derive(Debug)]
pub(super) struct Blocked(String);
impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "remote builder unavailable: {}", self.0)
    }
}
impl std::error::Error for Blocked {}

#[derive(Debug)]
pub(super) struct Interrupted;
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("interrupted")
    }
}
impl std::error::Error for Interrupted {}

fn into_io(failure: Failure) -> io::Error {
    match failure {
        Failure::Unavailable(reason) => {
            io::Error::new(io::ErrorKind::ResourceBusy, Blocked(reason))
        }
        Failure::Interrupted => io::Error::other(Interrupted),
        Failure::Invalid(error) => io::Error::other(error.to_string()),
    }
}

fn stop(error: &(dyn std::error::Error + 'static)) -> Option<Option<String>> {
    let mut next = Some(error);
    while let Some(error) = next {
        if let Some(blocked) = error.downcast_ref::<Blocked>() {
            return Some(Some(blocked.to_string()));
        }
        if error.is::<Interrupted>() {
            return Some(None);
        }
        next = error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
            .map(|inner| inner as &(dyn std::error::Error + 'static))
            .or_else(|| error.source());
    }
    None
}

pub(super) fn outcome(result: Result<Outcome, Error>, json: bool) -> Result<Outcome, Error> {
    let Err(error) = result else {
        return result;
    };
    let failure = match stop(error.as_ref()) {
        None => return Err(error),
        Some(Some(message)) if json => {
            hirsel_cli_output::Failure::blocked(RefusalCode::Unavailable, &message)
        }
        Some(Some(message)) => {
            let _ = writeln!(hirsel_guard::output::stderr().lock(), "hirsel: {message}");
            return Ok(Outcome::Exit(hirsel_cli_args::Exit::Blocked.code()));
        }
        Some(None) if json => hirsel_cli_output::Failure::new(
            RefusalCode::Interrupted,
            ExitClass::Interrupted,
            "interrupted",
            RetryPolicy::None,
            None,
        ),
        Some(None) => return Ok(Outcome::Exit(hirsel_cli_args::Exit::Interrupted.code())),
    };
    Err(Box::new(failure))
}

#[cfg(test)]
#[path = "remote_build_tests.rs"]
mod tests;

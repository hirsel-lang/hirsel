use super::remote_runner::{
    Failure, Runner, Signals, custody_deadline, network, poll_pause, request_timeout, token,
};
use super::{Opt, Outcome};
use hirsel_cli_args::Request;
use hirsel_cli_output::{ExitClass, RefusalCode, RetryPolicy};
use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

pub(super) const ROUTE: &str = "/v1/build-attempts";
pub(super) const CONTENT_TYPE: &str = "application/vnd.hirsel.build.v1";
use hirsel_core_driver::remote::build::REQUEST as REQUEST_BYTES;
pub(super) const DIAGNOSTIC_BYTES: usize = 64 << 10;
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);
const TOKEN: &str = "HIRSEL_BUILD_REMOTE_TOKEN";

type Error = Box<dyn std::error::Error>;

pub(super) fn requested(request: &Request<Opt>) -> bool {
    request.command.name == "build" && request.options.iter().any(|o| matches!(o, Opt::Remote(_)))
}

/// The builder origin of an admissible `build --release --remote`, or None
/// for any other request. Every flag that could change what the builder
/// compiles, or turn the remote off, is refused before any cache lookup.
pub(super) fn admit(request: &Request<Opt>) -> Result<Option<String>, Error> {
    if !requested(request) {
        return Ok(None);
    }
    let mut origin = None;
    let mut release = false;
    for (option, words) in &request.typed {
        match option {
            Opt::Remote(value) => origin = Some(value.clone()),
            Opt::Release => release = true,
            Opt::Json
            | Opt::Output(_)
            | Opt::Entry(_)
            | Opt::Locked
            | Opt::PackageStore(_)
            | Opt::Store(_)
            | Opt::Dir(_)
            | Opt::Metrics(_)
            | Opt::NoDebugBundle => {}
            Opt::Grant(value) if !value.starts_with("Foreign=") => {}
            Opt::Setting(value)
                if value.starts_with("host.remote.") || value.starts_with("build.root_limit=") => {}
            _ => return Err(format!("{} is unavailable with build --remote", words[0]).into()),
        }
    }
    if !release {
        return Err("build --remote requires --release".into());
    }
    Ok(origin)
}

/// Refuses what a package's own configuration turns on for a remote build.
pub(super) fn admit_launch(
    recording: bool,
    grants: &hirsel_pkg::package_dir::Grants,
) -> Result<(), Error> {
    if recording {
        return Err("build --remote refuses recording builds".into());
    }
    if !grants.foreign.is_empty() {
        return Err("build --remote refuses Foreign grants".into());
    }
    Ok(())
}

/// The one Ed25519 key the builder publishes under, lowercased, from an
/// HTTPS cache config. `Remote::set_executor` refuses a namespace.
pub(super) fn builder(
    cache: Option<&hirsel_config_schema::user_v1::Remote>,
) -> Result<String, Error> {
    let cache = cache.ok_or("build --remote requires a configured [cache.remote]")?;
    if !cache.url.starts_with("https://") {
        return Err("build --remote requires an https:// cache url".into());
    }
    match cache.trusted.as_slice() {
        [key] if key.len() == 64 && key.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(key.to_ascii_lowercase())
        }
        _ => Err("build --remote requires exactly one trusted builder key".into()),
    }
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

impl hirsel_core_driver::remote::build::Executor for Client {
    fn execute(&self, request: &[u8]) -> io::Result<()> {
        let _serial = self.serial.lock().unwrap_or_else(PoisonError::into_inner);
        if request.len() > REQUEST_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "remote build request is {} bytes; the builder accepts at most {REQUEST_BYTES}",
                    request.len()
                ),
            ));
        }
        let _signals = Signals::install()?;
        self.attempt(request).map_err(into_io)
    }
}

impl Client {
    fn attempt(&self, request: &[u8]) -> Result<(), Failure> {
        let runner = &self.runner;
        let attempt = runner.attempt()?;
        let mut response = runner
            .agent
            .get(format!("{}/admission", attempt.url()))
            .header("Authorization", runner.authorization())
            .header("Hirsel-Compiler", &self.compiler)
            .header(
                "Hirsel-Target",
                hirsel_core_driver::host::HOST_TARGET.triple(),
            )
            .header("Hirsel-Builder", &self.builder)
            .call()
            .map_err(network)?;
        match response.status().as_u16() {
            204 => {}
            412 => {
                let body = response
                    .body_mut()
                    .with_config()
                    .limit(16)
                    .read_to_string()
                    .unwrap_or_default();
                let what = match body.as_str() {
                    "compiler" | "target" => body.as_str(),
                    "builder" => "builder key",
                    _ => "compiler, target or builder key",
                };
                return Err(Failure::Invalid(
                    format!("the remote builder serves a different {what}").into(),
                ));
            }
            status => return Err(runner.http(status)),
        }
        let response = runner
            .agent
            .put(attempt.url())
            .config()
            .timeout_global(Some(UPLOAD_TIMEOUT))
            .build()
            .header("Authorization", runner.authorization())
            .header("Content-Type", CONTENT_TYPE)
            .header("Hirsel-Compiler", &self.compiler)
            .header(
                "Hirsel-Target",
                hirsel_core_driver::host::HOST_TARGET.triple(),
            )
            .header("Hirsel-Builder", &self.builder)
            .send(request)
            .map_err(network)?;
        if response.status().as_u16() != 202 {
            return Err(runner.http(response.status().as_u16()));
        }
        if !response
            .headers()
            .contains_key(super::remote_runner::CUSTODY_REMAINING_MS)
        {
            return Err(Failure::Invalid(
                "remote builder omitted its custody deadline".into(),
            ));
        }
        let deadline = custody_deadline(response.headers(), Instant::now())?;
        loop {
            let mut response = runner
                .agent
                .get(attempt.url())
                .header("Authorization", runner.authorization())
                .config()
                .timeout_global(Some(request_timeout(deadline)?))
                .build()
                .call()
                .map_err(network)?;
            match response.status().as_u16() {
                202 => poll_pause(deadline)?,
                200 => {
                    let body = response
                        .body_mut()
                        .with_config()
                        .limit(1)
                        .read_to_vec()
                        .map_err(|error| match error {
                            ureq::Error::BodyExceedsLimit(_) => {
                                Failure::Invalid("remote builder success carried a body".into())
                            }
                            error => network(error),
                        })?;
                    if !body.is_empty() {
                        return Err(Failure::Invalid(
                            "remote builder success carried a body".into(),
                        ));
                    }
                    return Ok(());
                }
                422 => {
                    let body = response
                        .body_mut()
                        .with_config()
                        .limit(DIAGNOSTIC_BYTES as u64)
                        .read_to_vec()
                        .map_err(network)?;
                    return Err(Failure::Invalid(
                        format!("remote builder failed: {}", diagnostic(&body)).into(),
                    ));
                }
                status => return Err(runner.http(status)),
            }
        }
    }
}

fn diagnostic(body: &[u8]) -> String {
    String::from_utf8_lossy(body)
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .collect::<String>()
        .trim()
        .to_owned()
}

/// Capacity the builder could not give now: the build exits 75.
#[derive(Debug)]
pub(super) struct Blocked(String);
impl std::fmt::Display for Blocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "remote builder unavailable: {}", self.0)
    }
}
impl std::error::Error for Blocked {}

/// SIGINT cancelled the attempt: the build exits 130.
#[derive(Debug)]
pub(super) struct Interrupted;
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("interrupted")
    }
}
impl std::error::Error for Interrupted {}

// Interrupted travels as ErrorKind::Other: callers retry ErrorKind::Interrupted.
fn into_io(failure: Failure) -> io::Error {
    match failure {
        Failure::Unavailable(reason) => {
            io::Error::new(io::ErrorKind::ResourceBusy, Blocked(reason))
        }
        Failure::Interrupted => io::Error::other(Interrupted),
        Failure::Invalid(error) => io::Error::other(error.to_string()),
    }
}

enum Stop {
    Blocked(String),
    Interrupted,
}

fn stop(error: &(dyn std::error::Error + 'static)) -> Option<Stop> {
    let mut next = Some(error);
    while let Some(error) = next {
        if let Some(blocked) = error.downcast_ref::<Blocked>() {
            return Some(Stop::Blocked(blocked.to_string()));
        }
        if error.is::<Interrupted>() {
            return Some(Stop::Interrupted);
        }
        // io::Error::source skips its own payload.
        next = match error
            .downcast_ref::<io::Error>()
            .and_then(io::Error::get_ref)
        {
            Some(inner) => Some(inner as &(dyn std::error::Error + 'static)),
            None => error.source(),
        };
    }
    None
}

/// Gives a remote build's unavailable builder exit 75 and its interrupt
/// exit 130, with the `--json` refusal document when asked for one.
pub(super) fn outcome(result: Result<Outcome, Error>, json: bool) -> Result<Outcome, Error> {
    let error = match result {
        Err(error) => error,
        ok => return ok,
    };
    let failure = match stop(error.as_ref()) {
        None => return Err(error),
        Some(Stop::Blocked(message)) if json => {
            hirsel_cli_output::Failure::blocked(RefusalCode::Unavailable, &message)
        }
        Some(Stop::Blocked(message)) => {
            let _ = writeln!(hirsel_guard::output::stderr().lock(), "hirsel: {message}");
            return Ok(Outcome::Exit(hirsel_cli_args::Exit::Blocked.code()));
        }
        Some(Stop::Interrupted) if json => hirsel_cli_output::Failure::new(
            RefusalCode::Interrupted,
            ExitClass::Interrupted,
            "interrupted",
            RetryPolicy::None,
            None,
        ),
        Some(Stop::Interrupted) => {
            return Ok(Outcome::Exit(hirsel_cli_args::Exit::Interrupted.code()));
        }
    };
    Err(Box::new(failure))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &str) -> Request<Opt> {
        let Ok(hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Compiler(request))) =
            hirsel_cli_args::parse(args.split(' ').map(str::to_owned))
        else {
            panic!("{args} does not parse as a compiler request");
        };
        request
    }

    #[test]
    fn admission_keeps_only_flags_that_leave_the_remote_build_unchanged() {
        let origin = "https://builder.example";
        let admitted = parse(&format!(
            "build app --release --remote {origin} -o out/app --entry main --locked --json \
             --grant Env=HOME --set build.root_limit=1048576 --set host.remote.read_s=30"
        ));
        assert_eq!(admit(&admitted).unwrap().as_deref(), Some(origin));
        assert_eq!(admit(&parse("build app --release")).unwrap(), None);
        for refused in [
            "--offline",
            "--frozen",
            "--recipe 00",
            "--code-store cs",
            "--workspace",
            "--show-settings",
            "--source-std",
            "--target wasm32-unknown-unknown",
            "--emit module",
            "--backend cranelift",
            "--opt-goal size",
            "--grant Foreign=libz@1/c/z",
            "--set host.cache.dir=x",
        ] {
            let request = parse(&format!("build app --release --remote {origin} {refused}"));
            let flag = refused.split(' ').next().unwrap();
            let error = admit(&request).unwrap_err().to_string();
            assert!(error.starts_with(flag), "{refused}: {error}");
        }
        assert_eq!(
            admit(&parse(&format!("build app --remote {origin}")))
                .unwrap_err()
                .to_string(),
            "build --remote requires --release"
        );
    }

    fn cache(url: &str, trusted: &[&str]) -> hirsel_config_schema::user_v1::Remote {
        hirsel_config_schema::user_v1::Remote {
            url: url.into(),
            namespace: None,
            trusted: trusted.iter().map(|k| (*k).into()).collect(),
            trusted_checkers: Vec::new(),
            trusted_testers: Vec::new(),
            signing_key: None,
            verdict_epochs: Vec::new(),
            read_auth: None,
            write_auth: None,
            settings: None,
        }
    }

    #[test]
    fn builder_key_is_the_single_https_trust_root() {
        let key = "AB".repeat(32);
        let url = "https://depot.example";
        assert_eq!(
            builder(Some(&cache(url, &[&key]))).unwrap(),
            "ab".repeat(32)
        );
        for refused in [
            cache(url, &[]),
            cache(url, &[&key, &"cd".repeat(32)]),
            cache(url, &[&"ab".repeat(31)]),
            cache("http://depot.example", &[&key]),
            cache("file:///depot", &[&key]),
        ] {
            assert!(builder(Some(&refused)).is_err(), "{:?}", refused.url);
        }
        assert!(builder(None).is_err());
    }

    #[test]
    fn driver_wrapped_executor_stops_keep_their_exit_codes() {
        fn exit(error: io::Error, json: bool) -> i32 {
            let wrapped: Error = Box::new(io::Error::other(error));
            match outcome(Err(wrapped), json) {
                Ok(Outcome::Exit(code)) => code,
                Err(error) => match error.downcast::<hirsel_cli_output::Failure>() {
                    Ok(failure) => failure.refusal.exit_class.code(),
                    Err(error) => panic!("unmapped: {error}"),
                },
                Ok(_) => panic!("unexpected outcome"),
            }
        }
        let busy = || into_io(Failure::Unavailable("HTTP 429".into()));
        let interrupted = || into_io(Failure::Interrupted);
        assert_eq!(exit(busy(), false), 75);
        assert_eq!(exit(busy(), true), 75);
        assert_eq!(exit(interrupted(), false), 130);
        assert_eq!(exit(interrupted(), true), 130);
        assert_ne!(interrupted().kind(), io::ErrorKind::Interrupted);
        let invalid = into_io(Failure::Invalid("remote builder failed: x".into()));
        assert_ne!(invalid.kind(), io::ErrorKind::InvalidData);
        assert!(matches!(
            outcome(Err(Box::new(invalid)), false),
            Err(error) if error.to_string() == "remote builder failed: x"
        ));
    }
}

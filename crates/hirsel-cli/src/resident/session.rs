use super::{Answer, CLIENT, Step, budget, exceeded, read_message, write_message};
use std::io::{self, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::Ordering;

pub(super) fn drive(
    stream: &mut UnixStream,
    plan: &hirsel_test_runner::test_run::Plan,
) -> io::Result<i32> {
    use hirsel_test_runner::test_run::{LaunchSpec, Ran};
    use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
    fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
        mutex.lock().unwrap_or_else(PoisonError::into_inner)
    }
    #[derive(Default)]
    struct Waiting {
        units: std::collections::BTreeMap<usize, mpsc::Sender<Option<LaunchSpec>>>,
        closed: bool,
    }
    struct Remote<'a> {
        writer: Mutex<&'a mut UnixStream>,
        waiting: Mutex<Waiting>,
    }
    impl hirsel_test_runner::test_run::Steps for Remote<'_> {
        fn step(
            &self,
            unit: usize,
            ran: Option<Result<Ran, String>>,
        ) -> io::Result<Option<LaunchSpec>> {
            let (answer, answered) = mpsc::channel();
            {
                let mut waiting = lock(&self.waiting);
                if waiting.closed {
                    return Err(io::Error::other("the server ended the session"));
                }
                waiting.units.insert(unit, answer);
            }
            let step = serde_json::to_vec(&Step::Unit { unit, ran })?;
            write_message(&mut lock(&self.writer), &step, &[])?;
            answered
                .recv()
                .map_err(|_| io::Error::other("the server ended the session"))
        }
    }
    let lost =
        |error: io::Error| io::Error::other(format!("the server ended without an answer: {error}"));
    let mut reader = stream.try_clone()?;
    let remote = Remote {
        writer: Mutex::new(stream),
        waiting: Mutex::default(),
    };
    std::thread::scope(|scope| {
        let reading = scope.spawn(|| {
            let code = loop {
                let answer = read_message(&mut reader)
                    .and_then(|(bytes, _)| Ok(serde_json::from_slice::<Answer>(&bytes)?));
                match answer.map_err(lost) {
                    Ok(Answer::Test { unit, launch }) => {
                        let Some(waiting) = lock(&remote.waiting).units.remove(&unit) else {
                            break Err(io::Error::other("the server answered out of turn"));
                        };
                        let _ = waiting.send(launch);
                    }
                    Ok(Answer::Exit(code)) => break Ok(code),
                    Ok(Answer::Exceeded(why)) => break Ok(exceeded(&why)),
                    Ok(_) => break Err(io::Error::other("the server answered out of turn")),
                    Err(error) => break Err(error),
                }
            };
            let mut waiting = lock(&remote.waiting);
            waiting.closed = true;
            waiting.units.clear();
            code
        });
        let driven = hirsel_test_runner::test_run::drive(plan, &remote, LaunchSpec::run);
        let mut writer = lock(&remote.writer);
        let finished = driven
            .and_then(|()| write_message(&mut writer, &serde_json::to_vec(&Step::Finish)?, &[]));
        if finished.is_err() {
            let _ = writer.shutdown(std::net::Shutdown::Write);
        }
        drop(writer);
        reading.join().expect("the session reader does not panic")
    })
}

pub(super) fn serve(session: hirsel_test_runner::test_run::TestSession) -> bool {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::atomic::AtomicBool;
    use std::sync::{Mutex, PoisonError};
    let Some(stream) = CLIENT.with_borrow_mut(Option::take) else {
        return true;
    };
    let Ok(mut reader) = stream.try_clone() else {
        return true;
    };
    let writer = Mutex::new(stream);
    let send = |answer: &Answer| {
        let _ = hirsel_guard::output::stdout().flush();
        let _ = hirsel_guard::output::stderr().flush();
        let bytes = serde_json::to_vec(answer).expect("an answer encodes");
        let mut stream = writer.lock().unwrap_or_else(PoisonError::into_inner);
        budget::send(&mut stream, &bytes, matches!(answer, Answer::Exit(_)))
    };
    if send(&Answer::Session(session.plan().clone())).is_err() {
        return true;
    }
    let panicked = AtomicBool::new(false);
    let units = session.units();
    let finish = std::thread::scope(|scope| {
        loop {
            let Ok((bytes, _)) = read_message(&mut reader) else {
                return false;
            };
            let Ok(step) = serde_json::from_slice::<Step>(&bytes) else {
                return false;
            };
            let Step::Unit { unit, ran } = step else {
                return true;
            };
            let (send, panicked) = (&send, &panicked);
            let timing = hirsel_meter::law_report::active();
            let stepping = std::thread::Builder::new()
                .stack_size(hirsel_test_runner::test_run::UNIT_STACK)
                .spawn_scoped(scope, move || {
                    let _timing = hirsel_meter::law_report::enter(timing);
                    match catch_unwind(AssertUnwindSafe(|| units.step(unit, ran))) {
                        Ok(launch) => {
                            let _ = send(&Answer::Test { unit, launch });
                        }
                        Err(_) => {
                            panicked.store(true, Ordering::Release);
                            let _ = send(&Answer::Exit(101));
                        }
                    }
                });
            if stepping.is_err() {
                panicked.store(true, Ordering::Release);
                let _ = send(&Answer::Exit(101));
                return false;
            }
        }
    });
    if panicked.load(Ordering::Acquire) {
        return false;
    }
    if !finish {
        return true;
    }
    let _report = session.debug_report().cloned();
    let code = catch_unwind(AssertUnwindSafe(move || {
        session
            .finish()
            .unwrap_or_else(|error| crate::request::report_request_error(error.as_ref()))
    }));
    hirsel_meter::trace::finish();
    let finished = code.is_ok();
    let _ = send(&Answer::Exit(code.unwrap_or(101)));
    finished
}

pub(crate) const NO_RESIDENT_VARIABLE: &str = "HIRSEL_NO_RESIDENT";

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
pub(super) enum Mode {
    Disabled,
    AutoConnectOnly,
    AutoStart,
}

pub(super) struct Route {
    pub(super) retryable: bool,
    pub(super) is_test: bool,
    pub(super) watch: bool,
    pub(super) input: super::memo::Input,
}

fn route_eval<I: serde::Serialize, O: serde::de::DeserializeOwned>(input: &I) -> Option<O> {
    let bytes = hirsel_core_eval::validate::run_program(
        "hirsel.resident-route.v1",
        include_bytes!(concat!("../../resident-route.", "ir")),
        include_bytes!(concat!("../../resident-route.", "digest")),
        hirsel_core_ids::encoding::encode_fixed(input).ok()?,
    )
    .ok()?;
    hirsel_core_ids::encoding::read_fixed(&bytes).ok()
}

pub(super) fn parse_mode(
    no_resident: Option<&[u8]>,
    buck_scratch: Option<&[u8]>,
    test_cwd: Option<&[u8]>,
    ci: Option<&[u8]>,
    private_runtime: bool,
) -> Result<Mode, String> {
    route_eval(&(
        0u8,
        no_resident,
        buck_scratch,
        test_cwd,
        ci,
        private_runtime,
    ))
    .unwrap_or_else(|| Err("resident mode evaluator failed".to_owned()))
}

pub(super) fn mode() -> Result<Mode, String> {
    use std::os::unix::ffi::OsStrExt;
    let vars = [
        NO_RESIDENT_VARIABLE,
        "BUCK_SCRATCH_PATH",
        "HIRSEL_TEST_CWD",
        "CI",
    ]
    .map(std::env::var_os);
    parse_mode(
        vars[0].as_deref().map(OsStrExt::as_bytes),
        vars[1].as_deref().map(OsStrExt::as_bytes),
        vars[2].as_deref().map(OsStrExt::as_bytes),
        vars[3].as_deref().map(OsStrExt::as_bytes),
        hirsel_host_tools::has_private_runtime_directory(),
    )
}

pub(super) fn route(args: &[String]) -> Option<Route> {
    use hirsel_cli_args::{Action, CompilerOption as Opt, EvalOption as EOpt, Invocation};
    let Action::Invoke(invocation) = hirsel_cli_args::parse(args.iter().cloned()).ok()? else {
        return None;
    };
    let (kind, name, positional, opts): (u8, &str, Option<&str>, Vec<(u8, &str)>) =
        match &invocation {
            Invocation::Eval(inv) => (
                0,
                "eval",
                inv.positional.as_deref(),
                inv.options
                    .iter()
                    .filter_map(|o| match o {
                        EOpt::EvalDev => Some((1, "")),
                        EOpt::EvalStore(_) => Some((2, "")),
                        EOpt::InPackage(dir) => Some((3, dir.as_str())),
                        _ => None,
                    })
                    .collect(),
            ),
            Invocation::Compiler(inv) => (
                1,
                inv.command.name,
                inv.positional.as_deref(),
                inv.options
                    .iter()
                    .filter_map(|o| match o {
                        Opt::Watch => Some((1, "")),
                        Opt::Workspace => Some((2, "")),
                        Opt::Remote(_) => Some((3, "")),
                        Opt::Inputs(v) => Some((4, v.as_str())),
                        Opt::Recipe(v) => Some((5, v.as_str())),
                        Opt::Entry(v) => Some((6, v.as_str())),
                        Opt::CodeStore(_) => Some((7, "")),
                        Opt::Cc(_) => Some((8, "")),
                        Opt::Grant(v) => Some((9, v.as_str())),
                        _ => None,
                    })
                    .collect(),
            ),
            _ => return None,
        };
    let (retryable, is_test, watch, input_kind, first, second) =
        route_eval::<_, Option<(bool, bool, bool, u8, String, Option<String>)>>(&(
            1u8, kind, name, positional, opts,
        ))??;
    let input = match input_kind {
        0 => super::memo::Input::Recipe(first),
        1 => super::memo::Input::Manifest(std::path::PathBuf::from(first), second),
        2 => super::memo::Input::Package(std::path::PathBuf::from(first), second),
        _ => return None,
    };
    Some(Route {
        retryable,
        is_test,
        watch,
        input,
    })
}

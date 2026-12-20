use crate::finite::{Effect, Envelope, ExitClass, Failure, RefusalCode, RetryPolicy};
use crate::tape_cli;
use hirsel_cli_args::ReplayExport;
use serde_json::{Value, json};
use std::io;
use std::path::Path;
use std::process::Command;

pub(super) fn execute(
    command: &mut Command,
    tape: Option<&Path>,
    outputs: Option<&ReplayExport>,
    telemetry: Option<&Path>,
    require_same_build: bool,
    env: &mut Envelope,
) -> io::Result<()> {
    use std::io::{BufRead, Seek, Write};
    use std::os::unix::process::ExitStatusExt;

    #[derive(serde::Deserialize)]
    enum Action {
        Build,
        Missing,
        Sealed,
        Failed(String),
    }

    let mut log = tempfile::tempfile()?;
    command.stderr(log.try_clone()?);
    let result = match telemetry {
        Some(tape) => tape_cli::telemetry::execute(command, tape, outputs),
        None => tape_cli::outputs::execute(command, outputs).map(|status| (status, None)),
    };
    log.rewind()?;
    let mut input = vec![0, require_same_build as u8];
    {
        let mut stderr = hirsel_guard::output::stderr().lock();
        for line in io::BufReader::new(log).split(b'\n') {
            let line = line?;
            stderr.write_all(&line)?;
            stderr.write_all(b"\n")?;
            if let Some(detail) = line.strip_prefix(b"replay: ") {
                input.extend_from_slice(String::from_utf8_lossy(detail).as_bytes());
                input.push(b'\n');
            }
        }
    }
    let (status, telemetry) = result?;
    input[0] = status.success() as u8;
    let bytes = crate::plan("tape-verdict", input).map_err(io::Error::other)?;
    let (action, skipped, fields): (Action, bool, serde_json::Map<String, Value>) =
        serde_json::from_slice(&bytes)?;
    let result = env.result_mut();
    result["guest"] = json!({"exit":status.code(),"signal":status.signal()});
    result.as_object_mut().unwrap().extend(fields);
    if skipped
        && let Some(path) = tape.filter(|p| !p.as_os_str().is_empty())
        && let Ok((opaque, pruned)) = tape_cli::skipped_units(path)
    {
        for (key, units) in [("opaque_units", opaque), ("pruned_units", pruned)] {
            if !units.is_empty() {
                result[key] = json!(units);
            }
        }
    }
    match action {
        Action::Build => {
            env.fail(Failure::input("build", "replay build differs from tape"));
            env.set_outcome("Refused", Effect::None);
        }
        Action::Sealed => {
            if let Some(telemetry) = telemetry {
                result["telemetry"] = json!(telemetry);
            }
            env.set_outcome("Sealed", Effect::None);
        }
        Action::Failed(kind) => {
            let code = status.code().unwrap_or(1);
            env.fail(
                Failure::new(
                    RefusalCode::ReplayRefused,
                    ExitClass::from_exit(code),
                    format!("replay ended with verdict {kind}"),
                    RetryPolicy::None,
                    None,
                )
                .with_exit(code),
            );
            env.set_outcome(kind, Effect::None);
        }
        Action::Missing => env.fail(Failure::negative(
            RefusalCode::ExecutionFailed,
            "the replay process ended without a verdict",
        )),
    }
    Ok(())
}

use crate::request::{Launch, Outcome};
use crate::toolchain;
use hirsel_cli_args::{CompilerOption as Opt, FleetOption, Request};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_host_tools::compiler_executable;
use serde::Deserialize;
use std::path::PathBuf;
use std::sync::LazyLock;

type Error = Box<dyn std::error::Error>;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> Result<T, Error> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.fleet-cli.v1",
                include_bytes!(concat!("../fleet-cli.", "ir")),
                include_bytes!(concat!("../fleet-cli.", "digest")),
            )
            .expect("sealed fleet cli"),
        )
    });
    let reply = PROGRAM(encode_fixed(&input)?)?;
    match reply.split_first() {
        Some((0, payload)) => Ok(read_fixed(payload)?),
        Some((1, message)) => Err(std::str::from_utf8(message)?.into()),
        _ => Err("malformed fleet cli reply".into()),
    }
}

#[derive(Deserialize)]
struct PreparePlan {
    forwarded: Vec<String>,
    keep: Vec<bool>,
    json: bool,
    add_limit: Option<String>,
    entry: Option<String>,
    grants: Vec<String>,
}

#[derive(Deserialize)]
struct ControllerPlan {
    state: String,
    helper: String,
    input: String,
    arguments: Vec<String>,
    founder: bool,
    json: bool,
    wait_contract: bool,
}

fn launch_helper(
    helper: crate::InstalledHelper,
    arguments: Vec<String>,
    json_helper: Option<(&'static str, hirsel_envelope::ContractMode)>,
) -> Launch {
    Launch {
        image: helper.path.clone(),
        image_file: helper.file,
        argv: std::iter::once(helper.path.into_os_string())
            .chain(arguments.into_iter().map(Into::into))
            .collect(),
        env: Vec::new(),
        reserved: hirsel_core_net::ReservedEnv::EMPTY,
        mode: crate::tape_cli::outputs::Mode::Run,
        keep: None,
        json_helper,
    }
}

fn execute_helper(
    command: &mut std::process::Command,
    helper: &crate::InstalledHelper,
) -> std::io::Result<std::process::ExitStatus> {
    match &helper.file {
        Some(file) => hirsel_launch::execute_file(command, file),
        None => hirsel_launch::execute(command, &helper.path),
    }
}

pub(crate) fn prepare(invocation: &mut Request<Opt>) -> Result<Option<Launch>, Error> {
    let tags: Vec<(u8, &str)> = invocation
        .options
        .iter()
        .map(|opt| match opt {
            Opt::FleetHosts(v) => (0, v.as_str()),
            Opt::FleetScript(v) => (1, v.as_str()),
            Opt::FleetRounds(v) => (2, v.as_str()),
            Opt::FleetPlaces(v) => (3, v.as_str()),
            Opt::FleetPartitions(v) => (4, v.as_str()),
            Opt::FleetPlacement => (5, ""),
            Opt::Json => (6, ""),
            Opt::Setting(v) => (7, v.as_str()),
            _ => (8, ""),
        })
        .collect();
    let plan: PreparePlan = call((0u8, invocation.positional.is_some(), tags))?;
    let mut kept: Vec<_> = std::mem::take(&mut invocation.options)
        .into_iter()
        .zip(plan.keep)
        .filter_map(|(opt, keep)| keep.then_some(opt))
        .collect();
    invocation.arguments.extend(plan.forwarded);
    if invocation.positional.is_none() {
        let installed = toolchain::require_installation(
            &compiler_executable()?,
            "fleet sim",
            ", or pass a package directory",
        )?;
        if !kept.is_empty() {
            return Err("fleet sim build options require an explicit package directory".into());
        }
        let helper = crate::installed_helper(&installed, "fleet_sim", "fleet simulator")?;
        return Ok(Some(launch_helper(
            helper,
            invocation.arguments.drain(..).collect(),
            plan.json
                .then_some(("fleet sim", hirsel_cli_args::default_contract("fleet sim"))),
        )));
    }
    if plan.json {
        kept.push(Opt::Json);
    }
    if let Some(setting) = plan.add_limit {
        kept.push(Opt::Setting(setting));
    }
    if let Some(entry) = plan.entry {
        kept.push(Opt::Entry(entry));
    }
    kept.extend(plan.grants.into_iter().map(Opt::Grant));
    invocation.options = kept;
    Ok(None)
}

#[derive(Deserialize)]
struct DevPlan {
    state: Option<String>,
    arguments: Vec<String>,
    json: bool,
}

/// What `fleet_dev` prints on stdout with `--json`: a result with its outcome, or the
/// refusal the CLI renders.
#[derive(Deserialize)]
#[serde(untagged)]
enum DevReply {
    Done {
        result: serde_json::Value,
        outcome: Option<(String, hirsel_envelope::Effect)>,
    },
    Refused {
        error: String,
    },
}

/// STATE: --state, then $HIRSEL_STATE, then `.hirsel/fleet-dev` in the nearest
/// directory holding `hirsel.hcfg` or `.git`, else the working directory.
fn dev_state(explicit: Option<String>) -> Result<PathBuf, Error> {
    let raw = explicit
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HIRSEL_STATE").ok().filter(|s| !s.is_empty()));
    if let Some(raw) = raw {
        return Ok(std::path::absolute(raw)?);
    }
    let cwd = std::path::absolute(std::env::current_dir()?)?;
    let root = cwd
        .ancestors()
        .find(|dir| dir.join("hirsel.hcfg").is_file() || dir.join(".git").exists())
        .unwrap_or(&cwd);
    Ok(root.join(".hirsel/fleet-dev"))
}

fn dev(invocation: Request<FleetOption>) -> Result<Outcome, Error> {
    let words: Vec<String> = invocation
        .positional
        .into_iter()
        .chain(invocation.arguments)
        .collect();
    let options: Vec<(u8, String)> = invocation
        .options
        .into_iter()
        .map(|opt| match opt {
            FleetOption::FleetState(dir) => (0, dir),
            FleetOption::Json => (9, String::new()),
            FleetOption::FleetNodes(v) => (11, v),
            FleetOption::FleetPort(v) => (12, v),
            FleetOption::FleetStoreShareBytes(v) => (13, v),
            FleetOption::FleetHandlerBytes(v) => (14, v),
            FleetOption::FleetMaxConnections(v) => (15, v),
            FleetOption::FleetNoFsync => (16, String::new()),
            other => (10, format!("{other:?}")),
        })
        .collect();
    let plan: DevPlan = call((2u8, words, options))?;
    let installed = toolchain::require_installation(&compiler_executable()?, "fleet dev", "")?;
    let helper = crate::installed_helper(&installed, "fleet_dev", "fleet dev")?;
    let state = dev_state(plan.state)?;
    // Only start creates STATE; the other commands find a missing one stopped.
    let _empty = if plan.arguments[0] == "start" || state.is_dir() {
        std::fs::create_dir_all(&state)?;
        std::env::set_current_dir(&state)?;
        None
    } else {
        let empty = tempfile::tempdir()?;
        std::env::set_current_dir(empty.path())?;
        Some(empty)
    };
    let canonical = state.canonicalize().unwrap_or_else(|_| state.clone());
    let status = plan.arguments[0] == "status";
    let mut argv: Vec<std::ffi::OsString> = vec![helper.path.clone().into_os_string()];
    argv.extend(plan.arguments.into_iter().map(Into::into));
    argv.extend([
        state.into_os_string(),
        canonical.into_os_string(),
        std::process::id().to_string().into(),
    ]);
    let mut command = Launch::command_for(
        helper.file.as_ref(),
        &argv,
        &[],
        &hirsel_core_net::ReservedEnv::EMPTY,
    );
    hirsel_cli_launcher::host::kill_with_parent(&mut command);
    if !plan.json {
        let exit = execute_helper(&mut command, &helper)?;
        return Ok(Outcome::Exit(hirsel_launch::guest_exit(exit)));
    }
    let mut out = tempfile::tempfile()?;
    command.stdout(out.try_clone()?);
    let exit = execute_helper(&mut command, &helper)?;
    std::io::Seek::rewind(&mut out)?;
    let reply: DevReply = serde_json::from_reader(std::io::BufReader::new(out))
        .map_err(|_| hirsel_launch::outcome_text(exit))?;
    match reply {
        DevReply::Refused { error } => Err(error.into()),
        DevReply::Done { result, outcome } => {
            let mut env = hirsel_cli_launcher::operator_cli::helper_output::envelope("fleet dev");
            if status {
                env.contract = hirsel_envelope::ContractMode::Read;
            }
            env.set_result(result);
            if let Some((kind, effect)) = outcome {
                env.set_outcome(kind, effect);
            }
            Ok(Outcome::Exit(env.render(true)))
        }
    }
}

pub(crate) fn controller(invocation: Request<FleetOption>) -> Result<Outcome, Error> {
    if hirsel_core_driver::working_sets::serving() {
        return Err("a resident compiler serves check, build, run and test requests only".into());
    }
    let name = invocation.command.name;
    if matches!(
        name,
        "fleet execution-fence" | "fleet authorize-execution" | "fleet witness-execution"
    ) {
        return Ok(Outcome::Exit(
            hirsel_cli_launcher::operator_cli::execution::run(invocation),
        ));
    }
    if name == "fleet class-history" {
        return Ok(Outcome::Exit(
            hirsel_cli_launcher::operator_cli::class_history::run(invocation),
        ));
    }
    if name == "fleet dev" {
        return dev(invocation);
    }
    let options: Vec<(u8, &str, u64, u64)> = invocation
        .options
        .iter()
        .map(|opt| match opt {
            FleetOption::FleetState(dir) => (0, dir.as_str(), 0, 0),
            FleetOption::FleetListen(addr) => (1, addr.as_str(), 0, 0),
            FleetOption::FleetFounder => (2, "", 0, 0),
            FleetOption::FleetPlace(id) => (3, id.as_str(), 0, 0),
            FleetOption::FleetFailureDomain(label) => (4, label.as_str(), 0, 0),
            FleetOption::FleetExpiry(ms) => (5, ms.as_str(), 0, 0),
            FleetOption::Wait(None) => (6, "", 0, 0),
            FleetOption::Wait(Some(d)) => (7, "", d.as_secs(), u64::from(d.subsec_nanos())),
            FleetOption::WaitErased => (8, "", 0, 0),
            FleetOption::Json => (9, "", 0, 0),
            FleetOption::ExecutionNode(_)
            | FleetOption::ExecutionToken(_)
            | FleetOption::ExecutionDeployment(_)
            | FleetOption::ExecutionRequest(_)
            | FleetOption::ExecutionHead(_)
            | FleetOption::ExecutionVacant(_)
            | FleetOption::GroupName(_)
            | FleetOption::FleetClass(_)
            | FleetOption::FleetDays(_)
            | FleetOption::FleetRequestId(_)
            | FleetOption::Context(_)
            | FleetOption::FleetNodes(_)
            | FleetOption::FleetPort(_)
            | FleetOption::FleetStoreShareBytes(_)
            | FleetOption::FleetHandlerBytes(_)
            | FleetOption::FleetMaxConnections(_)
            | FleetOption::FleetNoFsync => (10, "", 0, 0),
        })
        .collect();
    let plan: ControllerPlan = call((1u8, name, invocation.positional.as_deref(), options))?;
    let installed = toolchain::require_installation(&compiler_executable()?, name, "")?;
    let helper = crate::installed_helper(&installed, &plan.helper, &plan.input)?;
    std::env::set_current_dir(&plan.state).map_err(|e| format!("--state {}: {e}", plan.state))?;
    crate::operator::check_state(std::path::Path::new("."))?;
    if name == "fleet control" {
        let state = std::path::Path::new(".");
        let code = if plan.founder {
            crate::launcher::found::serve_founder(state, &plan.arguments[0])?
        } else {
            if !state.join("identity/key.der").is_file() {
                return Err("fleet control needs the controller identity".into());
            }
            crate::launcher::found::serve(state, &plan.arguments[0])?
        };
        return Ok(Outcome::Exit(code));
    }
    Ok(Outcome::Launch(launch_helper(
        helper,
        plan.arguments,
        plan.json.then_some((
            name,
            if plan.wait_contract {
                hirsel_envelope::ContractMode::Wait
            } else {
                hirsel_cli_args::default_contract(name)
            },
        )),
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_cli_args::{Action, Invocation};

    #[test]
    fn fleet_execution_routes_missing_evidence_to_input_refusal() {
        for verb in [
            "execution-fence",
            "authorize-execution",
            "witness-execution",
        ] {
            let Action::Invoke(Invocation::Fleet(req)) = hirsel_cli_args::parse(
                ["fleet", verb, "--state", "ctl", "--json"].map(str::to_owned),
            )
            .unwrap() else {
                panic!()
            };
            assert!(matches!(controller(req), Ok(Outcome::Exit(2))));
        }
    }

    #[test]
    fn fleet_invite_domain_bytes() {
        for label in ["a", "0", "0a-._z", &"z".repeat(63)] {
            let plan: ControllerPlan = call((
                1u8,
                "fleet invite",
                None::<&str>,
                vec![(0u8, "ctl", 0u64, 0u64), (4u8, label, 0u64, 0u64)],
            ))
            .unwrap();
            assert_eq!(plan.arguments, vec!["invite", "text", "", label]);
        }
        for label in [
            "",
            "-a",
            ".a",
            "_a",
            "A",
            "a/b",
            "é",
            "a\0b",
            &"z".repeat(64),
        ] {
            let err = call::<ControllerPlan>((
                1u8,
                "fleet invite",
                None::<&str>,
                vec![(0u8, "ctl", 0u64, 0u64), (4u8, label, 0u64, 0u64)],
            ))
            .err()
            .expect("invalid domain must refuse");
            assert!(err.to_string().contains("--failure-domain"));
        }
    }

    #[test]
    fn fleet_sim_prepare_and_controller_refusals() {
        let Action::Invoke(Invocation::Compiler(mut req)) = hirsel_cli_args::parse(
            ["fleet", "sim", "pkg", "--hosts", "3", "--placement"].map(str::to_owned),
        )
        .unwrap() else {
            panic!()
        };
        assert!(prepare(&mut req).unwrap().is_none());
        assert_eq!(req.arguments, vec!["--hosts", "3", "--placement"]);
        assert!(req.options.contains(&Opt::Json));
        assert!(
            req.options
                .contains(&Opt::Setting("build.root_limit=536870912".to_owned()))
        );

        let Action::Invoke(Invocation::Fleet(bad_listen)) = hirsel_cli_args::parse(
            [
                "fleet",
                "control",
                "--state",
                "ctl",
                "--listen",
                "not-an-ip",
            ]
            .map(str::to_owned),
        )
        .unwrap() else {
            panic!()
        };
        let err = controller(bad_listen)
            .err()
            .expect("bad listen must refuse");
        assert_eq!(err.to_string(), "--listen expects IP:PORT");
    }
}

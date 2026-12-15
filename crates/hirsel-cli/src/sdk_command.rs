use crate::launch_settings as settings;
use hirsel_bundled::FRAME_SCHEMA;
use hirsel_cli_args::{Request, SdkOption as Opt};
use hirsel_sdk::{Describe, TsOutput, manifest_json, write_with_frame_as};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

#[path = "sdk_swift.rs"]
pub(crate) mod swift;

pub(crate) const BUILD_DESCRIBE: &str = "--build-sdk-describe";

type Error = Box<dyn std::error::Error>;

#[derive(serde::Serialize, serde::Deserialize)]
pub(crate) struct DescribeLaunch {
    n_place: u64,
    exec: Vec<String>,
}

impl DescribeLaunch {
    pub(crate) fn from_build(options: &hirsel_core_driver::native::NativeOptions) -> Self {
        Self {
            n_place: options
                .place_allowance
                .unwrap_or(settings::PLACE_DEFAULT_BYTES),
            exec: options
                .exec_grants()
                .iter()
                .map(|grant| grant.argument())
                .collect(),
        }
    }
}

pub struct Options {
    pub program: PathBuf,
    pub out: Option<PathBuf>,
    pub timeout: Duration,
    launch: Option<DescribeLaunch>,
    pub build: Vec<String>,
    ts_output: TsOutput,
    describe_out: Option<PathBuf>,
}
impl Options {
    pub fn read(invocation: Request<Opt>) -> Result<Self, Error> {
        let program: PathBuf = invocation
            .positional
            .ok_or_else(|| {
                let input = if invocation.command.name == "sdk swift" {
                    "a program directory"
                } else {
                    "a program directory or built executable"
                };
                format!("{} requires {input}", invocation.command.name)
            })?
            .into();
        let mut out = None;
        let mut ts_output = TsOutput::default();
        let mut describe_out = None;
        let mut settings = settings::Assignments::default();
        let inputs = invocation
            .options
            .iter()
            .any(|o| matches!(o, Opt::Inputs(_)));
        let mut build = Vec::new();
        for option in invocation.options {
            match option {
                Opt::Output(text) => out = Some(PathBuf::from(text)),
                Opt::BrowserOnly => ts_output = TsOutput::BrowserOnly,
                Opt::DescribeOut(text) => describe_out = Some(PathBuf::from(text)),
                Opt::OptGoal(_) => {
                    return Err("sdk ts --opt-goal requires a Wasm compute target".into());
                }
                Opt::Package(_) => {
                    return Err("sdk ts --package applies only to Wasm exports".into());
                }
                Opt::Setting(value) => settings.insert(&value)?,
                _ => {
                    let (name, value) = match option {
                        Opt::Runtime(value) => ("--runtime", Some(value)),
                        Opt::Backend(value) => ("--backend", Some(value)),
                        Opt::Cc(value) => ("--cc", Some(value)),
                        Opt::Target(value) => ("--target", Some(value)),
                        Opt::Inputs(value) => ("--inputs", Some(value)),
                        Opt::PackageStore(value) => ("--package-store", Some(value)),
                        Opt::Locked => ("--locked", None),
                        Opt::Offline => ("--offline", None),
                        Opt::Frozen => ("--frozen", None),
                        Opt::Libraries(value) => ("--libraries", Some(value)),
                        Opt::Entry(value) => ("--entry", Some(value)),
                        Opt::Store(value) => ("--store", Some(value)),
                        Opt::CoreProduct(value) => ("--core-product", Some(value)),
                        Opt::SourceCore => ("--source-core", None),
                        Opt::SourceStd => ("--source-std", None),
                        Opt::Release => ("--release", None),
                        Opt::DebugLines(value) => ("--debug-lines", Some(value)),
                        _ => return Err("unsupported sdk build option".into()),
                    };
                    build.push(name.into());
                    if let Some(value) = value {
                        build.push(value);
                    }
                }
            }
        }
        if matches!(
            invocation.command.name,
            "sdk hirsel" | "sdk swift" | "sdk swift-remote" | "sdk rust-remote"
        ) && out.is_none()
        {
            return Err(format!("{} requires --output DIR", invocation.command.name).into());
        }
        if invocation.command.name == "sdk ts" && out.is_none() {
            out = Some(PathBuf::from("sdk/main"));
        }
        let timeout = settings::duration(
            settings::PLACE_TIMEOUT,
            settings
                .number(settings::PLACE_TIMEOUT)?
                .unwrap_or(settings::PLACE_TIMEOUT_MS),
        )?;
        let cli_place = settings.number(settings::PLACE_BYTES)?;
        // A package build returns the settings of the workspace it checked.
        // Explicit corpus inputs and Swift slices do not use that build.
        let launch = if program.is_dir() && !inputs && invocation.command.name != "sdk swift" {
            None
        } else {
            let (manifest, exec) = if program.is_dir() {
                hirsel_pkg::package_workspace::launch_settings_and_exec(&program)?
            } else {
                Default::default()
            };
            let n_place = settings::merge(settings::PLACE_BYTES.key, cli_place, manifest.n_place)?
                .or_else(|| hirsel_launch::allowance(&program))
                .unwrap_or(settings::PLACE_DEFAULT_BYTES);
            Some(DescribeLaunch { n_place, exec })
        };
        let root = settings.number(settings::BUILD_ROOT)?;
        settings.finish()?;
        if let Some(root) = root {
            build.extend([
                "--set".into(),
                format!("{}={root}", settings::BUILD_ROOT.key),
            ]);
        }
        if let Some(bytes) = cli_place {
            if !program.is_file() {
                build.extend([
                    "--set".into(),
                    format!("{}={bytes}", settings::PLACE_BYTES.key),
                ]);
            }
        }
        Ok(Self {
            program,
            out,
            timeout,
            launch,
            build,
            ts_output,
            describe_out,
        })
    }
}

/// The launcher owns timeout, kill/reap and response bounds. Generation has no
/// output effects until the child and every schema/name have succeeded.
pub fn run(options: Options) -> Result<i32, Error> {
    run_with(options, describe_with_exec)
}

pub(crate) fn write_protocol(request: Request<Opt>) -> Result<(), Error> {
    let name = request.command.name;
    let format = if request.options.contains(&Opt::BrowserOnly) {
        TsOutput::BrowserOnly
    } else {
        TsOutput::Packaged
    };
    let out = request
        .options
        .into_iter()
        .find_map(|option| match option {
            Opt::Output(path) => Some(path),
            _ => None,
        })
        .ok_or_else(|| format!("{name} requires --output DIR"))?;
    if name == "sdk rust-protocol" {
        hirsel_sdk::write_rust_protocol(FRAME_SCHEMA, Path::new(&out))
    } else {
        hirsel_sdk::write_ts_protocol_as(FRAME_SCHEMA, Path::new(&out), format)
    }
}

pub(crate) fn run_hirsel(options: Options) -> Result<i32, Error> {
    launch_and_generate(options, describe_with_exec, |description, out| {
        let out = out.ok_or("sdk hirsel requires --output DIR")?;
        hirsel_sdk::write_hirsel(&description, &out)
    })
}

pub(crate) fn run_rust_remote(options: Options) -> Result<i32, Error> {
    launch_and_generate(options, describe_with_exec, |description, out| {
        let out = out.ok_or("sdk rust-remote requires --output DIR")?;
        hirsel_sdk::write_rust_remote(&description, FRAME_SCHEMA, &out)
    })
}

pub(crate) fn run_swift_remote(options: Options) -> Result<i32, Error> {
    launch_and_generate(options, describe_with_exec, |description, out| {
        let out = out.ok_or("sdk swift-remote requires --output DIR")?;
        hirsel_sdk::write_swift_remote(&description, FRAME_SCHEMA, &out)
    })
}

pub(crate) fn describe(
    executable: &Path,
    n_place: u64,
    timeout: Duration,
) -> Result<Vec<u8>, Error> {
    describe_with_exec(executable, n_place, timeout, &[])
}

pub(crate) fn describe_with_exec(
    executable: &Path,
    n_place: u64,
    timeout: Duration,
    exec: &[String],
) -> Result<Vec<u8>, Error> {
    if let Some(response) = crate::request::launch::dev::served::describe(executable, n_place)? {
        return Ok(response);
    }
    describe_at(executable, n_place, timeout, None, exec)
}

pub(crate) fn describe_at(
    executable: &Path,
    n_place: u64,
    timeout: Duration,
    workdir: Option<&Path>,
    exec: &[String],
) -> Result<Vec<u8>, Error> {
    match crate::describe::describe_child_at(executable, n_place, timeout, workdir, exec) {
        Ok(bytes) => Ok(bytes),
        Err(crate::describe::DescribeError::PlaceError(bytes)) => {
            Err(hirsel_sdk::place_error(&bytes)?.into())
        }
        Err(error) => Err(Box::new(error)),
    }
}

fn run_with(
    options: Options,
    describe: impl FnOnce(&Path, u64, Duration, &[String]) -> Result<Vec<u8>, Error>,
) -> Result<i32, Error> {
    let format = options.ts_output;
    launch_and_generate(options, describe, |description, out| {
        if let Some(out) = out {
            write_with_frame_as(&description, FRAME_SCHEMA, &out, format)?;
        } else {
            let manifest: serde_json::Value = serde_json::from_str(&manifest_json(&description)?)?;
            let mut env = hirsel_cli_output::Envelope::read("sdk json");
            env.set_result(manifest);
            env.render(true);
        }
        Ok(())
    })
}

fn launch_and_generate(
    options: Options,
    describe: impl FnOnce(&Path, u64, Duration, &[String]) -> Result<Vec<u8>, Error>,
    generate: impl FnOnce(Describe, Option<PathBuf>) -> Result<(), Error>,
) -> Result<i32, Error> {
    let work = tempfile::tempdir()?;
    let built = options.program.is_file();
    let (executable, launch) = if built {
        if let Some(flag) = options.build.first() {
            return Err(format!("{flag} applies when building a program directory").into());
        }
        (
            options.program.canonicalize()?,
            options
                .launch
                .ok_or("SDK program directory became a file")?,
        )
    } else {
        let _build = hirsel_meter::law_report::span("sdk_build");
        let executable = work.path().join("server");
        #[expect(
            clippy::disallowed_methods,
            reason = "re-runs this CLI in the developer's own session"
        )]
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg(BUILD_DESCRIBE)
            .arg(&options.program)
            .args(&options.build)
            .arg("--no-debug-bundle")
            .arg("-o")
            .arg(&executable);
        if options.out.is_some() {
            cmd.stderr(Stdio::inherit()).stdin(Stdio::inherit());
        }
        let output = cmd.output()?;
        if !output.status.success() {
            let code = output.status.code().unwrap_or(1);
            if options.out.is_some() {
                return Ok(code);
            }
            let detail = String::from_utf8_lossy(&output.stderr);
            return Err(if detail.trim().is_empty() {
                format!("sdk json: build failed with exit {code}")
            } else {
                detail.trim().to_owned()
            }
            .into());
        }
        let launch = match options.launch {
            Some(launch) => launch,
            None => serde_json::from_slice(&output.stdout)?,
        };
        (executable, launch)
    };
    let DescribeLaunch { n_place, exec } = launch;
    let exec: &[String] = if !built
        && !exec.is_empty()
        && hirsel_launch::services(&executable).is_ok_and(|services| services.exec)
    {
        &exec
    } else {
        &[]
    };
    let launch = hirsel_meter::law_report::span("sdk_describe");
    let response = describe(&executable, n_place, options.timeout, exec)?;
    drop(launch);
    let decode = hirsel_meter::law_report::span("sdk_decode");
    let description = Describe::read(&response)?;
    drop(decode);
    let staged = (options.describe_out.as_deref())
        .map(|path| stage(path, &response))
        .transpose()?;
    let emission = hirsel_meter::law_report::span("sdk_generate");
    generate(description, options.out)?;
    drop(emission);
    if let (Some(staged), Some(path)) = (staged, &options.describe_out) {
        hirsel_durable_publish::durable_publish(&staged, path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let _ = staged.keep();
    }
    Ok(0)
}

fn stage(path: &Path, bytes: &[u8]) -> Result<tempfile::TempPath, Error> {
    use std::io::Write;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let named = |error: std::io::Error| format!("{}: {error}", path.display());
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(named)?;
    file.write_all(bytes).map_err(named)?;
    Ok(file.into_temp_path())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Options, Error> {
        match hirsel_cli_args::parse(args.iter().map(|s| (*s).to_owned()))? {
            hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Sdk(invocation)) => {
                Options::read(invocation)
            }
            _ => Err("expected invocation".into()),
        }
    }
    #[test]
    fn sdk_command_options() {
        let options = parse(&["sdk", "ts", "server", "-o", "bindings"]).unwrap();
        assert_eq!(options.out, Some(PathBuf::from("bindings")));
        assert_eq!(options.ts_output, TsOutput::Packaged);
        assert_eq!(
            parse(&["sdk", "ts", "server", "--browser-only"])
                .unwrap()
                .ts_output,
            TsOutput::BrowserOnly
        );
        assert!(parse(&["sdk", "ts", "server", "--out", "bindings"]).is_err());
        assert_eq!(options.timeout, Duration::from_secs(10));
        assert_eq!(options.launch.unwrap().n_place, 16 * 1024 * 1024);
        let options = parse(&[
            "sdk",
            "ts",
            "server",
            "--output",
            "bindings",
            "--set",
            "build.place_timeout_ms=500",
            "--set",
            "place.n_place=65536",
        ])
        .unwrap();
        assert_eq!(options.timeout, Duration::from_millis(500));
        assert_eq!(options.launch.unwrap().n_place, 65536);
        for seconds in ["0", "-1", "NaN", "inf"] {
            assert!(
                parse(&[
                    "sdk",
                    "ts",
                    "server",
                    "--output",
                    "bindings",
                    "--set",
                    &format!("build.place_timeout_ms={seconds}")
                ])
                .is_err()
            );
        }
        for extra in [
            &["--n-place", "65536"][..],
            &["--set", "place.n_place=65536", "--n-place", "65536"],
            &["--set", "place.n_place=0"],
            &[
                "--set",
                "place.n_place=65536",
                "--set",
                "place.n_place=65536",
            ],
            &["--set", "host.idle_ms=1000"],
        ] {
            let mut command = vec!["sdk", "ts", "server", "-o", "bindings"];
            command.extend(extra);
            assert!(parse(&command).is_err(), "{extra:?}");
        }
        assert_eq!(
            parse(&["sdk", "ts", "server"]).unwrap().out,
            Some("sdk/main".into())
        );
        assert!(parse(&["sdk", "js", "server", "--output", "bindings"]).is_err());
        let hirsel_opts = parse(&["sdk", "hirsel", "server", "-o", "place_sdk"]).unwrap();
        assert_eq!(hirsel_opts.out, Some(PathBuf::from("place_sdk")));
        assert!(parse(&["sdk", "hirsel", "server"]).is_err());
    }
    #[test]
    fn sdk_command_does_not_write_after_a_describe_error() {
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("server");
        std::fs::write(&server, []).unwrap();
        let output = dir.path().join("out");
        let options = Options {
            program: server,
            out: Some(output.clone()),
            timeout: Duration::from_secs(10),
            launch: Some(DescribeLaunch {
                n_place: 7,
                exec: vec!["--hirsel-exec=profiles.hcfg probe".into()],
            }),
            build: vec![],
            ts_output: TsOutput::Packaged,
            describe_out: None,
        };
        let error = run_with(options, |_, n_place, _, exec| {
            assert_eq!(n_place, 7);
            assert!(exec.is_empty());
            Err("PlaceTimedOut".into())
        })
        .unwrap_err();
        assert_eq!(error.to_string(), "PlaceTimedOut");
        assert!(!output.exists());
    }

    #[test]
    fn sdk_command_uses_the_build_for_package_launch_settings_only() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("app.hirsel"), "pub fn main() -> () {}\n").unwrap();
        std::fs::write(
            dir.path().join("hirsel.hcfg"),
            r#"pkg_v1.Package(
    name: "fixture.test/app",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("app.hirsel", "app")],
    dependencies: [],
    program: Some(Program(
        module: Some("app"),
        function: Some("main"),
        grants: Some([Clock, Exec(policy: "profiles.hcfg", profiles: ["probe", "aux"])]),
    )),
)
"#,
        )
        .unwrap();
        let dir = dir.path().to_str().unwrap();
        let package =
            parse(&["sdk", "ts", dir, "--locked", "--offline", "--browser-only"]).unwrap();
        assert!(package.launch.is_none());
        let options = parse(&["sdk", "ts", dir, "--inputs", "corpus.json", "-o", "out"]).unwrap();
        assert_eq!(
            options.launch.unwrap().exec,
            vec!["--hirsel-exec=profiles.hcfg probe,aux".to_owned()]
        );
    }

    #[test]
    fn sdk_command_uses_bounded_child_and_preserves_errors() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let server = dir.path().join("server");
        let output = dir.path().join("out");
        std::fs::create_dir(&output).unwrap();
        let marker = output.join("keep");
        std::fs::write(&marker, "unchanged").unwrap();
        let check = |body: &str, n_place, timeout, expected: &str| {
            std::fs::write(&server, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o700)).unwrap();
            let options = Options {
                program: server.clone(),
                out: Some(output.clone()),
                timeout,
                launch: Some(DescribeLaunch {
                    n_place,
                    exec: vec![],
                }),
                build: vec![],
                ts_output: TsOutput::Packaged,
                describe_out: None,
            };
            assert_eq!(run(options).unwrap_err().to_string(), expected);
            assert_eq!(std::fs::read_to_string(&marker).unwrap(), "unchanged");
            assert_eq!(std::fs::read_dir(&output).unwrap().count(), 1);
        };
        let response_timeout = Duration::from_secs(3600);
        for n_place in [0, 1] {
            check(
                "printf '\\000\\000\\000\\000\\010\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000\\000'; exit 2",
                n_place,
                response_timeout,
                "PlaceCapacity(Room { requested: 8, available: 0 })",
            );
        }
        check(
            "printf '\\001\\000\\000\\000\\003\\000\\000\\000abc'; exit 2",
            4096,
            response_timeout,
            "AlreadyRegistered([97, 98, 99])",
        );
        check(
            "exec python3 -c 'import threading; threading.Event().wait()'",
            4096,
            Duration::from_millis(100),
            "PlaceTimedOut (signal: 9 (SIGKILL))",
        );
    }
}

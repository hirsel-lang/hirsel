use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Command,
};

use crate::tape_cli::outputs::Mode;
use hirsel_test_runner::test_run::{DirRebindings, Runner};
use std::{fs::File, process::ExitStatus};

type Error = Box<dyn std::error::Error>;

/// Run in the requesting process when it owns guest stream or directory descriptors.
pub(super) fn run_guest(
    output: &super::Output<'_>,
    runner: &Runner,
    args: &[String],
    record_path: Option<&str>,
    profile: Option<&crate::prof_command::Run>,
    streams: Option<&[File; 2]>,
    rebindings: Option<&DirRebindings>,
) -> Result<Option<ExitStatus>, Error> {
    let Some(native) = &output.native else {
        return Ok(None);
    };
    let path = std::fs::canonicalize(&native.executable)?;
    if let Some(profile) = profile {
        return profile.capture(&path, args, record_path, streams).map(Some);
    }
    let mut program = runner.command(&path)?;
    program.args(args);
    if let Some([stdout, stderr]) = streams {
        program
            .stdout(stdout.try_clone()?)
            .stderr(stderr.try_clone()?);
    }
    if let Some(rebindings) = rebindings {
        rebindings.pass(&mut program)?;
    }
    if let Some(path) = record_path {
        program.env("HIRSEL_RECORD", path);
    }
    Ok(Some(hirsel_launch::execute(&mut program, &path)?))
}

pub struct Launch {
    pub argv: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    /// APP-4: the invocation's reserved `Env` names, set or cleared after `env`.
    pub reserved: hirsel_core_net::ReservedEnv,
    pub(crate) image: PathBuf,
    /// Open descriptor verified against a managed generation inventory. When
    /// present, launch metadata reads and exec use this fd instead of `image`.
    pub(crate) image_file: Option<std::fs::File>,
    pub(crate) mode: Mode,
    pub(crate) keep: Option<hirsel_store::Scratch>,
    pub(crate) json_helper: Option<(&'static str, hirsel_envelope::ContractMode)>,
}

impl Launch {
    pub(crate) fn command(
        argv: &[OsString],
        env: &[(OsString, OsString)],
        reserved: &hirsel_core_net::ReservedEnv,
    ) -> Command {
        Self::command_for(None, argv, env, reserved)
    }

    pub(crate) fn command_for(
        image_file: Option<&std::fs::File>,
        argv: &[OsString],
        env: &[(OsString, OsString)],
        reserved: &hirsel_core_net::ReservedEnv,
    ) -> Command {
        let mut command = match image_file {
            Some(file) => hirsel_host_tools::release_command(file, Path::new(&argv[0])),
            None =>
            {
                #[expect(
                    clippy::disallowed_methods,
                    reason = "the request carries the run's whole environment, which envs sets"
                )]
                Command::new(&argv[0])
            }
        };
        command
            .args(&argv[1..])
            .envs(env.iter().map(|(name, value)| (name, value)));
        for (name, value) in reserved.entries() {
            use std::os::unix::ffi::OsStrExt;
            match value {
                Some(value) => command.env(name, std::ffi::OsStr::from_bytes(value)),
                None => command.env_remove(name),
            };
        }
        command
    }

    pub(super) fn run(&self) -> Result<i32, Error> {
        if let Some((name, contract)) = self.json_helper {
            let command = Self::command_for(
                self.image_file.as_ref(),
                &self.argv,
                &self.env,
                &self.reserved,
            );
            match &self.image_file {
                Some(file) => hirsel_cli_launcher::operator_cli::helper_output::capture_file(
                    name, contract, command, file,
                ),
                None => hirsel_cli_launcher::operator_cli::helper_output::capture(
                    name,
                    contract,
                    command,
                    &self.image,
                ),
            }
        } else {
            Self::execute_mode_file(
                self.image_file.as_ref(),
                &self.argv,
                &self.env,
                &self.reserved,
                &self.mode,
                &self.image,
            )
        }
    }

    /// Run the program and return its exit status, or 128 plus the signal number.
    pub fn execute(argv: &[OsString], env: &[(OsString, OsString)]) -> Result<i32, Error> {
        Self::execute_mode(
            argv,
            env,
            &hirsel_core_net::ReservedEnv::EMPTY,
            &Mode::Run,
            Path::new(&argv[0]),
        )
    }

    pub(crate) fn execute_mode(
        argv: &[OsString],
        env: &[(OsString, OsString)],
        reserved: &hirsel_core_net::ReservedEnv,
        mode: &Mode,
        image: &Path,
    ) -> Result<i32, Error> {
        Self::execute_mode_file(None, argv, env, reserved, mode, image)
    }

    fn execute_mode_file(
        image_file: Option<&std::fs::File>,
        argv: &[OsString],
        env: &[(OsString, OsString)],
        reserved: &hirsel_core_net::ReservedEnv,
        mode: &Mode,
        image: &Path,
    ) -> Result<i32, Error> {
        let mut command = Self::command_for(image_file, argv, env, reserved);
        let status = match mode {
            Mode::Run => match image_file {
                Some(file) => hirsel_launch::execute_file(&mut command, file),
                None => hirsel_launch::execute(&mut command, image),
            },
            Mode::Replay(export) => {
                match image_file {
                    Some(file) => hirsel_launch::read_services(file),
                    None => hirsel_launch::services(image),
                }?
                .direct(&mut command)?;
                crate::tape_cli::outputs::execute(&mut command, export.as_ref())
            }
        }
        .map_err(|e| format!("run execution {:?}: {e}", argv[0]))?;
        if !status.success() {
            eprintln!("hirsel: main {}", hirsel_launch::outcome_text(status));
        }
        Ok(match mode {
            Mode::Run => hirsel_launch::guest_exit(status),
            Mode::Replay(_) => status.code().unwrap_or(1),
        })
    }
}

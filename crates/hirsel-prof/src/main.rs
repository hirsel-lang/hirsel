//! `libexec/hirsel/prof`: the installed profiler. `hirsel prof` reads the
//! command, its settings and the workspace, then hands this program one
//! [`Job`] as its only argument. Everything that samples a process runs here,
//! so the compiler links no sampler; the checked `prof-image` helper builds
//! the `.hprof` profile from what this program stages.
hirsel_guard::install!();

// Prints go through `hirsel_guard::output`: Rust's ignored SIGPIPE stays, and a
// reader that closes early (`| head`) ends the process quietly there.
macro_rules! println {
    () => {
        ::hirsel_guard::output::write(false, format_args!("\n"))
    };
    ($($arg:tt)*) => {
        ::hirsel_guard::output::write(false, format_args!("{}\n", format_args!($($arg)*)))
    };
}
macro_rules! eprintln {
    ($($arg:tt)*) => {
        ::hirsel_guard::output::write(true, format_args!("{}\n", format_args!($($arg)*)))
    };
}

use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hirsel_core_ids::prof_job::{self, Job, Outcome};
use hirsel_native_link::native_debug::resolve_symbols;
use hirsel_prof::{CaptureOptions, Launch, ObservationOptions, ProfImageExec, SourceRoots};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let mut arguments = std::env::args_os().skip(1);
    let (Some(job), None) = (arguments.next(), arguments.next()) else {
        eprintln!("hirsel: the profiler takes one job from `hirsel prof`");
        return ExitCode::from(2);
    };
    let job = job
        .to_str()
        .ok_or_else(|| "the profiler job is not UTF-8".into())
        .and_then(|job| {
            serde_json::from_str::<Job>(job).map_err(Box::<dyn std::error::Error>::from)
        });
    match job.and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("hirsel: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(job: Job) -> Result<()> {
    match job {
        Job::Capture {
            launch,
            mode,
            sampling,
            outcome,
            prof_image,
        } => {
            let ended = match capture(launch, mode, &sampling, prof_image) {
                Ok(status) => Outcome::Exited(status.into_raw()),
                Err(error) => Outcome::Failed(error.to_string()),
            };
            std::fs::write(outcome, serde_json::to_vec(&ended)?)?;
            Ok(())
        }
        Job::Attach {
            pid,
            duration,
            sampling,
            debug,
            sources,
            prof_image,
        } => {
            let exec = ProfImageExec::from_helper(prof_image)?;
            let out = PathBuf::from(&sampling.out);
            hirsel_prof::attach(
                pid,
                duration,
                &options(&sampling, &out),
                &source_roots(sources),
                &exec,
                |path, image| resolve_symbols(path, image, debug.as_deref().map(Path::new)),
            )?;
            exec.report_capture(&out)?;
            eprintln!("hirsel: wrote {}", out.display());
            Ok(())
        }
    }
}

fn capture(
    launch: prof_job::Launch,
    mode: prof_job::Mode,
    sampling: &prof_job::Sampling,
    prof_image: prof_job::ProfImageHelper,
) -> Result<std::process::ExitStatus> {
    let exec = ProfImageExec::from_helper(prof_image)?;
    let executable = PathBuf::from(launch.executable);
    let sources = source_roots(launch.sources);
    let observation = launch
        .observation
        .as_ref()
        .map(|observation| ObservationOptions {
            path: Path::new(&observation.path),
            tasks: observation.tasks,
            mem: observation.mem,
            memory: observation.memory,
        });
    let launch = Launch {
        executable: &executable,
        arguments: &launch.arguments,
        record: launch.record.as_deref(),
        observation,
        source_roots: &sources,
        stdio: None,
    };
    let resolve = |path: &Path, image: &[u8]| resolve_symbols(path, image, None);
    let out = PathBuf::from(&sampling.out);
    let options = options(sampling, &out);
    let status = match mode {
        prof_job::Mode::Replay(out) => {
            return hirsel_prof::replay(&launch, Path::new(&out), &exec, resolve);
        }
        prof_job::Mode::Run => hirsel_prof::run(&launch, &options, &exec, resolve)?,
        prof_job::Mode::Rolling(recorder) => {
            return hirsel_prof::run_rolling(
                &launch,
                &options,
                recorder.recorder_bytes,
                recorder.snapshot_after_ns,
                &exec,
                resolve,
            );
        }
    };
    exec.report_capture(&out)?;
    Ok(status)
}

fn options<'a>(sampling: &'a prof_job::Sampling, out: &'a Path) -> CaptureOptions<'a> {
    CaptureOptions {
        out,
        freq: sampling.freq,
        pmu: sampling.pmu.as_deref(),
        kernel: sampling.kernel,
        stack_bytes: sampling.stack_bytes,
    }
}

fn source_roots(sources: prof_job::Sources) -> SourceRoots {
    SourceRoots {
        explicit: sources.explicit.map(PathBuf::from),
        workspace: sources
            .workspace
            .into_iter()
            .map(|(package, root)| (package, PathBuf::from(root)))
            .collect(),
        std: hirsel_bundled::STD_SOURCES,
        foreign: sources.foreign.map(PathBuf::from),
    }
}

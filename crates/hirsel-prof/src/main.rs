//! `libexec/hirsel/prof`: the installed profiler. `hirsel prof` reads the
//! command, its settings and the workspace, then hands this program one
//! [`Job`] as its only argument. Everything that samples a process or reads a
//! profile's SQLite database runs here, so the compiler links neither.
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
use hirsel_prof::{
    CaptureOptions, Launch, ObservationOptions, ProfImageExec, Profile, SourceRoots,
};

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
        } => {
            let out = PathBuf::from(&sampling.out);
            hirsel_prof::attach(
                pid,
                duration,
                &options(&sampling, &out),
                source_roots(sources),
                |path, image| resolve_symbols(path, image, debug.as_deref().map(Path::new)),
            )?;
            report_capture(&out)?;
            eprintln!("hirsel: wrote {}", out.display());
            Ok(())
        }
    }
}

fn capture(
    launch: prof_job::Launch,
    mode: prof_job::Mode,
    sampling: &prof_job::Sampling,
    prof_image: Option<prof_job::ProfImageHelper>,
) -> Result<std::process::ExitStatus> {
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
            return hirsel_prof::replay(&launch, Path::new(&out), resolve);
        }
        prof_job::Mode::Run => hirsel_prof::run(&launch, &options, resolve)?,
        prof_job::Mode::Rolling(recorder) => {
            let helper =
                prof_image.ok_or("rolling capture requires the verified prof-image helper")?;
            let exec = ProfImageExec::from_helper(helper)?;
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
    report_capture(&out)?;
    Ok(status)
}

fn report_capture(out: &Path) -> Result<()> {
    let profile = Profile::open(out)?;
    let quality = profile.quality()?;
    eprintln!(
        "hirsel: profile build_id={} image_digest={} symbol_tier={} sidecar_sha256={} lost_fraction={} unresolved_fraction={}",
        quality["build_id"],
        quality["image_digest"],
        quality["symbol_tier"],
        quality["sidecar_sha256"],
        quality["lost_fraction"],
        quality["unresolved_fraction"],
    );
    if let Some(buffers) = quality.get("perf_buffers") {
        eprintln!(
            "hirsel: perf rings={} data_bytes_per_ring={} peak_mapped_bytes={} peak_pending_bytes={} limited_by={}",
            buffers["peak_rings"],
            buffers["data_bytes_per_ring"],
            buffers["peak_mapped_bytes"],
            buffers["peak_pending_bytes"],
            buffers["limited_by"],
        );
        if let Some(advice) = quality["perf_loss_advice"].as_str() {
            eprintln!("hirsel: {} lost. {advice}", quality["samples_lost"]);
        }
    }
    Ok(())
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

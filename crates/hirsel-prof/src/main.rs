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

use std::io::Write as _;
use std::os::unix::process::ExitStatusExt as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use hirsel_core_ids::prof_job::{self, Job, Outcome};
use hirsel_native_link::native_debug::resolve_symbols;
use hirsel_prof::{
    CaptureMode, CaptureOptions, Launch, ObservationOptions, Profile, Query, SourceRoots,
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
    let json_query_cmd = match &job {
        Ok(Job::Query {
            query, json: true, ..
        }) => Some(query_command_name(query)),
        _ => None,
    };
    match job.and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if let Some(command) = json_query_cmd {
                use hirsel_envelope::{
                    ContractMode, DiagnosticKind, Envelope, ExitClass, RefusalCode, RetryPolicy,
                };
                let mut env: Envelope<serde_json::Value> =
                    Envelope::ok(command, ContractMode::Read, None);
                env.fail_simple(
                    RefusalCode::InvalidInput,
                    ExitClass::Invalid,
                    DiagnosticKind::Input,
                    error.to_string(),
                    RetryPolicy::None,
                    None,
                );
                env.normalize();
                println!(
                    "{}",
                    serde_json::to_string(&env).expect("profiler envelope serializes")
                );
            } else {
                eprintln!("hirsel: {error}");
            }
            ExitCode::from(2)
        }
    }
}

fn query_command_name(query: &prof_job::Query) -> &'static str {
    use prof_job::Query as Job;
    match query {
        Job::Summary => "prof summary",
        Job::Tail => "prof tail",
        Job::Schema => "prof schema",
        Job::PeakMem => "prof peak-mem",
        Job::Stages => "prof stages",
        Job::Units => "prof units",
        Job::Losses => "prof losses",
        Job::Top { .. } => "prof top",
        Job::Annotate { .. } => "prof annotate",
        Job::Callers { .. } => "prof callers",
        Job::Callees { .. } => "prof callees",
        Job::Diff { .. } => "prof diff",
        Job::Sql { .. } => "prof sql",
    }
}

fn run(job: Job) -> Result<()> {
    match job {
        Job::Capture {
            launch,
            mode,
            sampling,
            outcome,
        } => {
            let ended = match capture(launch, mode, &sampling) {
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
        Job::Snapshot { out } => {
            let out = PathBuf::from(out);
            let saved = hirsel_prof::snapshot(&out).map_err(|error| {
                format!(
                    "no snapshot of the rolling capture writing {}: {error}",
                    out.display()
                )
            })?;
            report_capture(&saved)?;
            println!("{}", saved.display());
            Ok(())
        }
        Job::Query {
            profile,
            query,
            limit,
            json,
        } => self::query(Path::new(&profile), &query, limit, json),
        Job::Timeline {
            profile,
            selection,
            html,
        } => {
            let report = hirsel_prof::timeline(Path::new(&profile), &selection)?;
            let json = serde_json::to_string(&report)?;
            if let Some(out) = html {
                let template = include_str!("viewer.html");
                let placeholder = "__HIRSEL_TIMELINE_JSON__";
                assert_eq!(template.matches(placeholder).count(), 1);
                let escaped = json
                    .replace('&', r"\u0026")
                    .replace('<', r"\u003c")
                    .replace('>', r"\u003e")
                    .replace('\u{2028}', r"\u2028")
                    .replace('\u{2029}', r"\u2029");
                let path = Path::new(&out);
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let mut file = tempfile::NamedTempFile::new_in(parent)?;
                file.write_all(template.replacen(placeholder, &escaped, 1).as_bytes())?;
                hirsel_durable_publish::durable_publish_new(&file.into_temp_path(), path)?;
            } else {
                println!("{json}");
            }
            Ok(())
        }
        Job::ExportPprof { input, out } => {
            hirsel_prof::export_pprof(Path::new(&input), Path::new(&out))
        }
        Job::Symbolize { trace, executable } => {
            let path = Path::new(&executable);
            let trace = std::fs::read_to_string(trace)?;
            let image = std::fs::read(path)?;
            let frames = hirsel_prof::symbolize_panic(&trace, &image, || {
                resolve_symbols(path, &image, None)
            })?;
            let mut out = hirsel_guard::output::stdout().lock();
            for frame in frames {
                writeln!(out, "{frame}")?;
            }
            Ok(())
        }
    }
}

fn capture(
    launch: prof_job::Launch,
    mode: prof_job::Mode,
    sampling: &prof_job::Sampling,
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
        prof_job::Mode::Rolling(recorder) => hirsel_prof::run_rolling(
            &launch,
            &options,
            recorder.recorder_bytes,
            recorder.snapshot_after_ns,
            resolve,
        )?,
    };
    report_capture(&out)?;
    Ok(status)
}

/// A rolling profile also reports its trigger, retained window and the
/// disjoint fates of its runtime events, using the names in its quality JSON.
/// Attempts are retained, evicted, dropped or omitted.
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
    if profile.capture_mode() == CaptureMode::Rolling {
        eprintln!(
            "hirsel: rolling snapshot_trigger={} snapshot_ns={} trigger_request={} retained_first_ns={} retained_last_ns={} runtime_events_attempted={} runtime_events_retained={} runtime_events_evicted={} runtime_events_dropped={} runtime_events_omitted={} runtime_workers_active={} runtime_workers_pooled={} trigger_tracking_gaps={} verdict={}",
            quality["snapshot_trigger"],
            quality["snapshot_ns"],
            quality["trigger_request"],
            quality["retained_first_ns"],
            quality["retained_last_ns"],
            quality["runtime_events_attempted"],
            quality["runtime_events_retained"],
            quality["runtime_events_evicted"],
            quality["runtime_events_dropped"],
            quality["runtime_events_omitted"],
            quality["runtime_workers_active"],
            quality["runtime_workers_pooled"],
            quality["trigger_tracking_gaps"],
            quality["verdict"],
        );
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

fn query(profile: &Path, query: &prof_job::Query, limit: usize, json: bool) -> Result<()> {
    use prof_job::Query as Job;
    let request = match query {
        Job::Summary => Query::Summary,
        Job::Tail => Query::Tail,
        Job::Schema => Query::Schema,
        Job::PeakMem => Query::PeakMem,
        Job::Stages => Query::Stages,
        Job::Units => Query::Units,
        Job::Losses => Query::Losses,
        Job::Top {
            by,
            event,
            group,
            filter,
        } => Query::Top {
            by: *by,
            event: event.as_deref(),
            group: *group,
            filter: filter.as_deref(),
        },
        Job::Annotate { target } => Query::Annotate { target },
        Job::Callers { target, depth } => Query::Callers {
            target,
            depth: *depth,
        },
        Job::Callees { target, depth } => Query::Callees {
            target,
            depth: *depth,
        },
        Job::Diff {
            head,
            by,
            group,
            min_delta_pct,
        } => Query::Diff {
            head: Path::new(head),
            by: *by,
            group: *group,
            min_delta_pct: *min_delta_pct,
        },
        Job::Sql { statement, timeout } => Query::Sql {
            statement,
            timeout: *timeout,
        },
    };
    let command = query_command_name(query);
    let report = hirsel_prof::query(profile, request, limit)?;
    if json {
        let mut env = hirsel_envelope::Envelope::ok(
            command,
            hirsel_envelope::ContractMode::Read,
            Some(serde_json::json!({"quality": report.quality, "result": report.result})),
        );
        env.outcome = hirsel_envelope::Outcome::observed();
        env.normalize();
        println!("{}", serde_json::to_string(&env)?);
    } else {
        for (key, value) in report.quality.as_object().expect("quality object") {
            println!("{key} = {value}");
        }
        println!();
        println!("{:#}", report.result);
    }
    Ok(())
}

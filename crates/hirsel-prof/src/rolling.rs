//! The target owns a bounded recorder. Only this observer opens SQLite files.
use crate::capture::{
    Capture, CaptureOptions, Launch, ObservationOptions, Provenance, SymbolSource, cmdline, finish,
};
use crate::observation::Observation;
use crate::profile::{CaptureMode, ProfileWriter, Result};
use crate::record::RUNTIME;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::Duration;

fn sibling(out: &Path, suffix: &str) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn numbered(out: &Path, n: u64) -> PathBuf {
    sibling(out, &format!(".{n}.hprof"))
}

/// Ask the running profiler to publish a snapshot and return its completed path.
pub fn snapshot(out: &Path) -> Result<PathBuf> {
    let mut stream = UnixStream::connect(fs::read_link(sibling(out, ".control").join("manual"))?)?;
    let mut reply = [0; 8];
    stream.read_exact(&mut reply)?;
    match u64::from_le_bytes(reply) {
        0 => Err("another snapshot is in progress".into()),
        u64::MAX => Err("snapshot failed before publication".into()),
        n => Ok(numbered(out, n)),
    }
}

struct Control(PathBuf);
impl Drop for Control {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join("manual"));
        let _ = fs::remove_file(self.0.join("events"));
        let _ = fs::remove_dir(&self.0);
    }
}

fn accept(listener: &UnixListener) -> io::Result<Option<UnixStream>> {
    match listener.accept() {
        Ok((client, _)) => Ok(Some(client)),
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
        Err(error) => Err(error),
    }
}

fn refuse_overlaps(listener: &UnixListener) -> io::Result<()> {
    for _ in 0..16 {
        let Some(mut other) = accept(listener)? else {
            break;
        };
        let _ = other.write_all(&0u64.to_le_bytes());
    }
    Ok(())
}

struct Publisher<'a> {
    provenance: &'a Provenance,
    command: &'a str,
    start: u64,
    observer: &'a crate::flight::Observer,
    cpu: crate::rolling_cpu::RollingCpu,
    roots: &'a crate::SourceRoots,
}

impl Publisher<'_> {
    fn publish(&mut self, raw: &Path, out: &Path, final_cut: bool, incident: bool) -> Result<()> {
        let observation = Observation::read(raw)?;
        if (observation.snapshot_trigger()? == "exit") != final_cut {
            return Err("unexpected rolling snapshot trigger".into());
        }
        let writer = ProfileWriter::create(out)?;
        if incident {
            // Bound both the staged and last successful SQLite images to 64 MiB apiece.
            let page_size: i64 =
                writer
                    .connection()
                    .pragma_query_value(None, "page_size", |r| r.get(0))?;
            writer
                .connection()
                .pragma_update(None, "max_page_count", (64 << 20) / page_size)?;
        }
        observation.store(writer.connection())?;
        self.observer.store(writer.connection(), incident)?;
        let mut capture = Capture {
            mode: CaptureMode::Rolling,
            cmdline: self.command.to_owned(),
            start: self.start,
            end: observation.snapshot_end()?,
            samples_lost: 0,
            freq: 0,
            fallback: String::new(),
            kernel_capture: None,
            event: RUNTIME,
            provenance: self.provenance.clone(),
        };
        self.cpu
            .store(&writer, &mut capture, &observation, self.roots)?;
        finish(writer, capture)
    }

    fn retain(&mut self, raw: &Path, stage: &Path, out: &Path, replace: bool) -> Result<()> {
        self.publish(raw, stage, false, true)?;
        let result = if replace {
            hirsel_durable_publish::durable_publish(stage, out)
        } else {
            hirsel_durable_publish::durable_publish_new(stage, out)
        };
        if result.is_err() {
            let _ = fs::remove_file(stage);
        }
        Ok(result?)
    }
}

/// Launch an explicitly task-profiled executable and publish independent live cuts.
pub fn run_rolling(
    launch: &Launch<'_>,
    options: &CaptureOptions<'_>,
    recorder_bytes: u64,
    snapshot_after_ns: Option<u64>,
    resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
) -> Result<ExitStatus> {
    if !(1 << 20..=isize::MAX as u64).contains(&recorder_bytes) || snapshot_after_ns == Some(0) {
        return Err(
            "rolling capture requires at least 1048576 bytes and a positive threshold".into(),
        );
    }
    let Some(observation) = launch.observation.filter(|o| o.tasks && o.mem.is_none()) else {
        return Err("rolling capture requires runtime tasks without memory profiling".into());
    };
    if options.pmu.is_some() || options.kernel {
        return Err("rolling capture does not support PMU or kernel events".into());
    }
    let out = options.out;
    if out.try_exists()? {
        return Err(format!("{} already exists", out.display()).into());
    }
    let path = launch.executable.canonicalize()?;
    let program = hirsel_mod::slab::script_host_of(&path)?.unwrap_or_else(|| path.clone());
    let provenance = Provenance::load(&program, &mut File::open(&program)?, resolve)?;
    let command = cmdline(&path, launch.arguments)?;
    let directory = sibling(out, ".control");
    fs::DirBuilder::new().mode(0o700).create(&directory)?;
    let control = Control(directory);
    // Unix socket names are much shorter than ordinary profile paths.
    let socket_dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()?;
    let endpoint = socket_dir.path().canonicalize()?.join("manual");
    let listener = UnixListener::bind(&endpoint)?;
    listener.set_nonblocking(true)?;
    symlink(&endpoint, control.0.join("manual"))?;
    let endpoint = crate::flight::Endpoint::bind()?;
    symlink(&endpoint.path, control.0.join("events"))?;
    let incident_path = sibling(out, ".incident.hprof");
    if incident_path.try_exists()? {
        return Err("incident destination already exists".into());
    }
    let scratch = tempfile::tempdir_in(&control.0)?;
    let raw = scratch.path().join("capture");
    File::create_new(&raw)?;
    let idle = raw.with_extension("idle");
    File::create_new(&idle)?;
    let request = raw.with_extension("request");
    let ready = raw.with_extension("ready");
    let failed = raw.with_extension("failed");
    let pending = raw.with_extension("pending");
    #[expect(
        clippy::disallowed_methods,
        reason = "the profiled program runs in the caller's session with a fresh observation environment"
    )]
    let mut child = std::process::Command::new(&program);
    if program != path {
        child.arg(&path);
    }
    child.args(launch.arguments).env_remove("HIRSEL_RECORD");
    for key in ObservationOptions::KEYS {
        child.env_remove(key);
    }
    if let Some(record) = launch.record {
        child.env("HIRSEL_RECORD", record);
    }
    child.envs(
        ObservationOptions {
            path: &raw,
            ..observation
        }
        .environment(false)?,
    );
    let mut cpu = crate::rolling_cpu::RollingCpu::new(options, recorder_bytes)?;
    child.env(
        "HIRSEL_OBSERVER_RECORDER_BYTES",
        cpu.runtime_bytes().to_string(),
    );
    if let Some(delay) = snapshot_after_ns {
        child.env("HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS", delay.to_string());
    }
    child.env("HIRSEL_PROFILE_EVENTS", &endpoint.path);
    launch.redirect(&mut child)?;
    let start = crate::host::monotonic_ns()?;
    let mut child = cpu.spawn(child, launch, start)?;
    let observer = endpoint.start(child.id(), start, true)?;
    let mut publisher = Publisher {
        cpu,
        roots: launch.source_roots,
        provenance: &provenance,
        command: &command,
        start,
        observer: &observer,
    };
    let stage = scratch.path().join("incident");
    let mut pinned = false;
    let mut incident = false;
    let mut replace = false;
    let mut client = None::<UnixStream>;
    let mut index = 0u64;
    let status = loop {
        let exited = child.try_wait()?;
        publisher.cpu.poll();
        if !incident && client.is_none() && exited.is_none() && observer.pending() {
            match fs::rename(&idle, &request) {
                Ok(()) => incident = true,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    observer.complete(false);
                    eprintln!("hirsel: incident lost, another runtime cut in progress");
                }
                Err(error) => return Err(error.into()),
            }
        }
        if !incident
            && client.is_none()
            && exited.is_none()
            && let Some(mut control) = accept(&listener)?
        {
            match fs::rename(&idle, &request) {
                Ok(()) => client = Some(control),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    let _ = control.write_all(&0u64.to_le_bytes());
                }
                Err(error) => return Err(error.into()),
            }
        }
        if client.is_some() || incident {
            refuse_overlaps(&listener)?;
        }
        let failure = failed.try_exists()?;
        if failure || ready.try_exists()? {
            if !failure && !pinned {
                publisher.cpu.pin();
                pinned = true;
            }
            if incident && !failure && exited.is_none() && !observer.tail_ready()? {
                std::thread::sleep(Duration::from_millis(5));
                continue;
            }
            let name = if incident {
                incident_path.clone()
            } else {
                index += 1;
                numbered(out, index)
            };
            let result = if failure {
                Err("runtime snapshot write failed".into())
            } else {
                if incident {
                    publisher.retain(&pending, &stage, &name, replace)
                } else {
                    publisher.publish(&pending, &name, false, false)
                }
            };
            pinned = false;
            if incident {
                observer.complete(result.is_ok());
                replace |= result.is_ok();
                incident = false;
            }
            let reply = match result {
                Ok(()) => {
                    eprintln!("hirsel: wrote {}", name.display());
                    index
                }
                Err(error) => {
                    eprintln!("hirsel: snapshot failed: {error}");
                    u64::MAX
                }
            };
            if pending.try_exists()? {
                fs::remove_file(&pending)?;
            }
            refuse_overlaps(&listener)?;
            fs::rename(if failure { &failed } else { &ready }, &idle)?;
            if let Some(mut stream) = client.take() {
                let _ = stream.write_all(&reply.to_le_bytes());
            }
        }
        if let Some(status) = exited {
            break status;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    if let Some(mut stream) = client {
        let _ = stream.write_all(&u64::MAX.to_le_bytes());
    }
    if observer.pending() {
        observer.complete(false);
        eprintln!("hirsel: target exited before the incident cut");
    }
    publisher.cpu.pin();
    publisher.publish(&raw, out, true, false)?;
    Ok(status)
}

#[cfg(test)]
mod tests;

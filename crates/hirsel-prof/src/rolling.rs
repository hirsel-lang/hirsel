//! Thin OS rolling capture supervisor. The target owns a bounded recorder;
//! checked Hirsel `prof-image` decodes observations, unwinds CPU samples,
//! validates rolling invariants and encodes framed `.hprof` v1 cuts.
use crate::Result;
use crate::capture::{CaptureOptions, Launch, ObservationOptions, SymbolSource, cmdline};
use crate::flight::{FlightSnapshot, Observer};
use crate::prof_image::{
    ProfImageExec, push_bytes, push_str, push_u8, push_u16, push_u32, push_u64, stage_readonly_file,
};
use crate::record::Identity;
use crate::rolling_cpu::{PinnedCpu, RollingCpu};
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, symlink};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::Duration;

const MAX_INCIDENT_BYTES: usize = 64 << 20;

fn sibling(out: &Path, suffix: &str) -> PathBuf {
    let mut name = out.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn numbered(out: &Path, n: u64) -> PathBuf {
    sibling(out, &format!(".{n}.hprof"))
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
    prof_image: &'a ProfImageExec,
    scratch: &'a Path,
    command: &'a str,
    pid: u32,
    start: u64,
    runtime_bytes: u64,
    main_identity: Identity,
    main_exe_file: &'a str,
    sidecar_file: &'a str,
    observer: &'a Observer,
    cpu: RollingCpu,
}

impl Publisher<'_> {
    fn encode_bundle(
        &self,
        final_cut: bool,
        incident: bool,
        flight: &FlightSnapshot,
        pinned: &PinnedCpu,
    ) -> Result<Vec<u8>> {
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(b"HROLL001");
        push_u8(&mut buf, u8::from(final_cut));
        push_u8(&mut buf, u8::from(incident));
        push_u32(&mut buf, self.pid);
        push_u64(&mut buf, self.start);
        push_u64(&mut buf, self.runtime_bytes);
        push_u64(&mut buf, pinned.freq);
        push_u64(&mut buf, pinned.bytes);
        push_u8(&mut buf, u8::from(pinned.enabled));
        push_u8(&mut buf, u8::from(pinned.is_linux));
        push_u64(&mut buf, pinned.evicted);
        push_u64(&mut buf, pinned.evicted_through_ns);
        push_u64(&mut buf, pinned.pin_ns);
        let (dev_major, dev_minor, inode) = self.main_identity.parts();
        push_u64(&mut buf, u64::from(dev_major));
        push_u64(&mut buf, u64::from(dev_minor));
        push_u64(&mut buf, inode);
        push_str(&mut buf, crate::host::TARGET)?;
        push_str(&mut buf, crate::host::CLOCK)?;
        push_str(&mut buf, self.command)?;
        push_str(&mut buf, self.main_exe_file)?;
        push_str(&mut buf, self.sidecar_file)?;
        push_str(&mut buf, &pinned.fallback_reason)?;

        crate::prof_image::push_flight(&mut buf, flight)?;

        // Pinned raw perf records
        push_u32(
            &mut buf,
            u32::try_from(pinned.records.len()).map_err(|_| "perf record count overflow")?,
        );
        for rec in &pinned.records {
            push_u64(&mut buf, rec.time);
            push_u32(&mut buf, rec.kind);
            push_u16(&mut buf, rec.misc);
            push_u8(&mut buf, u8::from(rec.lifetime));
            push_bytes(&mut buf, &rec.payload)?;
        }

        // Auxiliary images (none staged in rolling cuts beyond main executable)
        push_u32(&mut buf, 0);
        Ok(buf)
    }

    fn build_cut_bytes(&mut self, raw: &Path, final_cut: bool, incident: bool) -> Result<Vec<u8>> {
        let flight = self.observer.snapshot(incident)?;
        let pinned = self.cpu.export_pinned();
        let bundle = self.encode_bundle(final_cut, incident, &flight, &pinned)?;
        let bundle_name = "bundle.bin";
        let bundle_path = self.scratch.join(bundle_name);
        fs::write(&bundle_path, &bundle)?;
        let obs_name = raw
            .file_name()
            .ok_or("rolling observation path must have a file name")?;
        let built = self.prof_image.output(
            self.scratch,
            &[
                OsStr::new("build-rolling"),
                OsStr::new(bundle_name),
                obs_name,
            ],
        );
        let _ = fs::remove_file(&bundle_path);
        let output = built?;
        if incident && output.len() > MAX_INCIDENT_BYTES {
            return Err("rolling incident profile exceeds 64 MiB limit".into());
        }
        Ok(output)
    }

    fn publish(&mut self, raw: &Path, out: &Path, final_cut: bool, incident: bool) -> Result<()> {
        let bytes = self.build_cut_bytes(raw, final_cut, incident)?;
        let stage = self.scratch.join("publish.tmp");
        let _ = fs::remove_file(&stage);
        fs::write(&stage, &bytes)?;
        let result = hirsel_durable_publish::durable_publish_new(&stage, out);
        if result.is_err() {
            let _ = fs::remove_file(&stage);
        }
        Ok(result?)
    }

    fn retain(&mut self, raw: &Path, stage: &Path, out: &Path, replace: bool) -> Result<()> {
        let bytes = self.build_cut_bytes(raw, false, true)?;
        let _ = fs::remove_file(stage);
        fs::write(stage, &bytes)?;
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

/// Launch an explicitly task-profiled executable and publish independent `.hprof` v1 cuts.
pub fn run_rolling(
    launch: &Launch<'_>,
    options: &CaptureOptions<'_>,
    recorder_bytes: u64,
    snapshot_after_ns: Option<u64>,
    prof_image: &ProfImageExec,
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
    let mut exe_file = File::open(&program)?;
    let main_identity = Identity::read(&exe_file)?;
    let mut exe_bytes = Vec::new();
    exe_file.read_to_end(&mut exe_bytes)?;
    let sidecar_bytes = match resolve(&program, &exe_bytes)? {
        SymbolSource::DetachedDwarf(bytes) => Some(bytes),
        _ => None,
    };
    drop(exe_bytes);
    drop(exe_file);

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
    let main_exe_file = "main.exe";
    stage_readonly_file(&program, &scratch.path().join(main_exe_file))?;
    let sidecar_file = if let Some(dbg) = sidecar_bytes {
        fs::write(scratch.path().join("sidecar.debug"), &dbg)?;
        "sidecar.debug"
    } else {
        ""
    };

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
    let mut child = Command::new(&program);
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
    let mut cpu = RollingCpu::new(options, recorder_bytes)?;
    let runtime_bytes = cpu.runtime_bytes();
    child.env("HIRSEL_OBSERVER_RECORDER_BYTES", runtime_bytes.to_string());
    if let Some(delay) = snapshot_after_ns {
        child.env("HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS", delay.to_string());
    }
    child.env("HIRSEL_PROFILE_EVENTS", &endpoint.path);
    launch.redirect(&mut child)?;
    let start = crate::host::monotonic_ns()?;
    let mut child = cpu.spawn(child, launch, start)?;
    let pid = child.id();
    let observer = endpoint.start(pid, start, true)?;
    let mut publisher = Publisher {
        prof_image,
        scratch: scratch.path(),
        command: &command,
        pid,
        start,
        runtime_bytes,
        main_identity,
        main_exe_file,
        sidecar_file,
        observer: &observer,
        cpu,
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
            } else if incident {
                publisher.retain(&pending, &stage, &name, replace)
            } else {
                publisher.publish(&pending, &name, false, false)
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
    prof_image.report_capture(out)?;
    Ok(status)
}

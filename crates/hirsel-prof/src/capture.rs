//! What a capture is asked to do, and the supervisor's half of every capture:
//! it stages the images, perf records and observations a host saw, and the
//! checked Hirsel `prof-image` builder turns them into the `.hprof` v1 profile.
//! Sampling itself is a host mechanism (`crate::host`).
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use hirsel_core_ids::{ContentHash, source};

use crate::Result;
use crate::flight::FlightSnapshot;
use crate::prof_image::{
    ProfImageExec, push_bool, push_len, push_str, push_u8, push_u16, push_u32, push_u64,
    stage_readonly_file,
};
use crate::record::{Event, Identity, Kind, Mapping, RUNTIME, Record, parse_mappings};
use crate::sources::Snapshot;

pub(crate) use hirsel_native_link::native_debug::SymbolSource;

/// The settings common to launching or attaching to a native process.
pub struct CaptureOptions<'a> {
    pub out: &'a Path,
    pub freq: u64,
    pub pmu: Option<&'a str>,
    /// Include Linux kernel execution in the sampling event when permitted.
    pub kernel: bool,
    /// User stack bytes copied per sample; `None` keeps the host default.
    /// Only a provider that copies stacks accepts it.
    pub stack_bytes: Option<u32>,
}

pub use hirsel_core_ids::prof_settings::MemMode;

#[derive(Clone, Copy)]
pub struct ObservationOptions<'a> {
    pub memory: hirsel_core_ids::prof_settings::Memory,
    pub path: &'a Path,
    pub tasks: bool,
    pub mem: Option<MemMode>,
}

impl<'a> ObservationOptions<'a> {
    /// The runtime's observation settings, then the rate at which a runtime
    /// that samples its own threads does so.
    pub(crate) const KEYS: [&str; 13] = [
        "HIRSEL_PROFILE",
        "HIRSEL_PROFILE_TASKS",
        "HIRSEL_PROFILE_MEM",
        "HIRSEL_PROFILE_CPU_HZ",
        hirsel_core_ids::prof_settings::MEMORY_ENV[0],
        hirsel_core_ids::prof_settings::MEMORY_ENV[1],
        hirsel_core_ids::prof_settings::MEMORY_ENV[2],
        hirsel_core_ids::prof_settings::MEMORY_ENV[3],
        hirsel_core_ids::prof_settings::MEMORY_ENV[4],
        "HIRSEL_PROFILE_MEM_ENTRIES",
        "HIRSEL_OBSERVER_RECORDER_BYTES",
        "HIRSEL_OBSERVER_SNAPSHOT_AFTER_NS",
        "HIRSEL_PROFILE_EVENTS",
    ];

    pub(crate) fn environment(
        self,
        replay: bool,
    ) -> io::Result<Vec<(&'static str, std::ffi::OsString)>> {
        let mut env = vec![
            (Self::KEYS[0], self.path.as_os_str().to_owned()),
            (Self::KEYS[1], if self.tasks { "1" } else { "0" }.into()),
        ];
        use hirsel_core_ids::prof_settings as fields;
        let policy = self.memory.check().map_err(io::Error::other)?;
        let replay_memory = replay && self.mem.is_some();
        let live_memory =
            !replay && self.mem == Some(MemMode::Sampled) && crate::host::LIVE_RSS_SAMPLING;
        for (field, value, applicable, implicit) in [
            (
                fields::RSS_MS,
                policy.rss_ms,
                live_memory,
                fields::RSS_MS.default,
            ),
            (
                fields::THRESHOLD,
                policy.threshold,
                replay_memory,
                fields::THRESHOLD.default,
            ),
            (
                fields::NEAR_MISSES,
                policy.near_misses,
                replay_memory,
                fields::NEAR_MISSES.default.min(policy.mem_entries),
            ),
            (
                fields::MEM_ENTRIES,
                policy.mem_entries,
                self.mem.is_some(),
                fields::MEM_ENTRIES.default,
            ),
            (
                fields::MEM_RATE,
                policy.mem_rate,
                self.mem == Some(MemMode::Sampled),
                fields::MEM_RATE.default,
            ),
        ] {
            if !applicable && value != implicit {
                return Err(io::Error::other(format!(
                    "{} is unavailable for this observer",
                    field.key
                )));
            }
        }
        if let Some(mode) = self.mem {
            env.push((Self::KEYS[2], mode.as_str().into()));
            for (key, n) in hirsel_core_ids::prof_settings::MEMORY_ENV.into_iter().zip([
                policy.rss_ms,
                policy.near_misses,
                policy.threshold,
                policy.mem_entries,
                policy.mem_rate,
            ]) {
                env.push((key, n.to_string().into()));
            }
        }
        Ok(env)
    }
}

pub struct Launch<'a> {
    pub executable: &'a Path,
    pub arguments: &'a [String],
    pub record: Option<&'a OsStr>,
    pub observation: Option<ObservationOptions<'a>>,
    pub source_roots: &'a crate::SourceRoots,
    pub stdio: Option<&'a [File; 2]>,
}

impl Launch<'_> {
    pub(crate) fn redirect(&self, command: &mut std::process::Command) -> io::Result<()> {
        if let Some([stdout, stderr]) = self.stdio {
            command
                .stdout(stdout.try_clone()?)
                .stderr(stderr.try_clone()?);
        }
        Ok(())
    }
}

/// Launch the existing native tape-replay entry without CPU sampling.
/// Its own verifier decides the exit status and no profile is published on refusal.
pub fn replay(
    launch: &Launch<'_>,
    out: &Path,
    prof_image: &ProfImageExec,
    resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
) -> Result<ExitStatus> {
    let path = launch.executable.canonicalize()?;
    let mut file = File::open(&path)?;
    let start = crate::host::monotonic_ns()?;
    let cpu = process_cpu_ns()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "the profiled program runs in the caller's own session, less the recording names"
    )]
    let mut command = std::process::Command::new(&path);
    command.args(launch.arguments).env_remove("HIRSEL_RECORD");
    for key in ObservationOptions::KEYS {
        command.env_remove(key);
    }
    if let Some(options) = launch.observation {
        command.envs(options.environment(true)?);
    }
    launch.redirect(&mut command)?;
    let mut child = command.spawn()?;
    let pid = child.id();
    let status = child.wait()?;
    if !status.success() {
        return Ok(status);
    }
    let end = crate::host::monotonic_ns()?;
    let profiler_cpu_ns = process_cpu_ns()?.saturating_sub(cpu);
    let mut stage = Stage::new(prof_image, out, pid, &path, &mut file, resolve)?;
    if let Some(options) = launch.observation {
        stage.observations(
            options,
            ObservationImport {
                seed_mappings: options.mem.is_none(),
                runtime_samples: false,
                live: false,
            },
        )?;
    }
    stage.build(
        launch.source_roots,
        Capture {
            mode: "replay",
            cmdline: cmdline(&path, launch.arguments)?,
            start,
            end,
            freq: 0,
            fallback: String::new(),
            kernel_capture: None,
            events: vec![RUNTIME],
            flight: None,
            perf_buffers: None,
            profiler_cpu_ns,
        },
    )?;
    Ok(status)
}

pub(crate) const LIVE_EXACT: &str =
    "a live memory profile is sampled; record a tape and use 'hirsel prof replay --mem=exact'";

pub(crate) fn cmdline(path: &Path, arguments: &[String]) -> Result<String> {
    Ok(serde_json::to_string(
        &std::iter::once(path.to_string_lossy())
            .chain(arguments.iter().map(|arg| arg.as_str().into()))
            .collect::<Vec<_>>(),
    )?)
}

/// The text of a development slab script, which its host installs in
/// anonymous memory and the builder names by the script's symbols.
pub(crate) struct Slab {
    digest: String,
    text_len: u64,
    symbols: Vec<hirsel_mod::slab::Symbol>,
}

/// The slab of a development slab script. None when `script` is not a slab script.
pub(crate) fn slab(script: &Path) -> Result<Option<Slab>> {
    use sha2::{Digest, Sha256};
    let bytes = fs::read(script)?;
    let Some(start) = hirsel_mod::slab::image_start(&bytes) else {
        return Ok(None);
    };
    let image = hirsel_mod::slab::Image::parse(&bytes[start..])?;
    Ok(Some(Slab {
        digest: hirsel_core_ids::hex::encode(&Sha256::digest(&bytes)),
        text_len: image.text.len() as u64,
        symbols: image.symbols,
    }))
}

/// How the runtime's observations join the capture.
pub(crate) struct ObservationImport {
    /// Seed the process's mappings from the ones the runtime wrote.
    pub(crate) seed_mappings: bool,
    /// Import the CPU samples the runtime took of its own threads.
    pub(crate) runtime_samples: bool,
    /// Memory was sampled from a live process rather than replayed.
    pub(crate) live: bool,
}

/// What the host measured, beside the records it staged.
pub(crate) struct Capture {
    pub(crate) mode: &'static str,
    pub(crate) cmdline: String,
    pub(crate) start: u64,
    pub(crate) end: u64,
    pub(crate) freq: u64,
    pub(crate) fallback: String,
    pub(crate) kernel_capture: Option<&'static str>,
    /// The sampling events, the primary first.
    pub(crate) events: Vec<Event>,
    pub(crate) flight: Option<FlightSnapshot>,
    pub(crate) perf_buffers: Option<String>,
    /// CPU time this supervisor spent from the target's start through the
    /// final drain: its perf reads, flight receiver and staging.
    pub(crate) profiler_cpu_ns: u64,
}

/// CPU time consumed so far by every thread of this process.
pub(crate) fn process_cpu_ns() -> io::Result<u64> {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: `now` is a valid timespec for the call to fill.
    if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut now) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(u64::try_from(now.tv_sec).unwrap_or(0) * 1_000_000_000
        + u64::try_from(now.tv_nsec).unwrap_or(0))
}

struct Aux {
    identity: (u32, u32, u64),
    path: String,
    staged: String,
    debug: String,
}

struct Observed {
    tasks: bool,
    import: ObservationImport,
    mem: Option<MemMode>,
}

const PERF_FILE: &str = "perf.bin";

/// A capture's staging directory beside its output: the main image and its
/// debug, every other image a mapping named, the perf records and the
/// runtime's observations, for `prof-image build-capture`.
pub(crate) struct Stage<'a> {
    prof_image: &'a ProfImageExec,
    out: PathBuf,
    scratch: tempfile::TempDir,
    pid: u32,
    lost: u64,
    main_identity: Identity,
    sidecar: bool,
    perf: Option<BufWriter<File>>,
    events: Vec<Event>,
    kernel_samples: bool,
    staged: HashSet<Identity>,
    vdso: bool,
    aux: Vec<Aux>,
    snapshot: Option<(u64, Vec<(u32, String)>, Vec<Mapping>)>,
    slab: Option<Slab>,
    observed: Option<Observed>,
    meta: Vec<(&'static str, String, bool)>,
}

impl<'a> Stage<'a> {
    pub(crate) fn new(
        prof_image: &'a ProfImageExec,
        out: &Path,
        pid: u32,
        path: &Path,
        file: &mut File,
        resolve: impl FnOnce(&Path, &[u8]) -> io::Result<SymbolSource>,
    ) -> Result<Self> {
        let directory = out
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let scratch = tempfile::Builder::new()
            .prefix(".hirsel-prof")
            .tempdir_in(directory)?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        let main_identity = Identity::read(file)?;
        let sidecar = match resolve(path, &bytes)? {
            SymbolSource::DetachedDwarf(debug) => {
                fs::write(scratch.path().join("main.debug"), debug)?;
                true
            }
            _ => false,
        };
        fs::write(scratch.path().join("main.exe"), &bytes)?;
        Ok(Self {
            prof_image,
            out: out.to_owned(),
            scratch,
            pid,
            lost: 0,
            main_identity,
            sidecar,
            perf: None,
            events: Vec::new(),
            kernel_samples: false,
            staged: HashSet::new(),
            vdso: false,
            aux: Vec::new(),
            snapshot: None,
            slab: None,
            observed: None,
            meta: Vec::new(),
        })
    }

    /// The perf records the kernel reported lost, for any process.
    pub(crate) fn lost(&self) -> u64 {
        self.lost
    }

    pub(crate) fn slab(&mut self, slab: Option<Slab>) {
        self.slab = slab;
    }

    /// The sampling events a perf record's sample may name, the primary first.
    pub(crate) fn events(&mut self, events: &[Event]) {
        self.events = events.to_vec();
    }

    /// The threads and mappings of an attached process, as of `at`.
    pub(crate) fn snapshot(
        &mut self,
        at: u64,
        threads: Vec<(u32, String)>,
        mut maps: Vec<Mapping>,
    ) -> Result<()> {
        for map in &mut maps {
            self.stage_mapping(map)?;
        }
        self.snapshot = Some((at, threads, maps));
        Ok(())
    }

    pub(crate) fn record(&mut self, mut record: Record) -> Result<()> {
        if let Kind::Lost(n) = record.kind {
            self.lost = self
                .lost
                .checked_add(n)
                .ok_or("perf loss count exceeds u64")?;
        }
        if record.pid == self.pid {
            match &mut record.kind {
                Kind::Mapping(map) => self.stage_mapping(map)?,
                Kind::Sample(sample) => {
                    self.kernel_samples |= sample.kernel || crate::host::kernel_address(sample.pc)
                }
                _ => {}
            }
        }
        let mut frame = Vec::with_capacity(64);
        push_u64(&mut frame, record.time);
        push_u32(&mut frame, record.pid);
        push_u32(&mut frame, record.tid);
        match record.kind {
            Kind::Sample(sample) => {
                push_u8(&mut frame, 0);
                let event = self
                    .events
                    .iter()
                    .position(|event| event.name == sample.event.name)
                    .ok_or("perf sample from an unopened event")?;
                push_u32(&mut frame, event as u32);
                push_u16(&mut frame, sample.misc);
                frame.extend_from_slice(&sample.raw);
            }
            Kind::Mapping(map) => {
                push_u8(&mut frame, 1);
                push_mapping(&mut frame, &map)?;
            }
            Kind::Comm { name, exec } => {
                push_u8(&mut frame, 2);
                push_str(&mut frame, &name)?;
                push_bool(&mut frame, exec);
            }
            Kind::Fork { parent } => {
                push_u8(&mut frame, 3);
                push_u32(&mut frame, parent);
            }
            Kind::Exit => push_u8(&mut frame, 4),
            Kind::Lost(n) => {
                push_u8(&mut frame, 5);
                push_u64(&mut frame, n);
            }
        }
        let perf = match &mut self.perf {
            Some(perf) => perf,
            None => {
                let mut file =
                    BufWriter::new(File::create_new(self.scratch.path().join(PERF_FILE))?);
                file.write_all(b"HPERF001")?;
                self.perf.insert(file)
            }
        };
        let len = u32::try_from(frame.len()).map_err(|_| "perf record exceeds u32 bytes")?;
        perf.write_all(&len.to_le_bytes())?;
        perf.write_all(&frame)?;
        Ok(())
    }

    /// The runtime's observations, staged with the images their mappings name.
    pub(crate) fn observations(
        &mut self,
        options: ObservationOptions<'_>,
        import: ObservationImport,
    ) -> Result<()> {
        let staged = self.scratch.path().join("observations");
        stage_readonly_file(options.path, &staged)?;
        if options.mem.is_some() {
            use hirsel_core_ids::prof_settings as fields;
            let policy = options.memory;
            self.meta.push((
                fields::MEM_ENTRIES.key,
                policy.mem_entries.to_string(),
                true,
            ));
            if options.mem == Some(MemMode::Sampled) {
                self.meta
                    .push((fields::MEM_RATE.key, policy.mem_rate.to_string(), true));
            }
            if import.live {
                self.meta
                    .push((fields::RSS_MS.key, policy.rss_ms.to_string(), true));
            } else {
                self.meta.push((
                    fields::NEAR_MISSES.key,
                    policy.near_misses.to_string(),
                    true,
                ));
                self.meta
                    .push((fields::THRESHOLD.key, policy.threshold.to_string(), true));
            }
        }
        let replay_memory = options.mem.is_some() && !import.live;
        if import.seed_mappings || replay_memory {
            let text = self.prof_image.output(
                self.scratch.path(),
                &[OsStr::new("obs-mappings"), OsStr::new("observations")],
            )?;
            for mut map in parse_mappings(&text)? {
                self.stage_mapping(&mut map)?;
            }
        }
        self.observed = Some(Observed {
            tasks: options.tasks,
            import,
            mem: options.mem,
        });
        Ok(())
    }

    /// Stages the image `map` names, once per file, and names the file's
    /// identity when the record did not.
    fn stage_mapping(&mut self, map: &mut Mapping) -> Result<()> {
        if map.path == Path::new("[vdso]") {
            if !self.vdso {
                self.vdso = true;
                if let Ok(bytes) = crate::host::vdso(self.pid, map) {
                    let debug = crate::host::mapped_debug(self.pid, &map.path, &bytes);
                    self.push_aux((0, 0, 0), "[vdso]".into(), &bytes, debug)?;
                }
            }
            return Ok(());
        }
        if Identity::mapping(map) == Some(self.main_identity) {
            return Ok(());
        }
        let Ok(mut file) = crate::host::mapped_file(self.pid, map) else {
            return Ok(());
        };
        let Ok(identity) = Identity::read(&file) else {
            return Ok(());
        };
        if Identity::mapping(map).is_none() {
            let (major, minor, inode) = identity.parts();
            map.dev = Some((major, minor));
            map.inode = inode;
        }
        if identity == self.main_identity
            || !file.metadata().is_ok_and(|meta| meta.is_file())
            || !self.staged.insert(identity)
        {
            return Ok(());
        }
        let mut bytes = Vec::new();
        if file.read_to_end(&mut bytes).is_err() {
            return Ok(());
        }
        let embedded = object::File::parse(bytes.as_slice())
            .is_ok_and(|image| object::Object::section_by_name(&image, ".debug_info").is_some());
        let debug = if embedded {
            None
        } else {
            crate::host::mapped_debug(self.pid, &map.path, &bytes)
        };
        self.push_aux(
            identity.parts(),
            map.path.to_string_lossy().into_owned(),
            &bytes,
            debug,
        )
    }

    fn push_aux(
        &mut self,
        identity: (u32, u32, u64),
        path: String,
        bytes: &[u8],
        debug: Option<SymbolSource>,
    ) -> Result<()> {
        let n = self.aux.len();
        let staged = format!("image{n}");
        fs::write(self.scratch.path().join(&staged), bytes)?;
        let debug = match debug {
            Some(SymbolSource::DetachedDwarf(debug)) => {
                let name = format!("image{n}.debug");
                fs::write(self.scratch.path().join(&name), debug)?;
                name
            }
            _ => String::new(),
        };
        self.aux.push(Aux {
            identity,
            path,
            staged,
            debug,
        });
        Ok(())
    }

    fn bundle(&self, capture: &Capture) -> Result<Vec<u8>> {
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(b"HCAPT001");
        push_str(&mut buf, capture.mode)?;
        push_u32(&mut buf, self.pid);
        push_u64(&mut buf, capture.start);
        push_u64(&mut buf, capture.end);
        push_u64(&mut buf, capture.freq);
        let (major, minor, inode) = self.main_identity.parts();
        push_u64(&mut buf, u64::from(major));
        push_u64(&mut buf, u64::from(minor));
        push_u64(&mut buf, inode);
        push_str(&mut buf, crate::host::TARGET)?;
        push_str(&mut buf, crate::host::CLOCK)?;
        push_str(&mut buf, &capture.cmdline)?;
        push_str(&mut buf, "main.exe")?;
        push_str(&mut buf, if self.sidecar { "main.debug" } else { "" })?;
        push_str(&mut buf, &capture.fallback)?;
        push_str(&mut buf, capture.kernel_capture.unwrap_or(""))?;
        push_len(&mut buf, capture.events.len())?;
        for event in &capture.events {
            push_str(&mut buf, event.name)?;
            push_str(&mut buf, event.unit)?;
            push_u64(&mut buf, u64::from(event.precise));
        }
        let kallsyms = if self.kernel_samples
            && let Some(text) = crate::host::kallsyms()
        {
            fs::write(self.scratch.path().join("kallsyms"), text)?;
            "kallsyms"
        } else {
            ""
        };
        push_str(&mut buf, kallsyms)?;
        let observed = self.observed.as_ref();
        push_str(
            &mut buf,
            if observed.is_some() {
                "observations"
            } else {
                ""
            },
        )?;
        push_bool(&mut buf, observed.is_some_and(|o| o.tasks));
        push_bool(&mut buf, observed.is_some_and(|o| o.import.runtime_samples));
        push_bool(&mut buf, observed.is_some_and(|o| o.import.seed_mappings));
        push_str(
            &mut buf,
            observed.and_then(|o| o.mem).map_or("", MemMode::as_str),
        )?;
        push_bool(&mut buf, observed.is_some_and(|o| o.import.live));
        let perf_buffers = capture
            .perf_buffers
            .as_ref()
            .map(|json| ("perf_buffers", json.clone(), false));
        let profiler_cpu = ("profiler_cpu_ns", capture.profiler_cpu_ns.to_string(), true);
        let meta: Vec<_> = self
            .meta
            .iter()
            .cloned()
            .chain(perf_buffers)
            .chain([profiler_cpu])
            .collect();
        push_len(&mut buf, meta.len())?;
        for (key, value, is_u64) in &meta {
            push_str(&mut buf, key)?;
            push_str(&mut buf, value)?;
            push_bool(&mut buf, *is_u64);
        }
        match &self.snapshot {
            Some((at, threads, maps)) => {
                push_u8(&mut buf, 1);
                push_u64(&mut buf, *at);
                push_len(&mut buf, threads.len())?;
                for (tid, name) in threads {
                    push_u32(&mut buf, *tid);
                    push_str(&mut buf, name)?;
                }
                push_len(&mut buf, maps.len())?;
                for map in maps {
                    push_mapping(&mut buf, map)?;
                }
            }
            None => push_u8(&mut buf, 0),
        }
        match &self.slab {
            Some(slab) => {
                push_u8(&mut buf, 1);
                push_str(&mut buf, &slab.digest)?;
                push_u64(&mut buf, slab.text_len);
                // SAFETY: sysconf reads a constant of this host.
                let page =
                    u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).unwrap_or(4096);
                push_u64(&mut buf, page);
                push_len(&mut buf, slab.symbols.len())?;
                for symbol in &slab.symbols {
                    push_u32(&mut buf, symbol.start);
                    push_u32(&mut buf, symbol.len);
                    push_str(&mut buf, &symbol.name)?;
                    push_str(&mut buf, &symbol.definition)?;
                }
            }
            None => push_u8(&mut buf, 0),
        }
        match &capture.flight {
            Some(flight) => {
                push_u8(&mut buf, 1);
                crate::prof_image::push_flight(&mut buf, flight)?;
            }
            None => push_u8(&mut buf, 0),
        }
        push_str(&mut buf, if self.perf.is_some() { PERF_FILE } else { "" })?;
        push_len(&mut buf, self.aux.len())?;
        for aux in &self.aux {
            let (major, minor, inode) = aux.identity;
            push_u64(&mut buf, u64::from(major));
            push_u64(&mut buf, u64::from(minor));
            push_u64(&mut buf, inode);
            push_str(&mut buf, &aux.path)?;
            push_str(&mut buf, &aux.staged)?;
            push_str(&mut buf, &aux.debug)?;
        }
        Ok(buf)
    }

    /// Builds and publishes the profile, then says how many of its sites have
    /// no matching source when any does not.
    pub(crate) fn build(
        mut self,
        roots: &crate::SourceRoots,
        capture: Capture,
    ) -> Result<Option<String>> {
        if let Some(perf) = &mut self.perf {
            perf.flush()?;
        }
        let bundle = self.bundle(&capture)?;
        let dir = self.scratch.path().to_owned();
        fs::write(dir.join("bundle"), &bundle)?;
        let built = self
            .prof_image
            .output(&dir, &[OsStr::new("build-capture"), OsStr::new("bundle")])?;
        let (hprof, requests) = parse_capture_output(&built)?;
        let (manifest, missing) = resolve_sources(roots, &requests);
        let profile = if manifest.is_empty() {
            hprof.to_vec()
        } else {
            let mut encoded = Vec::new();
            encoded.extend_from_slice(b"HSRCIN01");
            push_len(&mut encoded, manifest.len())?;
            for (file, line, text) in &manifest {
                push_str(&mut encoded, file)?;
                push_u32(&mut encoded, *line);
                push_str(&mut encoded, text)?;
            }
            fs::write(dir.join("capture.hprof"), hprof)?;
            fs::write(dir.join("sources"), &encoded)?;
            self.prof_image.output(
                &dir,
                &[
                    OsStr::new("add-sources"),
                    OsStr::new("capture.hprof"),
                    OsStr::new("sources"),
                ],
            )?
        };
        let stage = dir.join("publish.hprof");
        fs::write(&stage, &profile)?;
        hirsel_durable_publish::durable_publish_new(&stage, &self.out)?;
        Ok(missing)
    }
}

fn push_mapping(buf: &mut Vec<u8>, map: &Mapping) -> Result<()> {
    push_u64(buf, map.start);
    push_u64(buf, map.end);
    push_u64(buf, map.offset);
    push_str(buf, &map.path.to_string_lossy())?;
    match map.dev {
        Some((major, minor)) => {
            push_u8(buf, 1);
            push_u32(buf, major);
            push_u32(buf, minor);
        }
        None => push_u8(buf, 0),
    }
    push_u64(buf, map.inode);
    Ok(())
}

/// One source file the profile's frames name: its digest, whether frames
/// disagreed about it, and the lines they name.
struct SourceRequest {
    file: String,
    digest: Option<String>,
    stale: bool,
    lines: Vec<u32>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.0.len() < n {
            return Err("truncated prof-image build-capture output".into());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into()?))
    }

    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into()?))
    }

    fn text(&mut self) -> Result<String> {
        let len = self.u32()? as usize;
        Ok(std::str::from_utf8(self.take(len)?)?.to_owned())
    }
}

fn parse_capture_output(raw: &[u8]) -> Result<(&[u8], Vec<SourceRequest>)> {
    let mut reader = Reader(raw);
    if reader.take(8)? != b"HCAPOUT1" {
        return Err("unexpected prof-image build-capture output".into());
    }
    let len = usize::try_from(reader.u64()?)?;
    let hprof = reader.take(len)?;
    let files = reader.u32()?;
    let mut requests = Vec::new();
    for _ in 0..files {
        let file = reader.text()?;
        let digest = match reader.u8()? {
            0 => None,
            _ => Some(reader.text()?),
        };
        let stale = reader.u8()? != 0;
        let count = reader.u32()?;
        let lines = (0..count).map(|_| reader.u32()).collect::<Result<_>>()?;
        requests.push(SourceRequest {
            file,
            digest,
            stale,
            lines,
        });
    }
    if !reader.0.is_empty() {
        return Err("trailing bytes in prof-image build-capture output".into());
    }
    Ok((hprof, requests))
}

/// The source lines the supervisor can read for the profile's frames, sorted
/// by file and line, and the attach report of the sites it could not.
fn resolve_sources(
    roots: &crate::SourceRoots,
    requests: &[SourceRequest],
) -> (Vec<(String, u32, String)>, Option<String>) {
    let mut manifest = Vec::new();
    let (mut missing, mut stale) = (0, 0);
    for request in requests {
        let tracked = source::split(&request.file).is_some();
        let snapshot = if request.stale {
            Snapshot::Stale
        } else {
            let digest = request
                .digest
                .as_deref()
                .and_then(hirsel_core_ids::hex::decode_lower_32)
                .map(ContentHash);
            roots.snapshot(&request.file, digest)
        };
        for &line in &request.lines {
            let text = match &snapshot {
                Snapshot::Lines(lines) => (line as usize).checked_sub(1).and_then(|i| lines.get(i)),
                _ => None,
            };
            match (text, &snapshot) {
                (Some(text), _) => manifest.push((request.file.clone(), line, text.clone())),
                (None, Snapshot::Stale) if tracked => stale += 1,
                (None, _) if tracked => missing += 1,
                (None, _) => {}
            }
        }
    }
    manifest.sort();
    let total = missing + stale;
    let noun = if total == 1 { "site" } else { "sites" };
    let report = (total != 0).then(|| format!(
        "hirsel prof attach: {total} {noun} without source ({stale} stale). Use --source-root DIR to provide matching sources",
    ));
    (manifest, report)
}

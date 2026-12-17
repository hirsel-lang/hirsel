use crate::SourceRoots;
use crate::capture::{Capture, CaptureOptions, Launch};
use crate::import::Import;
use crate::observation::Observation;
use crate::profile::{ProfileWriter, Result, Timestamp, Unsigned};
use crate::record::CPU_CLOCK;
use std::process::Command;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use crate::host::linux::{launch::SuspendedLaunchedProcess, perf};

pub(crate) struct RollingCpu {
    freq: u64,
    budget: u64,
    bytes: u64,
    pid: u32,
    pin_ns: u64,
    reason: String,
    #[cfg(target_os = "linux")]
    producer: Option<linux::Producer>,
    #[cfg(target_os = "linux")]
    slab: Option<std::rc::Rc<crate::image::Image>>,
}

#[cfg(target_os = "linux")]
pub(crate) enum Child {
    Ordinary(std::process::Child),
    Sampled(SuspendedLaunchedProcess),
}

#[cfg(target_os = "linux")]
impl Child {
    pub(crate) fn try_wait(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        match self {
            Self::Ordinary(child) => child.try_wait(),
            Self::Sampled(child) => child.try_wait(),
        }
    }

    pub(crate) fn id(&self) -> u32 {
        match self {
            Self::Ordinary(child) => child.id(),
            Self::Sampled(child) => child.pid() as u32,
        }
    }
}

impl RollingCpu {
    pub(crate) fn new(options: &CaptureOptions<'_>, budget: u64) -> Result<Self> {
        let freq = options.freq;
        if options.stack_bytes.is_some() && (freq == 0 || !crate::CONFIGURABLE_STACK_BYTES) {
            return Err("host.prof.stack_bytes requires rolling Linux CPU sampling".into());
        }
        let bytes = if freq == 0 { 0 } else { budget / 2 };
        if budget - bytes < 1 << 20 || budget > isize::MAX as u64 {
            return Err("rolling capture requires at least 1048576 runtime bytes after reserving half for CPU sampling".into());
        }
        #[cfg(target_os = "linux")]
        let producer = if freq > 0 {
            perf::validate_settings(freq, options.stack_bytes)?;
            Some(linux::Producer::new(bytes as usize, options.stack_bytes)?)
        } else {
            None
        };
        #[cfg(target_os = "macos")]
        if freq > 1_000_000 {
            return Err("host.prof.cpu_hz must be at most 1000000 on macOS".into());
        }
        Ok(Self {
            freq,
            budget,
            bytes,
            pid: 0,
            pin_ns: 0,
            reason: String::new(),
            #[cfg(target_os = "linux")]
            producer,
            #[cfg(target_os = "linux")]
            slab: None,
        })
    }

    pub(crate) fn runtime_bytes(&self) -> u64 {
        if cfg!(target_os = "linux") {
            self.budget - self.bytes
        } else {
            self.budget
        }
    }

    #[cfg(target_os = "linux")]
    pub(crate) fn spawn(
        &mut self,
        mut command: Command,
        launch: &Launch<'_>,
        start: u64,
    ) -> Result<Child> {
        self.pin_ns = start;
        let child = if let Some(producer) = self.producer.as_mut() {
            if command.get_args().len() > launch.arguments.len() {
                self.slab = crate::capture::slab(launch.executable)?.map(std::rc::Rc::new);
            }
            let mut child = SuspendedLaunchedProcess::fork_command(&command, launch.stdio)?;
            if let Err(error) = producer.arm(child.pid() as u32, self.freq) {
                self.reason = error.to_string();
                self.producer = None;
            }
            child.resume()?;
            Child::Sampled(child)
        } else {
            Child::Ordinary(command.spawn()?)
        };
        self.pid = child.id();
        Ok(child)
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn spawn(
        &mut self,
        mut command: Command,
        _launch: &Launch<'_>,
        start: u64,
    ) -> Result<std::process::Child> {
        self.pin_ns = start;
        if self.freq > 0 {
            command.env("HIRSEL_PROFILE_CPU_HZ", self.freq.to_string());
        }
        let child = command.spawn()?;
        self.pid = child.id();
        Ok(child)
    }

    pub(crate) fn poll(&mut self) {
        #[cfg(target_os = "linux")]
        if let Some(producer) = self.producer.as_mut() {
            producer.poll();
        }
    }

    pub(crate) fn pin(&mut self) {
        if self.freq > 0 {
            self.poll();
            #[cfg(target_os = "linux")]
            if let Some(producer) = self.producer.as_mut() {
                self.reason = producer.pin();
            }
            match crate::host::monotonic_ns() {
                Ok(time) => self.pin_ns = time,
                Err(error) => self.reason = error.to_string(),
            }
        }
    }

    pub(crate) fn store(
        &mut self,
        writer: &ProfileWriter,
        capture: &mut Capture,
        observation: &Observation,
        sources: &SourceRoots,
    ) -> Result<()> {
        let db = writer.connection();
        let mut insert = db.prepare("INSERT INTO run_meta VALUES (?1,?2)")?;
        if self.freq == 0 {
            insert.execute(("cpu_status", "disabled"))?;
            return Ok(());
        }
        let Timestamp(cut) = db.query_row(
            "SELECT value FROM run_meta WHERE key='snapshot_ns'",
            [],
            |row| row.get(0),
        )?;
        let (Unsigned(stored), Unsigned(charged)) = db.query_row(
            "SELECT (SELECT value FROM run_meta WHERE key='recorder_bytes'),value
             FROM run_meta WHERE key='recorder_charged_bytes'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if stored != self.runtime_bytes()
            || charged > stored
            || cut < capture.start
            || cut > self.pin_ns
        {
            return Err("rolling CPU snapshot does not match launch budget or clock".into());
        }
        #[cfg(target_os="linux")]
        db.execute(
            "UPDATE run_meta SET value=value+?1 WHERE key IN ('recorder_bytes','recorder_charged_bytes')",
            [Unsigned(self.bytes)],
        )?;

        let mut import = Import::new(
            db,
            self.pid,
            sources.clone(),
            capture.provenance.main.clone(),
            capture.provenance.identity,
        );
        import.source_remarks()?;
        #[cfg(target_os = "linux")]
        let (evicted, until, enabled) = {
            let _ = observation;
            import.slab = self.slab.clone();
            if let Some(producer) = self.producer.as_mut() {
                let (count, last, lost) = producer.store(&mut import, cut)?;
                insert.execute(("cpu_lifetime_dropped", Unsigned(lost)))?;
                if lost > 0 {
                    if !self.reason.is_empty() {
                        self.reason.push_str(". ");
                    }
                    self.reason.push_str("perf lost mapping or thread records");
                }
                capture.kernel_capture = Some("user_only");
                (count, last, true)
            } else {
                (0, 0, false)
            }
        };
        #[cfg(target_os = "macos")]
        let (evicted, until, enabled) = {
            let enabled = walked(observation, &mut import, capture.start, cut)?;
            if !enabled {
                self.reason = "Darwin CPU sampler unavailable".into();
            }
            let (Unsigned(evicted), Timestamp(until), Unsigned(lost))=db.query_row(
               "SELECT coalesce(sum(count) FILTER (WHERE cause='evicted'),0),coalesce(max(last_ns) FILTER (WHERE cause='evicted'),0),coalesce(sum(count) FILTER (WHERE cause!='evicted'),0) FROM runtime_gap WHERE category='cpu'",
                [], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
            import.samples_lost = lost;
            (evicted, until, enabled)
        };
        import.close(cut)?;
        crate::observation::attribute_host_samples(db)?;
        capture.samples_lost = import.samples_lost;
        capture.fallback = self.reason.clone();
        if enabled {
            capture.freq = self.freq;
            capture.event = CPU_CLOCK;
        }
        let count: i64 = db.query_row("SELECT count(*) FROM cpu_sample", [], |row| row.get(0))?;
        let status = if !enabled {
            "unavailable"
        } else if !self.reason.is_empty() || capture.samples_lost != 0 {
            "partial"
        } else if count == 0 {
            "empty"
        } else {
            "sampled"
        };
        insert.execute(("cpu_status", status))?;
        for (key, value) in [
            ("cpu_requested_hz", self.freq),
            ("cpu_recorder_bytes", self.bytes),
            ("cpu_samples_evicted", evicted),
            ("cpu_samples_dropped", capture.samples_lost),
        ] {
            insert.execute((key, Unsigned(value)))?;
        }
        if until > 0 {
            insert.execute(("cpu_evicted_through_ns", Timestamp(until)))?;
        }
        insert.execute(("cpu_pin_ns", Timestamp(self.pin_ns)))?;
        db.execute_batch("INSERT INTO run_meta SELECT 'cpu_first_ns',min(ts_ns) FROM cpu_sample HAVING count(*)>0;
            INSERT INTO run_meta SELECT 'cpu_last_ns',max(ts_ns) FROM cpu_sample HAVING count(*)>0;")?;
        Ok(())
    }
}

#[cfg(any(test, target_os = "macos"))]
fn walked(
    observation: &Observation,
    import: &mut Import<'_>,
    start: u64,
    cut: u64,
) -> Result<bool> {
    use crate::observation::RecordKind;
    let mut mapped = false;
    observation.for_each_record(|record| {
        match record.kind {
            RecordKind::Mapping(line) => {
                if mapped || !(start..=cut).contains(&record.ts) {
                    return Err("unexpected rolling executable mapping".into());
                }
                let maps = crate::record::parse_mappings(&line)?;
                if maps.len() != 1 {
                    return Err("invalid rolling executable mapping".into());
                }
                import.initialize(Vec::new(), maps, record.ts)?;
                mapped = true;
            }
            RecordKind::CpuSample {
                tid,
                period,
                truncated,
                pcs,
            } => {
                if !mapped || record.ts > cut || period == 0 || tid == 0 || pcs.len() > 256 {
                    return Err("invalid rolling CPU sample".into());
                }
                import.walked(tid, record.ts, period, &pcs, truncated)?;
            }
            _ => {}
        }
        Ok(())
    })?;
    Ok(mapped)
}

#[cfg(test)]
mod tests;

pub(crate) fn validate(db: &rusqlite::Connection) -> Result<()> {
    let valid = db.query_row(include_str!("rolling_cpu/valid.sql"), [], |r| {
        r.get::<_, bool>(0)
    })?;
    if !valid {
        return Err("inconsistent rolling CPU evidence".into());
    }
    Ok(())
}

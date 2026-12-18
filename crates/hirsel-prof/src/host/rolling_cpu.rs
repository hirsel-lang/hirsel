use crate::capture::{CaptureOptions, Launch};
use crate::profile::Result;
use std::process::Command;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use crate::host::linux::{launch::SuspendedLaunchedProcess, perf};
#[cfg(target_os = "linux")]
pub(crate) use linux::RawPerfRecord;

#[cfg(not(target_os = "linux"))]
pub(crate) struct RawPerfRecord {
    pub(crate) time: u64,
    pub(crate) kind: u32,
    pub(crate) misc: u16,
    pub(crate) lifetime: bool,
    pub(crate) payload: Vec<u8>,
}

pub(crate) struct PinnedCpu {
    pub(crate) freq: u64,
    pub(crate) bytes: u64,
    pub(crate) enabled: bool,
    pub(crate) is_linux: bool,
    pub(crate) evicted: u64,
    pub(crate) evicted_through_ns: u64,
    pub(crate) pin_ns: u64,
    pub(crate) fallback_reason: String,
    pub(crate) records: Vec<RawPerfRecord>,
}

pub(crate) struct RollingCpu {
    freq: u64,
    budget: u64,
    bytes: u64,
    pid: u32,
    pin_ns: u64,
    reason: String,
    #[cfg(target_os = "linux")]
    producer: Option<linux::Producer>,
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
            return Err(
                "rolling capture requires at least 1048576 runtime bytes after reserving half for CPU sampling".into(),
            );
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

    pub(crate) fn export_pinned(&mut self) -> PinnedCpu {
        #[cfg(target_os = "linux")]
        let (enabled, evicted, evicted_through_ns, records) = match self.producer.as_mut() {
            Some(producer) => {
                let (ev, through, recs) = producer.export_pinned();
                (true, ev, through, recs)
            }
            None => (false, 0, 0, Vec::new()),
        };
        #[cfg(not(target_os = "linux"))]
        let (enabled, evicted, evicted_through_ns, records) = (false, 0, 0, Vec::new());
        PinnedCpu {
            freq: self.freq,
            bytes: self.bytes,
            enabled,
            is_linux: cfg!(target_os = "linux"),
            evicted,
            evicted_through_ns,
            pin_ns: self.pin_ns,
            fallback_reason: self.reason.clone(),
            records,
        }
    }
}

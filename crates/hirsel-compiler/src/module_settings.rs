//! PACK-3 settings for a host that opens a local module service and loader.
use crate::{Caps, Service};
use hirsel_config_schema::launch as field;
use std::path::PathBuf;

pub const DEFAULT_RETIRED_BYTES: u64 = field::MODULE_RETIRED.default.unwrap();

#[derive(Debug)]
pub struct ModulePolicy {
    caps: Caps,
    workers: usize,
    queue: usize,
    input_allowance: u64,
    retired_code_bytes: u64,
}

impl ModulePolicy {
    pub fn bind(
        caps: Caps,
        workers: u64,
        queue: u64,
        retired_code_bytes: u64,
        memory: u64,
    ) -> Result<Self, String> {
        for (field, value) in [
            (field::MODULE_CPU, caps.cpu_seconds),
            (field::MODULE_WALL, caps.wall_ms),
            (field::MODULE_MEMORY, caps.memory_bytes),
            (field::MODULE_INPUT, caps.input_bytes),
            (field::MODULE_OUTPUT, caps.output_bytes),
            (field::MODULE_DIAGNOSTICS, caps.diagnostics_bytes as u64),
            (field::MODULE_RETIRED, retired_code_bytes),
        ] {
            field.check(value)?;
        }
        if workers == 0 || workers > usize::MAX as u64 {
            return Err("host.compiler.workers must be a positive host count".into());
        }
        if queue > usize::MAX as u64 - workers {
            return Err(
                "host.compiler.queue and host.compiler.workers exceed the host count".into(),
            );
        }
        let retired_funded = memory
            .checked_sub(retired_code_bytes)
            .ok_or("host.compiler.retired_code_bytes exceeds the host allowance")?;
        let reserved = caps
            .memory_bytes
            .checked_add(caps.output_bytes)
            .and_then(|n| n.checked_add(caps.diagnostics_bytes as u64))
            .and_then(|n| n.checked_mul(workers));
        let input_allowance = reserved.and_then(|n| retired_funded.checked_sub(n))
            .filter(|n| *n >= caps.input_bytes)
            .ok_or("host.compiler.workers, memory_bytes, output_bytes, diagnostics_bytes, retired_code_bytes and input_bytes exceed the host allowance")?;
        Ok(Self {
            caps,
            workers: workers as usize,
            queue: queue as usize,
            retired_code_bytes,
            input_allowance,
        })
    }

    pub fn retired_code_bytes(&self) -> u64 {
        self.retired_code_bytes
    }

    pub fn service(&self, worker: PathBuf, scratch: PathBuf) -> Service {
        Service::new(
            worker,
            scratch,
            self.caps,
            self.workers,
            self.queue,
            self.input_allowance,
        )
    }
}

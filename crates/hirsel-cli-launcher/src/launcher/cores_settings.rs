use super::session::{Child, Launch, Mode};
use hirsel_config_schema::host_v1::CoresSettings;
use hirsel_rt_kernel::units::{CorePlan, select_core_plan};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::Path;
use tempfile::NamedTempFile;

pub(super) fn designate(
    command: &mut std::process::Command,
    settings: Option<&Path>,
    cores: Option<u32>,
) {
    if let Some(path) = settings {
        command.env("HIRSEL_CORES_SETTINGS", path);
        command.arg(format!(
            "--hirsel-cores={}",
            cores.expect("leased image grant")
        ));
    }
}

#[derive(Default)]
pub(super) struct Leases {
    slots: Vec<Option<usize>>,
    pool: Vec<usize>,
    spin_us: u32,
    held: BTreeMap<Child, Lease>,
}

struct Lease {
    slots: Vec<usize>,
    settings: Option<NamedTempFile>,
}

impl Leases {
    pub(super) fn new(settings: Option<&CoresSettings>) -> io::Result<Self> {
        let Some(settings) = settings.filter(|s| s.dedicated != 0) else {
            return Ok(Self::default());
        };
        let allowed = hirsel_rt_kernel::host::sys::allowed_cpus();
        let plan = select_core_plan(&allowed, settings.dedicated as usize, 0, None)
            .map_err(io::Error::other)?;
        Ok(Self::from_plan(plan, settings.spin_us))
    }

    fn from_plan(plan: CorePlan, spin_us: u32) -> Self {
        Self {
            slots: plan.dedicated_cpus,
            pool: plan.pool_cpus,
            spin_us,
            held: BTreeMap::new(),
        }
    }

    pub(super) fn reserve(
        &mut self,
        state: &Path,
        launch: &Launch,
        count: u32,
    ) -> io::Result<Option<&Path>> {
        let demand = if let Mode::Serving(_, serve) = &launch.mode {
            let ceiling = launch.core_allowances.as_ref().map_or(0, |c| c.dedicated);
            if count > ceiling || (ceiling != 0 && serve.room.pool().is_some()) {
                return Err(io::Error::other(
                    "Cores requires an approved Process room allowance",
                ));
            }
            ceiling
        } else {
            count
        };
        if demand == 0 {
            return Ok(None);
        }
        let child = launch.child();
        if self.held.contains_key(&child) {
            return Err(io::Error::other("duplicate core lease"));
        }
        let slots: Vec<_> = (0..self.slots.len())
            .filter(|i| !self.held.values().any(|lease| lease.slots.contains(i)))
            .take(demand as usize)
            .collect();
        if slots.len() != demand as usize {
            return Err(io::Error::other(
                "CoreAllowance: not enough free physical cores",
            ));
        }
        let settings = if count == 0 {
            None
        } else {
            Some(self.write_plan(state, &slots[..count as usize])?)
        };
        let lease = self.held.entry(child).or_insert(Lease { slots, settings });
        Ok(lease.settings.as_ref().map(|file| file.path()))
    }

    fn write_plan(&self, state: &Path, slots: &[usize]) -> io::Result<NamedTempFile> {
        let mut settings = NamedTempFile::new_in(state)?;
        writeln!(settings, "{}", self.spin_us)?;
        for &slot in slots {
            match self.slots[slot] {
                Some(cpu) => write!(settings, "{cpu} ")?,
                None => write!(settings, "- ")?,
            }
        }
        writeln!(settings)?;
        for cpu in &self.pool {
            write!(settings, "{cpu} ")?;
        }
        Ok(settings)
    }

    pub(super) fn release(&mut self, child: &Child) {
        if !self.held.is_empty() {
            self.held.remove(child);
        }
    }
}

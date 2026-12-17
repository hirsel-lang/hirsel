use super::{LaunchPlan, SupplyInput};
use hirsel_core_driver::native::recipe_build::dev_config::ClosedPlan;
use hirsel_core_ids::{
    host_op::DIR_READ_ONLY,
    launch::{GrantKind, read_only_dir_path},
};
use hirsel_core_net::LaunchBinding;
use hirsel_rt_host::entry::hirsel_core_entry_grant;
use hirsel_rt_kernel::process::Config;

#[derive(Clone, Copy)]
struct Parameter {
    slot: usize,
    kind: GrantKind,
    ordinal: usize,
}

#[derive(Clone, Copy)]
pub(in super::super) struct Bind {
    generation: u64,
    parameters: [Parameter; 3],
}

impl Bind {
    pub(super) fn check(
        generation: u64,
        plan: &LaunchPlan,
        closed: &ClosedPlan,
        inputs: &[SupplyInput],
    ) -> Option<Self> {
        if generation == 0 || inputs.len() != 3 || closed.needs.len() != 3 {
            return None;
        }
        let resolve = |i: usize| {
            let slot = closed.needs[i].slot as usize;
            let param = plan.parameters.get(slot)?;
            let kind = param.kind();
            let ordinal = plan.parameters[..slot]
                .iter()
                .filter(|p| p.kind() == kind)
                .count();
            if !param.is_granted()
                || inputs[i] != SupplyInput::Grant(kind)
                || param.index != ordinal as u64
            {
                return None;
            }
            if let LaunchBinding::Dir(Some(path)) = &param.binding {
                let web = read_only_dir_path(path)?;
                if web.is_empty() || web.contains('\0') {
                    return None;
                }
            }
            Some(Parameter {
                slot,
                kind,
                ordinal,
            })
        };
        let parameters = [resolve(0)?, resolve(1)?, resolve(2)?];
        let expected = [
            (1, GrantKind::Dir, 1),
            (3, GrantKind::Clock, 0),
            (8, GrantKind::Stderr, 0),
        ];
        (parameters.map(|p| (p.slot, p.kind, p.ordinal)) == expected).then_some(Self {
            generation,
            parameters,
        })
    }

    /// # Safety
    /// The serving execution pins the launch, parameters and capability metadata
    /// for the duration of this take.
    pub(super) unsafe fn words(self, config: &Config) -> Option<[u64; 3]> {
        // SAFETY: all pointers are borrowed from the same resident execution.
        let launch = unsafe { config.launch.as_ref() }?;
        if launch.serving_generation() != self.generation
            || config.grants.is_null()
            || config.capabilities.is_null()
        {
            return None;
        }
        let mut words = [0; 3];
        for (word, parameter) in words.iter_mut().zip(self.parameters) {
            let Parameter {
                slot,
                kind,
                ordinal,
            } = parameter;
            if slot >= config.grants_len {
                return None;
            }
            // SAFETY: slot is in bounds and the metadata is pinned through take.
            let (bound, issued) = unsafe {
                (
                    *config.grants.add(slot),
                    hirsel_core_entry_grant(config, kind as u8, ordinal),
                )
            };
            if issued == 0
                || issued != bound
                || (kind == GrantKind::Dir && issued & DIR_READ_ONLY == 0)
            {
                return None;
            }
            *word = issued;
        }
        Some(words)
    }
}

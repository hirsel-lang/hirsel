//! Execution-owned inputs of an admitted primary.
use super::{ExecutionGrants, ExecutionRefusal, ExecutionScope, GrantKind, StopRequest};
use crate::driver_host::{Admitted, InputClass};
use hirsel_core_layout::driver_abi::inventory::{ExecutionInput, RootAbi, SlotAbi};
use hirsel_core_net::LaunchPlan;
use hirsel_rt_kernel::{entry::Grant, process::Config};
use std::io;

pub struct DriverExecution {
    owner: ExecutionGrants,
    release: crate::driver_host::ReleaseId,
    root: RootAbi,
    words: Vec<(ExecutionInput, u64)>,
}

impl DriverExecution {
    /// Check the selected root against its caller plan before opening any directory.
    pub fn open(
        admitted: &Admitted,
        key: &str,
        plan: &LaunchPlan,
        scope: ExecutionScope,
    ) -> Result<Self, ExecutionRefusal> {
        let refused = || ExecutionRefusal::Startup(io::ErrorKind::PermissionDenied.into());
        let selection = admitted.select(key).map_err(|_| refused())?;
        let root = admitted
            .inventory()
            .launch
            .as_ref()
            .and_then(|launch| launch.roots.iter().find(|r| r.key == key))
            .ok_or_else(refused)?;
        let mut caller = plan.parameters.iter();
        let mut resources = Vec::new();
        for ((slot, class), word) in selection.slots.iter().zip(&root.slots) {
            match (class, word) {
                (InputClass::Core, SlotAbi::Grant { kind, index }) => {
                    let parameter = caller.next().ok_or_else(refused)?;
                    if parameter.name != slot.name
                        || !parameter.is_granted()
                        || parameter.kind() as u8 != *kind
                        || parameter.index != u64::from(*index)
                    {
                        return Err(refused());
                    }
                }
                (InputClass::Provider { .. }, SlotAbi::Provider) => {}
                (InputClass::Execution(input), SlotAbi::Execution(expected))
                    if input == expected =>
                {
                    let kind = match input {
                        ExecutionInput::Stop => GrantKind::Process,
                        ExecutionInput::Diagnostics if scope.stderr.is_some() => GrantKind::Stderr,
                        ExecutionInput::Diagnostics => return Err(refused()),
                    };
                    if plan.has_kind(kind) {
                        return Err(refused());
                    }
                    resources.push((*input, kind));
                }
                _ => return Err(refused()),
            }
        }
        if caller.next().is_some() {
            return Err(refused());
        }
        let mut owner = ExecutionGrants::open(plan, scope)?;
        let process = &mut owner.process;
        // Guest handles index the execution's provider table. Keep the caller's
        // parameter words and directory ordinals intact.
        let mut metadata = std::mem::take(&mut process._metadata).into_vec();
        let mut words = Vec::new();
        for (input, kind) in resources {
            let provider = match input {
                ExecutionInput::Stop => {
                    let stop = (crate::stop_signals::EXECUTION_PROCESS_OPS.install)()
                        .map_err(ExecutionRefusal::Startup)?;
                    process._stop.insert(Box::new(stop)).provider()
                }
                ExecutionInput::Diagnostics => process.config.provider,
            };
            metadata.push(Grant {
                kind: kind as u8,
                provider,
                handle: 0,
                terminal: false,
            });
            words.push((input, metadata.len() as u64));
        }
        process._metadata = metadata.into_boxed_slice();
        process.config.capabilities = process._metadata.as_ptr();
        process.config.capabilities_len = process._metadata.len();
        Ok(Self {
            owner,
            words,
            release: admitted.release_id(),
            root: root.clone(),
        })
    }

    pub fn matches(&self, admitted: &Admitted, root: &RootAbi) -> bool {
        admitted.release_id() == self.release && &self.root == root
    }

    pub fn word(&self, input: ExecutionInput) -> Option<u64> {
        self.words
            .iter()
            .find_map(|&(resource, word)| (input == resource).then_some(word))
    }

    pub fn config(&self) -> Config {
        self.owner.config()
    }

    pub fn stop_request(&self) -> Option<StopRequest> {
        self.owner.stop_request()
    }
}

//! The serving executor selection rule (docs/spec/launch.md "Serving executor").

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ServingExecutor {
    Dedicated(&'static str),
    Packed,
}

/// The selection rule over a release's launch plan. A Program, a grant only a
/// process can hold, and a UDP or Unix-socket grant select a dedicated process. A Place's TCP Listen rule
/// does not: under the launcher the Front session replaces the Runner's own
/// listener.
pub(super) fn serving_executor(place: bool, plan: &hirsel_core_net::LaunchPlan) -> ServingExecutor {
    if !place {
        return ServingExecutor::Dedicated("Program");
    }
    if let Some(kind) = plan.process_parameter() {
        return ServingExecutor::Dedicated(hirsel_core_ids::launch::GRANT_NAMES[kind as usize]);
    }
    if let Some(direction) = plan.process_socket() {
        return ServingExecutor::Dedicated(direction);
    }
    if !hirsel_core_layout::Target::from_triple(&plan.target).is_some_and(|target| {
        target
            .admits(hirsel_core_layout::OutputKind::Module)
            .is_ok()
    }) {
        return ServingExecutor::Dedicated("target without module support");
    }
    ServingExecutor::Packed
}

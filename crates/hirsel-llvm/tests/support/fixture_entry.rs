use hirsel_core_ir::{Callee, Module, RtOp};

pub(super) fn uses(module: &Module, operation: impl Fn(&RtOp) -> bool) -> bool {
    module
        .functions
        .iter()
        .filter_map(|f| f.body.as_ref())
        .flat_map(|body| &body.calls)
        .any(|call| matches!(&call.callee, Callee::Runtime(op) if operation(op)))
}

pub(super) fn is_scheduled(module: &Module) -> bool {
    uses(module, |op| {
        matches!(
            op,
            RtOp::Spawn { .. }
                | RtOp::SpawnUnit { .. }
                | RtOp::SpawnUnitOn { .. }
                | RtOp::Join { .. }
                | RtOp::Cancel
                | RtOp::ChannelNew { .. }
                | RtOp::ChannelSender
                | RtOp::Send { .. }
                | RtOp::TrySend { .. }
                | RtOp::Receive { .. }
        )
    })
}

/// Match the native launcher's entry selection for a module that spawns units;
/// `start` is C that runs first, with `argc` and `argv` in scope.
pub(super) fn main(module: &Module, start: &str) -> String {
    let main = format!("int main(int argc, char **argv) {{ (void)argc; (void)argv; {start}");
    if uses(module, |op| {
        matches!(op, RtOp::SpawnUnit { .. } | RtOp::SpawnUnitOn { .. })
    }) {
        format!(
            "extern int hirsel_core_test_launch_units(int (*)(void));\n{main}return hirsel_core_test_launch_units(run_cases); }}\n"
        )
    } else {
        format!("{main}return run_cases(); }}\n")
    }
}

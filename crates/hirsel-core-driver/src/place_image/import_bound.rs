//! An offline plan needs a sufficient condition for PACK-7, never a reason
//! to refuse. Bound imports by the whole serving mask. Account for each row
//! outside that mask, including dependencies of precompiled library objects.
//! An unknown forbidden row, or even a dead use, requires the real linker.
use super::*;
use hirsel_core_ir::{Callee, RtOp};
use hirsel_core_layout::{ObjectFormat, Target};
use hirsel_mod::Mask;

fn allowed(name: &[u8]) -> bool {
    std::str::from_utf8(name)
        .ok()
        .and_then(hirsel_mod::row)
        .is_none_or(|row| Mask::PROVIDER.admits_row(row, true))
}

// LLVM may synthesize libcalls. All denied names are Hirsel-specific and
// require one of the explicit lowering operations below. Check this inventory
// against the running compiler's ABI, including changes to existing classes.
fn known_exclusions() -> bool {
    hirsel_mod::ROWS
        .iter()
        .enumerate()
        .all(|(i, &(symbol, _))| {
            Mask::PROVIDER.admits_row(i as u32, true)
                || matches!(
                    symbol,
                    "hirsel_core_launch_word"
                        | "hirsel_core_launch_target"
                        | "hirsel_core_describe_emit"
                        | "hirsel_core_ingress_right"
                        | "hirsel_core_exec_narrow"
                        | "hirsel_core_exec_resize"
                        | "hirsel_core_exec_signal"
                        | "hirsel_core_exec_spawn"
                        | "hirsel_core_exec_wait"
                        | "hirsel_core_foreign_cleanup"
                        | "hirsel_core_law_observe"
                        | "hirsel_core_law_reach"
                        | "hirsel_core_law_reach_loop"
                        | "hirsel_core_law_witness"
                        | "hirsel_core_test_db_teardown"
                        | "hirsel_core_test_drop_trace"
                        | "hirsel_core_test_inline_admission"
                        | "hirsel_core_test_probe_admission"
                )
        })
}

fn safe_module(module: &Module) -> bool {
    // Cleanup can synthesize a call from a resource's nested field, even
    // when the body has no calls. Check every row before type interning.
    !module.law_observation
        && module.law_reach.is_none()
        && !module.store_teardown
        && !module
            .types
            .iter()
            .any(|row| hirsel_core_layout::foreign_kind(row).is_some())
        && module
            .functions
            .iter()
            .filter_map(|f| f.body.as_ref())
            .flat_map(|body| &body.calls)
            .all(|call| match call.callee {
                Callee::Runtime(
                    RtOp::LaunchWord
                    | RtOp::LaunchTarget { .. }
                    | RtOp::DescribeEmit
                    | RtOp::IngressRight,
                ) => false,
                Callee::Runtime(RtOp::Host(op)) => op
                    .adapter_symbol()
                    .is_none_or(|symbol| allowed(symbol.name().as_bytes())),
                _ => true,
            })
}

pub(super) fn proved(
    units: &BTreeMap<Identity, Unit>,
    std: &crate::native::std_release::StdSide,
    options: &NativeOptions,
    store: &Store,
    wrapper: &module_link::LinkMember,
) -> bool {
    let target = Target::from_triple(&options.target).expect("checked Place target");
    let bytes = wrapper.raw_bytes();
    let proved = matches!(
        prove(units, std, options, store, bytes.as_ref().as_ref(), target),
        Ok(true)
    );
    crate::meter::trace::count(
        if proved {
            "offline PACK-7 proofs"
        } else {
            "exact template preflights"
        },
        1,
    );
    proved
}

fn prove(
    units: &BTreeMap<Identity, Unit>,
    std: &crate::native::std_release::StdSide,
    options: &NativeOptions,
    store: &Store,
    wrapper: &[u8],
    target: Target,
) -> Result<bool, NativeStop> {
    let _phase = crate::meter::trace::span("Place offline import bound");
    match target.object_format() {
        ObjectFormat::Elf => {}
        ObjectFormat::MachO => return Ok(false),
    }
    if !known_exclusions()
        || options.recording
        || options.store_teardown
        || options.capture
        || options.law_timing
        || options.coverage.is_some()
        || options.test_sweep.is_some()
        || !options.foreign_grants.is_empty()
    {
        return Ok(false);
    }
    // The same projection and predicates as assembly, including Install,
    // Prepare, preflight, adapters and every transitive callee. Callable
    // variants copy calls. Returnable and step helpers only add serving rows.
    // Scan before removing installed units. A whole-program link can inline
    // their bodies, and a partition can inline its own projected imports.
    // Packed links are open, so they never select step-free std variants.
    let mut ordered: Vec<_> = units.values().collect();
    ordered.sort_by_key(|unit| unit.pack());
    let mut roots = BTreeSet::new();
    for unit in ordered {
        let module = unit.unbound();
        if !safe_module(&module) {
            return Ok(false);
        }
        for function in &module.functions {
            if function.body.is_none() {
                roots.insert(module.identity(function.instance));
            }
        }
    }
    // Entry glue is actual machine code. Revision and site carriers are
    // data only. Include the baseline support object and every possible
    // library root, even when the optimizer would drop its caller.
    let undefined =
        |bytes: &[u8]| hirsel_llvm_lazy::core::undefined_symbols(bytes).map_err(NativeStop::Module);
    let mut names = undefined(wrapper)?;
    if let Some(bytes) = baseline_fma(target) {
        names.extend(undefined(bytes)?);
    }
    if !names.iter().all(|name| allowed(name)) {
        return Ok(false);
    }
    roots.extend(units.keys().cloned());
    names.extend(roots.iter().map(|id| id.symbol().into_bytes()));
    let spool = crate::native::object_product::Spool::new(store);
    let objects = std.objects_for(options, (store, &spool), |_| Ok(names))?;
    for object in objects {
        let bytes = object.link_bytes()?.expect("a verified release object");
        if !undefined(bytes.as_ref())?.iter().all(|name| allowed(name)) {
            return Ok(false);
        }
    }
    Ok(true)
}

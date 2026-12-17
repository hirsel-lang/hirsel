//! LLVM inlining policy for CoreIR definitions and direct callback calls.

use super::{empty, expose, steps};
use hirsel_core_ir::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Inline {
    #[default]
    Default,
    Always,
    Never,
    /// The release bridge resolves the goal and counts repeated calls
    /// after Core lowering. Tiny leaves bypass this duplication limit.
    NeverForSize,
}

#[derive(Clone)]
struct CallbackRole {
    caller: bool,
    output_loop: bool,
}

/// Inline eligible output loops at calls from small closure-specialized bodies.
#[derive(Clone)]
pub(super) struct CallbackSites(Vec<CallbackRole>);

impl CallbackSites {
    #[cfg(hirsel_lazy_core)]
    pub(super) fn roles(&self) -> impl Iterator<Item = (bool, bool)> + '_ {
        self.0.iter().map(|role| (role.caller, role.output_loop))
    }

    #[cfg(hirsel_lazy_core)]
    pub(super) fn project(&self, functions: &[FuncId]) -> Self {
        Self(
            functions
                .iter()
                .map(|f| self.0[f.index()].clone())
                .collect(),
        )
    }

    pub(super) fn new(module: &Module) -> Self {
        Self(
            module
                .functions
                .iter()
                .enumerate()
                .map(|(i, f)| {
                    let sig = &module.signatures[f.signature.index()];
                    let caller = f.body.as_ref().is_some_and(|body| body.insts.len() <= 192)
                        && specialized(module, FuncId(i as u32));
                    let output_loop = !f.cold
                        && sig.dest.is_some()
                        && sig
                            .params
                            .iter()
                            .any(|p| matches!(p, Param::Own(_) | Param::Borrow { .. }))
                        && sig.params.iter().any(|p| {
                            matches!(
                                p,
                                Param::Address {
                                    place: PlaceTy::Value(Ty::Scalar(_)),
                                    loan: Loan::Mut,
                                }
                            )
                        })
                        && f.body.as_ref().is_some_and(|body| {
                            (257..=1024).contains(&body.insts.len()) && !empty::loop_free(body)
                        });
                    CallbackRole {
                        caller,
                        output_loop,
                    }
                })
                .collect(),
        )
    }

    pub(super) fn should_inline(&self, caller: FuncId, callee: FuncId) -> bool {
        self.0[caller.index()].caller && self.0[callee.index()].output_loop
    }
}

/// The most Core instructions of an always-inline body that a partitioned
/// release unit still inlines. The bounded partition release pipeline runs the
/// full function-level release passes without the cost-based CGSCC inliner and
/// keeps other call boundaries within its memory budget; a larger always-inline
/// body stays out of line there.
#[cfg(hirsel_lazy_core)]
pub(super) const PARTITION_ALWAYS_LIMIT: usize = 96;

fn specialized(module: &Module, function: FuncId) -> bool {
    module.code_variants.contains_key(&function)
}

pub(super) fn definitions(
    module: &Module,
    recipes: &[hirsel_core_layout::RecipeRow],
    batch_steps: bool,
) -> Vec<Option<Inline>> {
    let called_in_loop = empty::called_in_loop(module);
    let mut inline = vec![None; module.functions.len()];
    let mut pending = Vec::new();
    for (i, function) in module.functions.iter().enumerate() {
        let Some(body) = &function.body else { continue };
        // FAIL-17: inlining must not merge checked frames past the reservation.
        if function.cold
            || (body
                .insts
                .iter()
                .any(|i| matches!(i, Inst::StackCheck { .. }))
                && hirsel_core_ir::native_frame_bytes(body, &module.types, recipes)
                    > hirsel_core_ir::STACK_LEAF_SLOT_BYTES)
        {
            inline[i] = Some(Inline::Never);
            continue;
        }
        let decision = definition(
            module,
            FuncId(i as u32),
            body,
            batch_steps,
            called_in_loop[i],
        );
        if decision.is_none() {
            pending.push((i, body));
        }
        inline[i] = decision;
    }
    // Only an already admitted callee can unlock its callers. A cycle cannot seed itself.
    loop {
        let before = pending.len();
        pending.retain(|&(i, body)| {
            if steps::heavy(body, &inline) {
                return true;
            }
            inline[i] = Some(Inline::Always);
            false
        });
        if pending.len() == before {
            for (i, body) in pending {
                // A scalar loop call can still spend the bounded post-O3 loop
                // budget when the cost of the refill edges rules out exposure.
                let sig = &module.signatures[module.functions[i].signature.index()];
                let scalar_loop_call = called_in_loop[i]
                    && body.insts.len() <= 256
                    && sig.dest.is_none()
                    && matches!(
                        sig.results.as_slice(),
                        [hirsel_core_ir::Result_::Value(Ty::Scalar(_))]
                    )
                    && sig
                        .params
                        .iter()
                        .all(|p| matches!(p, Param::Value(Ty::Scalar(_))))
                    && empty::loop_free(body);
                inline[i] = Some(
                    if expose::price(body) <= expose::EXPOSE_BUDGET || scalar_loop_call {
                        Inline::NeverForSize
                    } else {
                        Inline::Never
                    },
                );
            }
            return inline;
        }
    }
}

// Defer metered candidates until the callees' inline decisions are known.
fn definition(
    module: &Module,
    id: FuncId,
    body: &Body,
    batch_steps: bool,
    called_in_loop: bool,
) -> Option<Inline> {
    let function = &module.functions[id.index()];
    let sig = &module.signatures[function.signature.index()];
    let name = module.instances[function.instance.index()]
        .definition
        .to_string();
    Some(match name.as_str() {
        "core@1/string/push_char" => Inline::Always,
        "core@1/map/placement" | "core@1/map/probe" => Inline::Always,
        "std@1/codec/need"
        | "std@1/codec/put_byte"
        | "std@1/codec/put_unit"
        | "std@1/codec/put_bool"
        | "std@1/codec/put_u8"
        | "std@1/codec/put_u16"
        | "std@1/codec/put_u32"
        | "std@1/codec/put_u64"
        | "std@1/codec/put_i8"
        | "std@1/codec/put_i16"
        | "std@1/codec/put_i32"
        | "std@1/codec/put_i64"
        | "std@1/codec/take_unit"
        | "std@1/codec/take_bool"
        | "std@1/codec/take_u8"
        | "std@1/codec/take_u16"
        | "std@1/codec/take_u32"
        | "std@1/codec/take_u64"
        | "std@1/codec/take_i8"
        | "std@1/codec/take_i16"
        | "std@1/codec/take_i32"
        | "std@1/codec/take_i64"
        | "std@1/codec/take_tag"
        | "std@1/codec/emit_with"
        | "std@1/codec/take_with"
        | "std@1/codec/take_payload"
        | "std@1/codec/encode_octets" => Inline::Always,
        "std@1/float/shortest64" | "std@1/float/push_fixed64" => Inline::Always,
        _ if steps::many_checks(body) => return None,
        "core@1/list/median3_rec" => Inline::Default,
        // Small mutable loops, and larger ones a caller runs in a loop, carry their scopes in.
        _ if batch_steps
            && (body.insts.len() <= 256 || (body.insts.len() <= 4096 && called_in_loop))
            && sig.params.iter().any(|p| {
                matches!(p, Param::Address { place, loan: Loan::Mut }
                    if matches!(place, PlaceTy::Value(Ty::Scalar(_)))
                        || matches!(place, PlaceTy::Declared(t) if hirsel_core_ir::roles::carrier(module, *t)))
            })
            && !empty::loop_free(body) =>
        {
            Inline::Always
        }
        _ if batch_steps
            && called_in_loop
            && body.insts.len() <= 96
            && matches!(
                sig.results.as_slice(),
                [hirsel_core_ir::Result_::Value(Ty::Scalar(
                    Scalar::Bool
                        | Scalar::U8
                        | Scalar::I8
                        | Scalar::U16
                        | Scalar::I16
                        | Scalar::U32
                        | Scalar::I32
                        | Scalar::U64
                        | Scalar::I64
                ))]
            )
            && sig.params.iter().any(|p| matches!(p, Param::Address { loan: Loan::View, .. }))
            && empty::loop_free(body) =>
        {
            Inline::Always
        }
        _ if (specialized(module, id) || body.calls.len() <= 1)
            && empty::loop_free(body) =>
        {
            Inline::Always
        }
        _ => Inline::Default,
    })
}

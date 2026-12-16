use crate::*;
use hirsel_core_ids::ContentHash;
use std::collections::{BTreeMap, BTreeSet};

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq)]
pub struct Summary {
    pub launches: bool,
}

pub fn convention(
    module: &Module,
    signature: SigId,
    closures: &mut BTreeMap<TypeId, ContentHash>,
) -> ContentHash {
    let s = &module.signatures[signature.index()];
    let mut name = |t: TypeId| {
        *closures
            .entry(t)
            .or_insert_with(|| module.abi_closure_hash(t))
    };
    let fmt_ty = |t: Ty| match t {
        Ty::Ptr(_) => "ptr".to_owned(),
        other => format!("{other:?}"),
    };
    let mut text = String::new();
    if let Some(d) = s.dest {
        text += &format!("d{:?};", name(d));
    }
    for p in &s.params {
        match *p {
            Param::Value(t) => text += &format!("v{};", fmt_ty(t)),
            Param::Address { place, loan } => {
                let place = match place {
                    PlaceTy::Value(t) => fmt_ty(t),
                    PlaceTy::Declared(t) => format!("{:?}", name(t)),
                };
                text += &format!("a{loan:?}{place};");
            }
            Param::Own(_) => text += "o;",
            Param::Borrow { loan, .. } => text += &format!("b{loan:?};"),
        }
    }
    text.push('r');
    for &r in &s.results {
        text += &match r {
            Result_::Value(t) => format!("{};", fmt_ty(t)),
            Result_::Own(_) => "o;".into(),
            Result_::Borrow(_) => "b;".into(),
        };
    }
    ContentHash::of_parts("hirsel.step-convention.v1", [text.as_bytes()])
}

pub fn self_contained(module: &Module) -> bool {
    self_contained_over(module, &BTreeMap::new())
}

pub fn self_contained_over(module: &Module, external: &BTreeMap<ContentHash, Summary>) -> bool {
    let defined = |f: FuncId| {
        module.functions[f.index()].body.is_some()
            || external.contains_key(&module.code_identity(f))
    };
    module
        .types
        .iter()
        .filter_map(|shape| shape.finalizer)
        .all(|f| defined(FuncId(f.0)))
        && module
            .functions
            .iter()
            .filter_map(|f| f.body.as_ref())
            .all(|body| {
                body.insts.iter().all(|inst| match *inst {
                    Inst::FunctionRef { function, .. } | Inst::DescriptorRef { function, .. } => {
                        defined(function)
                    }
                    Inst::Call { call } => match body.calls[call.index()].callee {
                        Callee::Direct(function) => defined(function),
                        Callee::Indirect(_)
                        | Callee::PackExport(_)
                        | Callee::Closure(_)
                        | Callee::Runtime(_) => true,
                    },
                    _ => true,
                })
            })
}

pub fn library_summaries(module: &Module, roots: &[FuncId]) -> Vec<Summary> {
    let reach = |own: &dyn Fn(&Body) -> u64| {
        let n = module.functions.len();
        let mut bits: Vec<u64> = module
            .functions
            .iter()
            .map(|f| f.body.as_ref().map_or(u64::MAX, own))
            .collect();
        loop {
            let mut changed = false;
            for f in 0..n {
                let Some(body) = &module.functions[f].body else {
                    continue;
                };
                let mut reached = bits[f];
                for inst in &body.insts {
                    match *inst {
                        Inst::Call { call } => {
                            if let Callee::Direct(g) = body.calls[call.index()].callee {
                                reached |= bits[g.index()];
                            }
                        }
                        Inst::FunctionRef { function, .. }
                        | Inst::DescriptorRef { function, .. } => reached |= bits[function.index()],
                        _ => {}
                    }
                }
                if reached != bits[f] {
                    bits[f] = reached;
                    changed = true;
                }
            }
            if !changed {
                return bits;
            }
        }
    };
    let launches = reach(&|b| u64::from(reads_launch_digest(b)));
    roots
        .iter()
        .map(|&f| Summary {
            launches: launches[f.index()] != 0,
        })
        .collect()
}

const LAUNCH_DIGEST_LEN_FIELD: u64 = 1;
const LAUNCH_DIGEST_BYTE_FIELD: u64 = 2;

pub fn reads_launch_digest(body: &Body) -> bool {
    let mut consts: Option<BTreeMap<ValueId, u64>> = None;
    body.calls.iter().any(|call| match call.callee {
        Callee::Runtime(RtOp::PrepareFields { .. } | RtOp::ServingFields { .. }) => true,
        Callee::Runtime(RtOp::LaunchWord) => {
            let Some(Arg::Value(field)) = call
                .args
                .get(&body.pools.args)
                .and_then(|args| args.first())
            else {
                return true;
            };
            let consts = consts.get_or_insert_with(|| {
                body.insts
                    .iter()
                    .filter_map(|inst| match *inst {
                        Inst::Const { result, bits } => Some((result, bits)),
                        _ => None,
                    })
                    .collect()
            });
            match consts.get(field) {
                Some(&bits) => bits == LAUNCH_DIGEST_LEN_FIELD || bits == LAUNCH_DIGEST_BYTE_FIELD,
                None => true,
            }
        }
        _ => false,
    })
}

pub fn uses_launch_digest(
    module: &Module,
    roots: &[FuncId],
    external: &BTreeMap<ContentHash, Summary>,
) -> bool {
    let n = module.functions.len();
    let mut visited = vec![false; n];
    let mut pending: Vec<usize> = roots.iter().map(|f| f.index()).collect();
    pending.extend(
        module
            .types
            .iter()
            .filter_map(|shape| shape.finalizer)
            .map(|f| f.0 as usize),
    );
    pending.extend(
        module
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.pack_export)
            .map(|(i, _)| i),
    );
    while let Some(f) = pending.pop() {
        if f >= n || std::mem::replace(&mut visited[f], true) {
            continue;
        }
        let id = FuncId(f as u32);
        let Some(body) = &module.functions[f].body else {
            let summary = external.get(&module.code_identity(id));
            if summary.is_none_or(|s| s.launches) {
                return true;
            }
            continue;
        };
        if reads_launch_digest(body) {
            return true;
        }
        for inst in &body.insts {
            match *inst {
                Inst::FunctionRef { function, .. } | Inst::DescriptorRef { function, .. } => {
                    pending.push(function.index());
                }
                Inst::Call { call } => {
                    if let Callee::Direct(g) = body.calls[call.index()].callee {
                        pending.push(g.index());
                    }
                }
                _ => {}
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "step_contexts/tests.rs"]
mod tests;

//! Single-entry work windows for the closed, unscheduled component. Only
//! straight-line scalar code and fixed-cost private calls can run on credit.
//! Bounds, arithmetic and stack guards stay in place. A failing callee pays
//! its own prefix, so its caller includes it only after a successful return.
use super::*;
use cranelift_frontend::Variable;
use cranelift_module::FuncId as Native;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
struct Row {
    prefix: i64,
    callee: Option<usize>,
    start: Option<i64>,
    last: bool,
}

pub(in crate::core) type Setup<'a> = (Plan, &'a BTreeMap<usize, Native>);

#[derive(Default)]
pub(in crate::core) struct Plan {
    rows: BTreeMap<usize, Row>,
    deferred: bool,
}

struct Trace {
    rows: Vec<(usize, Row)>,
    cost: i64,
}

// Any other successor could observe work, run cleanup, or change the cost.
fn continuation(body: &Body, block: usize) -> Option<usize> {
    let target = |e: EdgeId| body.edges[e.index()].target.index();
    let stops = |b: usize| {
        matches!(body.terminators[b], Terminator::Raise { cleanup: None, .. })
            && body.blocks[b].insts.len == 0
    };
    match body.terminators[block] {
        Terminator::Jump(e) => Some(target(e)),
        Terminator::Branch { yes, no, .. } if stops(target(no)) => Some(target(yes)),
        Terminator::Branch { yes, no, .. } if stops(target(yes)) => Some(target(no)),
        _ => None,
    }
}

fn trace(
    body: &Body,
    mut block: usize,
    incoming: &[usize],
    fixed: &BTreeMap<usize, Trace>,
) -> Option<Trace> {
    let helper = incoming.is_empty();
    let mut rows = Vec::new();
    let mut cost = 0i64;
    for _ in 0..body.blocks.len() {
        let range = body.blocks[block].insts;
        for (i, inst) in range.get(&body.insts)?.iter().enumerate() {
            if inst.fail(body).is_some() {
                return None;
            }
            let callee = match *inst {
                Inst::Const { .. }
                | Inst::LayoutConst { .. }
                | Inst::BuiltinUse { .. }
                | Inst::Unary { .. }
                | Inst::Binary { .. }
                | Inst::Compare { .. }
                | Inst::IntArith { .. }
                | Inst::Convert { .. }
                | Inst::Read { .. }
                | Inst::Address { .. }
                | Inst::Pointer { .. }
                | Inst::Store { .. }
                | Inst::StorageLive { .. }
                | Inst::StorageDead { .. }
                | Inst::LoopIteration
                | Inst::StackCheck { .. } => continue,
                Inst::Step { .. } => None,
                Inst::Call { call } => {
                    let site = &body.calls[call.index()];
                    let Callee::Direct(f) = site.callee else {
                        return None;
                    };
                    // Both arms of a checked call must rejoin without SSA results.
                    if !helper && (site.results.len != 0 || rows.is_empty()) {
                        return None;
                    }
                    Some(f.index())
                }
                _ => return None,
            };
            cost = cost.checked_add(match callee {
                Some(id) => fixed.get(&id)?.cost,
                None => 1,
            })?;
            rows.push((
                range.start as usize + i,
                Row {
                    prefix: cost,
                    callee,
                    start: None,
                    last: false,
                },
            ));
        }
        if helper && matches!(body.terminators[block], Terminator::Return(_)) {
            return Some(Trace { rows, cost });
        }
        let next = continuation(body, block)?;
        if !helper && incoming[next] != 1 {
            // End at a join, before the next iteration or any other observer.
            if !rows.iter().any(|(_, r)| r.callee.is_some()) || rows.last()?.1.callee.is_some() {
                return None;
            }
            rows.first_mut()?.1.start = Some(cost);
            rows.last_mut()?.1.last = true;
            return Some(Trace { rows, cost });
        }
        block = next;
    }
    None
}

fn loop_plan(body: &Body, fixed: &BTreeMap<usize, Trace>) -> Plan {
    let mut plan = Plan::default();
    let mut incoming = vec![0; body.blocks.len()];
    incoming[0] = 1;
    for target in body.insts.iter().filter_map(|inst| inst.fail(body)) {
        incoming[target.index()] += 1;
    }
    for b in 0..body.blocks.len() {
        for s in c::liveness::successors(body, b) {
            incoming[s] += 1;
        }
    }
    for term in &body.terminators {
        let Terminator::Branch { yes, no, .. } = *term else {
            continue;
        };
        for edge in [yes, no] {
            let b = body.edges[edge.index()].target.index();
            if incoming[b] != 1
                || !body.blocks[b]
                    .insts
                    .get(&body.insts)
                    .unwrap()
                    .iter()
                    .any(|r| matches!(r, Inst::Step { .. }))
            {
                continue;
            }
            let Some(t) = trace(body, b, &incoming, fixed) else {
                continue;
            };
            if t.rows.iter().any(|(idx, _)| plan.rows.contains_key(idx)) {
                continue;
            }
            plan.rows.extend(t.rows);
        }
    }
    plan
}

#[derive(Default)]
pub(in crate::core) struct Windows {
    loops: BTreeMap<usize, Plan>,
    helpers: BTreeMap<usize, Plan>,
    ids: BTreeMap<usize, Native>,
}

impl Windows {
    pub(in crate::core) fn new(object: &mut ObjectModule, tables: &Tables<'_>) -> Result<Self> {
        let mut out = Self::default();
        let input = tables.input;
        if !tables.release_zstd
            || input.coverage.is_some()
            || input.law_observation
            || input.law_reach.is_some()
        {
            return Ok(out);
        }
        let mut leaves = Vec::new();
        let mut loops = Vec::new();
        for (i, f) in input.functions.iter().enumerate() {
            let Some(body) = &f.body else { continue };
            if cfg::acyclic(body) {
                if tables.private[i].is_some()
                    && !f.pack_export
                    && input.signatures[f.signature.index()].dest.is_none()
                {
                    leaves.push((i, body));
                }
            } else {
                loops.push((i, body));
            }
        }
        // Resolve bottom up. Recursion never obtains a fixed summary.
        let mut fixed = BTreeMap::new();
        loop {
            let before = fixed.len();
            leaves.retain(|&(i, body)| {
                let Some(t) = trace(body, 0, &[], &fixed) else {
                    return true;
                };
                fixed.insert(i, t);
                false
            });
            if fixed.len() == before {
                break;
            }
        }
        let mut needed = Vec::new();
        for (i, body) in loops {
            let plan = loop_plan(body, &fixed);
            if !plan.rows.is_empty() {
                needed.extend(plan.rows.values().filter_map(|r| r.callee));
                out.loops.insert(i, plan);
            }
        }
        while let Some(i) = needed.pop() {
            let Some(t) = fixed.remove(&i) else { continue };
            let sig = &tables.private[i].as_ref().unwrap().0;
            let id = object
                .declare_anonymous_function(&sig.clif)
                .map_err(error)?;
            out.ids.insert(i, id);
            needed.extend(t.rows.iter().filter_map(|(_, r)| r.callee));
            out.helpers.insert(
                i,
                Plan {
                    rows: t.rows.into_iter().collect(),
                    deferred: true,
                },
            );
        }
        Ok(out)
    }

    pub(in crate::core) fn take(&mut self, index: usize) -> Option<Setup<'_>> {
        Some((self.loops.remove(&index)?, &self.ids))
    }

    pub(in crate::core) fn emit(
        self,
        object: &mut ObjectModule,
        tables: &Tables<'_>,
        scratch: &mut Compilation,
        observer: &impl profile::Observer,
        symbols: &[String],
    ) -> Result<()> {
        for (i, plan) in self.helpers {
            let sig = &tables.private[i].as_ref().unwrap().0;
            let context = &mut scratch.codegen;
            object.clear_context(context);
            context.func.signature = sig.clif.clone();
            let builder = FunctionBuilder::new(&mut context.func, &mut scratch.frontend);
            function::emit(
                object,
                builder,
                FuncId(i as u32),
                sig,
                tables,
                None,
                c::byte_scopes::NativeRows::empty(),
                Some((plan, &self.ids)),
            )?;
            frame_only(&context.func, &symbols[i])?;
            tables.define(observer, object, self.ids[&i], context)?;
        }
        Ok(())
    }
}

pub(in crate::core) struct Window {
    // At a checked join zero stays zero throughout the miss arm. A hit
    // starts with a Step, so a nonzero prefix also identifies the fast arm.
    rows: BTreeMap<usize, (Row, Option<Native>)>,
    deferred: bool,
    pending: Variable,
}

impl Plan {
    pub(in crate::core) fn begin(
        self,
        b: &mut FunctionBuilder<'_>,
        ids: &BTreeMap<usize, Native>,
    ) -> Window {
        let pending = b.declare_var(types::I64);
        let zero = b.ins().iconst(types::I64, 0);
        b.def_var(pending, zero);
        let rows = self
            .rows
            .into_iter()
            .map(|(i, r)| (i, (r, r.callee.map(|c| ids[&c]))))
            .collect();
        Window {
            rows,
            deferred: self.deferred,
            pending,
        }
    }
}

impl function::Function<'_, '_, '_> {
    pub(in crate::core) fn window_row(&mut self, index: usize, inst: &Inst) -> Result<bool> {
        let Some(window) = &self.window else {
            return Ok(false);
        };
        let Some(&(row, callee)) = window.rows.get(&index) else {
            return Ok(false);
        };
        let pending = window.pending;
        let join = if window.deferred {
            None
        } else {
            let fits = if let Some(total) = row.start {
                let total = self.b.ins().iconst(types::I64, total);
                self.component_room(total)?
            } else {
                self.b.use_var(pending)
            };
            let fast = self.b.create_block();
            let checked = self.b.create_block();
            let join = self.b.create_block();
            self.b.set_cold_block(checked);
            self.b.ins().brif(fits, fast, &[], checked, &[]);
            self.b.switch_to_block(checked);
            if let Inst::Call { call } = *inst {
                self.emit_call(call, None)?;
            } else {
                self.component_step(None)?;
            }
            self.b.ins().jump(join, &[]);
            self.b.switch_to_block(fast);
            Some(join)
        };
        if let Inst::Call { call } = *inst {
            self.emit_call(call, callee)?;
        }
        let prefix = self.b.ins().iconst(types::I64, row.prefix);
        if row.last {
            self.component_paid(prefix)?;
            let zero = self.b.ins().iconst(types::I64, 0);
            self.b.def_var(pending, zero);
        } else {
            self.b.def_var(pending, prefix);
        }
        if let Some(join) = join {
            self.b.ins().jump(join, &[]);
            self.b.switch_to_block(join);
        }
        Ok(true)
    }

    pub(in crate::core) fn settle_prefix(&mut self) -> Result<()> {
        if let Some(window) = &self.window {
            let pending = self.b.use_var(window.pending);
            let pay = self.b.create_block();
            let done = self.b.create_block();
            self.b.ins().brif(pending, pay, &[], done, &[]);
            self.b.switch_to_block(pay);
            self.component_paid(pending)?;
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(done);
        }
        Ok(())
    }
}

#[test]
fn metered_byte_loops_require_one_success_trace() {
    let input = text::parse(
        r#"core v1
sig g0 = (bool) -> ()
inst n0 = tests@0/window/leaf [] []
inst n1 = tests@0/window/update [] []
inst n2 = tests@0/window/words [] []
fn f0 = n0 g0 {
b0(v0: bool):
  step
  step
  return
}
fn f1 = n1 g0 {
b0(v0: bool):
  step
  call f0 g0 (v0)
  return
}
fn f2 = n2 g0 {
b0(v0: bool):
  jump b1
b1:
  branch v0, b2, b5
b2:
  step
  branch v0, b3, b4
b3:
  step
  call f1 g0 (v0)
  step
  jump b1
b4:
  raise bounds
b5:
  return
}
"#,
    )
    .unwrap();
    let mut fixed = BTreeMap::new();
    let mut body = input.functions[2].body.clone().unwrap();
    for i in 0..2 {
        assert!(loop_plan(&body, &fixed).rows.is_empty());
        let leaf = input.functions[i].body.as_ref().unwrap();
        fixed.insert(i, trace(leaf, 0, &[], &fixed).unwrap());
    }
    let plan = loop_plan(&body, &fixed);
    let rows = plan.rows.values().collect::<Vec<_>>();
    assert_eq!(
        rows.iter().map(|r| r.prefix).collect::<Vec<_>>(),
        [1, 2, 5, 6]
    );
    assert_eq!(rows.iter().filter_map(|r| r.start).collect::<Vec<_>>(), [6]);
    assert!(rows[3].last);
    // A second normal exit before the direct call breaks the full trace.
    body.terminators[4] = body.terminators[5].clone();
    assert!(
        loop_plan(&body, &fixed)
            .rows
            .values()
            .all(|r| r.start != Some(6))
    );
    // A local failure handler invalidates even the shorter suffix.
    body.calls[0].fail = Some(BlockId(4));
    assert!(loop_plan(&body, &fixed).rows.is_empty());
}

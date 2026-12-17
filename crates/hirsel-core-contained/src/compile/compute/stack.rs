//! The C stack a linked compute module can use, read from its bytes.
//!
//! wasm-ld places the stack first: `__stack_pointer` starts at [`C_STACK_BYTES`]
//! and static data starts at or above it. Every function that takes stack does so
//! with `global.get SP; i32.const N; i32.sub`. A function writes that value back
//! once, outside every block, keeping it as its frame base in a local it never
//! writes again, and restores the stack pointer only to that base plus the same N.
//! A call graph over direct calls and `call_indirect` (to
//! every table entry of the called type) then bounds the stack on every path from
//! an export. Anything else that touches the stack pointer is refused.
//!
//! The engine runs every activation on its own call stack too (V2 S2). Each
//! function is charged [`ENGINE_FRAME_BYTES`] plus [`ENGINE_SLOT_BYTES`] per
//! parameter, local and operand stack slot, and the deepest chain from an export
//! must fit [`ENGINE_STACK_BUDGET`].
use wasmparser::Operator;

pub const C_STACK_BYTES: u32 = 65536;

/// S2.1 base charge per activation (42 slots of 16 bytes, matching Safari Worker frame sizing).
pub const ENGINE_FRAME_BYTES: u64 = 672;
/// S2.1 charge per parameter, local and operand slot; 16 bytes covers `v128`.
pub const ENGINE_SLOT_BYTES: u64 = 16;
/// S2.4 budget: below a quarter of Safari Worker Wasm stack capacity under a 200-frame JS caller.
pub const ENGINE_STACK_BUDGET: u64 = 91 << 10;

pub struct CallGraph {
    frames: Vec<u64>,
    engine: Vec<u64>,
    calls: Vec<Vec<u32>>,
    roots: Vec<u32>,
    native_guards: Vec<u32>,
}

#[derive(Debug)]
pub struct StackStep {
    pub functions: Vec<u32>,
    pub bytes: u64,
}

#[derive(Debug)]
pub enum StackRefusal {
    Deep { bytes: u64, path: Vec<StackStep> },
    Cycle(Vec<u32>),
    Engine { bytes: u64, path: Vec<StackStep> },
}

pub struct EngineStack {
    pub bytes: u64,
    pub path: Vec<StackStep>,
    /// `d(f)` of S2.2, in function index order.
    pub depth: Vec<u64>,
}

pub fn engine_weight(locals: u32, operand_height: u32) -> u64 {
    ENGINE_FRAME_BYTES + ENGINE_SLOT_BYTES * (u64::from(locals) + u64::from(operand_height))
}

struct Walk {
    components: Vec<Vec<u32>>,
    component_of: Vec<usize>,
    cost: Vec<u64>,
    depth: Vec<u64>,
    next: Vec<Option<usize>>,
}

/// A function's frame and its direct callees and called table signatures. A
/// frame is `global.get SP; i32.const N; i32.sub`, kept in a local or written
/// back. Any other use could move the stack by an amount no sum sees.
///
/// The stack pointer is written in two shapes only. The prologue
/// `global.get SP; i32.const N; i32.sub; local.tee B; global.set SP` comes once,
/// outside every block, so it runs at most once and every later operator runs
/// after it; a loop around it would lower the pointer by N on each pass, and a
/// branch past it would reach the restore without it. The restore
/// `local.get B; i32.const N; i32.add; global.set SP` follows it with the same
/// `B` and `N`, and `B` is never written after the prologue, so the restore
/// gives back exactly the pointer the function was entered with.
///
/// A leaf whose frame fits LLVM's red zone never writes the pointer back and may
/// keep it in a local: `global.get SP; local.set L`, then `local.get L;
/// i32.const N; i32.sub`. Every read of `L` must size a frame that way until `L`
/// is set again, and no branch may come between, so no path reaches a later read
/// of `L` without passing that set.
pub(super) fn function(
    ops: &[Operator],
    stack_pointer: Option<u32>,
) -> Result<(u64, Vec<u32>, Vec<u32>), &'static str> {
    let pointer = |index: &u32| Some(*index) == stack_pointer;
    let (mut frame, mut calls, mut types) = (0u64, Vec::new(), Vec::new());
    let mut kept: Option<u32> = None;
    let mut base: Option<(u32, i32)> = None;
    let mut depth = 0usize;
    let sized = |rest: &[Operator]| match rest {
        [Operator::I32Const { value }, Operator::I32Sub, ..] if *value >= 0 => Some(*value as u64),
        _ => None,
    };
    for (at, op) in ops.iter().enumerate() {
        match op {
            Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } => depth += 1,
            Operator::End => depth = depth.saturating_sub(1),
            _ => {}
        }
        if let Operator::LocalSet { local_index } | Operator::LocalTee { local_index } = op
            && base.is_some_and(|(b, _)| b == *local_index)
        {
            return Err("writes its C stack frame base after the prologue");
        }
        match op {
            Operator::MemoryGrow { .. } => return Err("grows memory"),
            Operator::GlobalGet { global_index } if pointer(global_index) => {
                match (sized(&ops[at + 1..]), &ops[at + 1..]) {
                    (Some(bytes), _) => frame += bytes,
                    (None, [Operator::LocalSet { local_index }, ..]) if kept.is_none() => {
                        kept = Some(*local_index)
                    }
                    _ => return Err("sizes its C stack frame at run time"),
                }
            }
            Operator::LocalGet { local_index } if kept == Some(*local_index) => {
                frame += sized(&ops[at + 1..])
                    .ok_or("uses its kept C stack pointer other than to size a frame")?;
            }
            Operator::LocalSet { local_index } | Operator::LocalTee { local_index }
                if kept == Some(*local_index)
                    && !matches!(ops[at - 1], Operator::GlobalGet { global_index } if pointer(&global_index)) =>
            {
                kept = None
            }
            // Only a branch reaches code past the next set without passing it.
            Operator::If { .. }
            | Operator::Else
            | Operator::Br { .. }
            | Operator::BrIf { .. }
            | Operator::BrTable { .. }
                if kept.is_some() =>
            {
                return Err("keeps its C stack pointer in a local across a branch");
            }
            Operator::GlobalSet { global_index } if pointer(global_index) => match &ops[..at] {
                [
                    ..,
                    Operator::GlobalGet { global_index },
                    Operator::I32Const { value },
                    Operator::I32Sub,
                    Operator::LocalTee { local_index },
                ] if pointer(global_index) => {
                    if base.is_some() || depth != 0 {
                        return Err("lowers the C stack pointer other than once on entry");
                    }
                    base = Some((*local_index, *value));
                }
                [
                    ..,
                    Operator::LocalGet { local_index },
                    Operator::I32Const { value },
                    Operator::I32Add,
                ] if base == Some((*local_index, *value)) => {}
                _ => return Err("sets the C stack pointer other than to its frame or its base"),
            },
            Operator::Call { function_index } => calls.push(*function_index),
            Operator::CallIndirect { type_index, .. } => types.push(*type_index),
            _ => {}
        }
    }
    Ok((frame, calls, types))
}

impl CallGraph {
    pub(super) fn new(
        frames: Vec<u64>,
        engine: Vec<u64>,
        calls: Vec<Vec<u32>>,
        roots: Vec<u32>,
    ) -> Self {
        Self {
            frames,
            engine,
            calls,
            roots,
            native_guards: Vec::new(),
        }
    }

    pub fn functions(&self) -> usize {
        self.frames.len()
    }

    fn cyclic(&self, members: &[u32]) -> bool {
        members.len() > 1 || self.calls[members[0] as usize].contains(&members[0])
    }

    /// The abort renderer visits depths zero through HIRSEL_ABORT_DEPTH inclusive.
    pub const NATIVE_RECURSION_LIMIT: u32 = 7;

    /// Select the entry guards for native emission. Each returned function must
    /// fault before exceeding the limit on its own simultaneous activations.
    /// The linked image no longer carries the abort_value and abort_parts names.
    pub fn native_recursion(&mut self) -> Result<Vec<u32>, String> {
        let mut guards: Vec<_> = strongly_connected(&self.calls)
            .into_iter()
            .filter(|members| self.cyclic(members))
            .flatten()
            .collect();
        if guards.len() > 2 {
            return Err("native compute recursion exceeds the abort renderer".into());
        }
        guards.sort_unstable();
        self.native_guards.clone_from(&guards);
        Ok(guards)
    }

    /// Bound generated calls from every export. Missing frames may only belong
    /// to functions outside that closure. The emitter must install every guard
    /// selected by [Self::native_recursion] on this graph.
    pub fn native_stack(&self, frames: &[Option<u64>]) -> Result<u64, String> {
        if frames.len() != self.functions() {
            return Err("native stack frame count differs from the call graph".into());
        }
        // In addition to LLVM's fixed frame (including spills), reserve a full
        // 16-byte slot per parameter even when pushed at the call site. The
        // engine base covers the three hidden pointers, return PC, alignment
        // and the 128-byte ABI red zone.
        let weights: Vec<_> = frames
            .iter()
            .zip(&self.engine)
            .map(|(&frame, &extra)| frame.unwrap_or(u64::MAX).saturating_add(extra))
            .collect();
        let walk = self
            .walk(&weights, |members| {
                // The failing entry already has a machine frame.
                members
                    .iter()
                    .all(|f| self.native_guards.contains(f))
                    .then_some(Self::NATIVE_RECURSION_LIMIT + 1)
            })
            .map_err(|error| format!("unguarded native compute recursion: {error:?}"))?;
        let (bytes, path) = self.root_path(&walk);
        if bytes == u64::MAX {
            for f in path.iter().flat_map(|step| &step.functions) {
                if frames[*f as usize].is_none() {
                    return Err(format!("missing native stack map for function {f}"));
                }
            }
            return Err("native compute stack size overflow".into());
        }
        Ok(bytes)
    }

    fn walk(
        &self,
        weights: &[u64],
        bounded: impl Fn(&[u32]) -> Option<u32>,
    ) -> Result<Walk, StackRefusal> {
        let components = strongly_connected(&self.calls);
        // Tarjan yields components callees first, so every callee's depth is known.
        let mut component_of = vec![0usize; weights.len()];
        for (c, members) in components.iter().enumerate() {
            for &f in members {
                component_of[f as usize] = c;
            }
        }
        let mut depth = vec![0u64; components.len()];
        let mut next = vec![None; components.len()];
        let mut cost = vec![0u64; components.len()];
        for (c, members) in components.iter().enumerate() {
            // MAX propagates unknown or overflowing costs to every caller.
            let weight = members
                .iter()
                .map(|&f| weights[f as usize])
                .fold(0, u64::saturating_add);
            cost[c] = if self.cyclic(members) {
                let mut sorted = members.clone();
                sorted.sort_unstable();
                let activations = bounded(&sorted).ok_or(StackRefusal::Cycle(sorted))?;
                weight.saturating_mul(u64::from(activations))
            } else {
                weight
            };
            let mut best = (0, None);
            for &f in members {
                for &callee in &self.calls[f as usize] {
                    let d = component_of[callee as usize];
                    if d != c && depth[d] > best.0 {
                        best = (depth[d], Some(d));
                    }
                }
            }
            depth[c] = cost[c].saturating_add(best.0);
            next[c] = best.1;
        }
        Ok(Walk {
            components,
            component_of,
            cost,
            depth,
            next,
        })
    }

    fn root_path(&self, walk: &Walk) -> (u64, Vec<StackStep>) {
        let start = self
            .roots
            .iter()
            .map(|&f| walk.component_of[f as usize])
            .max_by_key(|&c| walk.depth[c]);
        let Some(start) = start else {
            return (0, Vec::new());
        };
        let mut path = Vec::new();
        let mut at = Some(start);
        while let Some(c) = at {
            let mut functions = walk.components[c].clone();
            functions.sort_unstable();
            path.push(StackStep {
                functions,
                bytes: walk.cost[c],
            });
            at = walk.next[c];
        }
        (walk.depth[start], path)
    }

    /// The deepest path from an export. `bounded` gives the activation count of a
    /// recursion whose members it accepts; every other cycle is refused.
    pub fn deepest(
        &self,
        bounded: impl Fn(&[u32]) -> Option<u32>,
    ) -> Result<(u64, Vec<StackStep>), StackRefusal> {
        let walk = self.walk(&self.frames, bounded)?;
        let (bytes, path) = self.root_path(&walk);
        if bytes > u64::from(C_STACK_BYTES) {
            return Err(StackRefusal::Deep { bytes, path });
        }
        Ok((bytes, path))
    }

    /// S2: every chain of calls from an export fits [`ENGINE_STACK_BUDGET`]. The
    /// module holds no tail call, so every cycle edge is a `call` or
    /// `call_indirect` that grows the engine stack; a cycle is refused unless
    /// `bounded` gives its activation count, as for [`Self::deepest`].
    pub fn engine(
        &self,
        bounded: impl Fn(&[u32]) -> Option<u32>,
    ) -> Result<EngineStack, StackRefusal> {
        let walk = self.walk(&self.engine, bounded)?;
        let (bytes, path) = self.root_path(&walk);
        if bytes > ENGINE_STACK_BUDGET {
            return Err(StackRefusal::Engine { bytes, path });
        }
        let depth = walk.component_of.iter().map(|&c| walk.depth[c]).collect();
        Ok(EngineStack { bytes, path, depth })
    }
}

/// Tarjan's algorithm without recursion; components come out callees first.
fn strongly_connected(calls: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let n = calls.len();
    let mut index = vec![u32::MAX; n];
    let mut low = vec![0u32; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut components = Vec::new();
    let mut counter = 0;
    for root in 0..n {
        if index[root] != u32::MAX {
            continue;
        }
        let mut work = vec![(root, 0usize)];
        while let Some(&(v, edge)) = work.last() {
            if index[v] == u32::MAX {
                index[v] = counter;
                low[v] = counter;
                counter += 1;
                stack.push(v as u32);
                on_stack[v] = true;
            }
            if let Some(&w) = calls[v].get(edge) {
                work.last_mut().unwrap().1 += 1;
                let w = w as usize;
                if index[w] == u32::MAX {
                    work.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
                continue;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
            if low[v] == index[v] {
                let mut members = Vec::new();
                loop {
                    let w = stack.pop().unwrap();
                    on_stack[w as usize] = false;
                    members.push(w);
                    if w as usize == v {
                        break;
                    }
                }
                components.push(members);
            }
        }
    }
    components
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(calls: Vec<Vec<u32>>) -> CallGraph {
        let n = calls.len();
        CallGraph::new(vec![0; n], vec![672; n], calls, vec![0])
    }

    #[test]
    fn native_charge_follows_the_heaviest_chain_and_requires_all_reachable_frames() {
        let graph = graph(vec![vec![1, 2], vec![3], vec![], vec![], vec![]]);
        let mut frames = [Some(16), Some(32), Some(800), Some(48), None];
        assert_eq!(graph.native_stack(&frames).unwrap(), 2 * 672 + 16 + 800);
        frames[3] = Some(128);
        assert_eq!(
            graph.native_stack(&frames).unwrap(),
            3 * 672 + 16 + 32 + 128
        );
        frames[2] = None;
        assert!(
            graph
                .native_stack(&frames)
                .unwrap_err()
                .contains("function 2")
        );
        assert!(graph.native_stack(&frames[..4]).is_err());
    }

    #[test]
    fn native_cycles_require_guards_and_charge_the_failed_entry() {
        let mut renderer = graph(vec![vec![1], vec![1, 2, 3], vec![1], vec![]]);
        let frames = [Some(16), Some(32), Some(48), Some(64)];
        assert!(
            renderer
                .native_stack(&frames)
                .unwrap_err()
                .contains("unguarded")
        );
        assert_eq!(renderer.native_recursion().unwrap(), [1, 2]);
        assert_eq!(
            renderer.native_stack(&frames).unwrap(),
            672 + 16 + 8 * (2 * 672 + 32 + 48) + 672 + 64
        );
        let mut oversized = graph(vec![vec![1], vec![2], vec![0]]);
        assert!(oversized.native_recursion().is_err());
        assert!(oversized.native_stack(&[Some(0); 3]).is_err());
    }

    #[test]
    fn native_frame_path_and_cycle_overflows_are_refused() {
        let chain = graph(vec![vec![1], vec![]]);
        for frames in [[Some(u64::MAX - 1), Some(0)], [Some(u64::MAX / 2); 2]] {
            assert!(
                chain
                    .native_stack(&frames)
                    .unwrap_err()
                    .contains("overflow")
            );
        }
        let mut cycle = graph(vec![vec![0]]);
        assert_eq!(cycle.native_recursion().unwrap(), [0]);
        assert!(
            cycle
                .native_stack(&[Some(u64::MAX / 7)])
                .unwrap_err()
                .contains("overflow")
        );
    }
}

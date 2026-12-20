use crate::*;
mod budget;
pub(crate) use budget::use_after_end_with_budget;
mod operands;
pub(crate) use operands::{visit_operands, visit_terminator_uses};
pub(crate) type Point = (u32, u32);

pub(crate) struct Slots {
    pub lives: Vec<Vec<Point>>,
    pub deads: Vec<Vec<Point>>,
    pub uses: Vec<Vec<Point>>,
}
fn targets(b: &Body, bi: usize) -> Vec<usize> {
    let edge = |e: &EdgeId| b.edges[e.index()].target.index();
    match &b.terminators[bi] {
        Terminator::Jump(e) => vec![edge(e)],
        Terminator::Branch { yes, no, .. } => vec![edge(yes), edge(no)],
        Terminator::Switch {
            arms, otherwise, ..
        } => arms
            .get(&b.pools.arms)
            .unwrap_or_default()
            .iter()
            .map(|a| edge(&a.edge))
            .chain([edge(otherwise)])
            .collect(),
        Terminator::Raise { cleanup, .. } => cleanup.iter().map(|c| c.index()).collect(),
        Terminator::Return(_) | Terminator::Propagate | Terminator::Unreachable => vec![],
    }
}

//! A closed component runs without a task, so it has no frame to lend: frame
//! list capacity is zero, no list is frame backed, and admissions, refunds and
//! promotions against the frame vanish.
use hirsel_core_ir::*;

pub(super) fn close(module: &mut Module) {
    for function in &mut module.functions {
        if let Some(body) = function.body.as_mut() {
            close_body(body);
        }
    }
}

fn close_body(body: &mut Body) {
    let zero = |result| Inst::Const { result, bits: 0 };
    let mut insts = Vec::with_capacity(body.insts.len());
    let mut anchors = Vec::with_capacity(body.insts.len());
    for block in 0..body.blocks.len() {
        let range = body.blocks[block].insts;
        let at = insts.len() as u32;
        for index in range.start as usize..(range.start + range.len) as usize {
            let anchor = body.inst_anchors[index];
            let mut inst = body.insts[index].clone();
            match &mut inst {
                Inst::LayoutConst {
                    result,
                    query: LayoutQuery::FrameCapacity(_),
                }
                | Inst::FrameActive { result, .. } => inst = zero(*result),
                Inst::FrameAdmit {
                    admitted,
                    available,
                    ..
                } => {
                    insts.push(zero(*admitted));
                    anchors.push(anchor);
                    inst = zero(*available);
                }
                Inst::FrameRefund { .. } | Inst::PromoteFrame { .. } => continue,
                Inst::Alloc { place, .. } if matches!(place, AllocPlace::LentFrame(_)) => {
                    *place = AllocPlace::Current;
                }
                _ => {}
            }
            insts.push(inst);
            anchors.push(anchor);
        }
        body.blocks[block].insts = PoolRange::new(at, insts.len() as u32 - at);
    }
    body.insts = insts;
    body.inst_anchors = anchors;
}

use super::*;

pub(super) fn parse(l: &mut Line, result: ValueId) -> R<Inst> {
    let function = FuncId(l.id('f')?);
    l.expect(",")?;
    let identity = StaticId(l.id('d')?);
    let spawn = if l.eat(",") {
        l.expect("spawn")?;
        let x = TypeId(l.id('t')?);
        l.expect(",")?;
        let r = TypeId(l.id('t')?);
        Some(SpawnTypes { x, r })
    } else {
        None
    };
    Ok(Inst::DescriptorRef {
        result,
        function,
        identity,
        spawn,
    })
}

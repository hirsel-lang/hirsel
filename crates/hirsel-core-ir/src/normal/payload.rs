use super::*;

pub(super) fn decode_payload<'b>(
    bytes: &[u8],
    budget: &Debit<'b>,
) -> DecodeResult<(Module, Vec<Vec<ContentHash>>)> {
    let mut input = Read::new(bytes, BODY_MAGIC, budget)?;
    let types = Wire::read(&mut input)?;
    let signatures = Wire::read(&mut input)?;
    let pointees = Wire::read(&mut input)?;
    let static_count = input.count()?;
    let statics = input.read_vec(static_count, Read::static_data)?;
    let instances = Wire::read(&mut input)?;
    let len = input.count()?;
    let functions = input.read_vec(len, read_function)?;
    let module = Module {
        types,
        signatures,
        pointees,
        statics,
        instances,
        functions,
        ..Module::default()
    };
    input.check_globals(&module)?;
    let closures = std::mem::take(&mut input.instance_closures);
    input.end()?;
    Ok((module, closures))
}

pub(super) fn read_function(input: &mut Read<'_, '_>) -> DecodeResult<Function> {
    let instance = Wire::read(input)?;
    let signature = Wire::read(input)?;
    let flags = u8::read(input)?;
    if flags > 7 {
        return Err(wire::invalid("invalid function flags"));
    }
    let body = bool::read(input)?.then(|| read_body(input)).transpose()?;
    Ok(Function {
        instance,
        signature,
        versioned: flags & 1 != 0,
        cold: flags & 2 != 0,
        pack_export: flags & 4 != 0,
        body,
    })
}

fn read_body(input: &mut Read<'_, '_>) -> DecodeResult<Body> {
    let mut body = Body::default();
    for _ in 0..input.count()? {
        let params = Wire::read(input)?;
        let len = input.count()?;
        let start = body.insts.len();
        input.nested(|input| {
            for _ in 0..len {
                let inst = Inst::read(input)?;
                input.budget.reserve(&mut body.insts, 1)?;
                body.insts.push(inst);
            }
            Ok(())
        })?;
        let insts = PoolRange::new(start as u32, len as u32);
        input.budget.reserve(&mut body.blocks, 1)?;
        input.budget.reserve(&mut body.terminators, 1)?;
        body.blocks.push(Block {
            params,
            insts,
            anchor: None,
            decision: false,
        });
        body.terminators.push(Wire::read(input)?);
    }
    input
        .budget
        .reserve(&mut body.inst_anchors, body.insts.len())?;
    body.inst_anchors.resize(body.insts.len(), None);
    body.compact_roots = Wire::read(input)?;
    body.values = Wire::read(input)?;
    body.slots = Wire::read(input)?;
    body.addresses = Wire::read(input)?;
    body.calls = Wire::read(input)?;
    body.edges = Wire::read(input)?;
    input.check_locals(&body)?;
    body.pools = std::mem::take(&mut input.pools);
    Ok(body)
}

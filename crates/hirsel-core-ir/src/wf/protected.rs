use super::*;

pub(crate) fn row(bytes: &[u8], inputs: u8, random: bool) -> bool {
    if bytes.len() != 160 || inputs > 4 || bytes[72..96] != [0; 24] {
        return false;
    }
    let word = |i: usize| u64::from_le_bytes(bytes[8 * i..8 * i + 8].try_into().unwrap());
    let (form, witness, result, record) = (word(0), word(2), word(4), word(8));
    if word(1) != u64::from(inputs)
        || (witness != 0) != random
        || word(5) == 0
        || (word(6) == 0) != (word(7) == 0)
    {
        return false;
    }
    match (form, record) {
        (0, 0) => inputs > 0 && !random,
        (0, 1) => inputs == 1 && !random,
        (1 | 2, 0) => inputs > 0 && result != 0 && random == (form == 1),
        (3, 0) => inputs == 0 && result != 0 && witness == result,
        (4, 2) => inputs == 0 && result != 0 && !random,
        (5 | 6, 0) => inputs > 0 && result > 1 && !random,
        _ => false,
    }
}

pub(super) fn check(m: &Module, b: &Body, scratch: &Debit<'_>) -> Result<(), Error> {
    let calls = b.calls.iter().filter_map(|c| match c.callee {
        Callee::Runtime(RtOp::ProtectedInvoke { inputs, random }) => Some((c, inputs, random)),
        _ => None,
    });
    if calls.clone().next().is_none() {
        return Ok(());
    }
    let mut defs = Vec::new();
    scratch.reserve(&mut defs, b.values.len())?;
    defs.resize(b.values.len(), None);
    for inst in &b.insts {
        match inst {
            Inst::ReadStatic { result, .. }
            | Inst::FunctionRef { result, .. }
            | Inst::Const { result, bits: 0 } => defs[result.index()] = Some(inst),
            _ => {}
        }
    }
    for (call, inputs, random) in calls {
        scratch.check()?;
        let bad = || {
            Error::Invalid(
                "protected invoke requires a static row, direct kernel and matching request".into(),
            )
        };
        let args = call.args.get(&b.pools.args).ok_or_else(bad)?;
        let def = |i: usize| match args.get(i)? {
            Arg::Value(v) => defs.get(v.index()).copied().flatten(),
            _ => None,
        };
        let (Some(Inst::ReadStatic { data, .. }), Some(Inst::FunctionRef { .. })) =
            (def(0), def(1))
        else {
            return Err(bad());
        };
        let Some(Static::Bytes {
            bytes,
            align: 8 | 4096,
        }) = m.statics.get(data.index())
        else {
            return Err(bad());
        };
        if !row(bytes, inputs, random) || args.len() != 13 {
            return Err(bad());
        }
        let form = bytes[0];
        let zero = |i| matches!(def(i), Some(Inst::Const { bits: 0, .. }));
        if (2 + usize::from(inputs)..6).any(|i| !zero(i))
            || (!random && !zero(6))
            || (inputs == 0) != zero(7)
            || (inputs == 0) != zero(8)
            || (form != 0 && !zero(9))
            || (form != 0) != zero(10)
            || (form != 4) != zero(11)
            || matches!(form, 0 | 4) != zero(12)
        {
            return Err(bad());
        }
    }
    Ok(())
}

pub(super) fn check_sites(b: &Body, path: &hirsel_core_ids::DefPath) -> Result<(), Error> {
    for call in &b.calls {
        if let Callee::Runtime(RtOp::Host(op)) = call.callee
            && op.cred_intake()
            && !op.admits_intake_site(path)
        {
            return Err(Error::Invalid(
                "private credential operation outside its checked call site".into(),
            ));
        }
    }
    Ok(())
}

use super::*;
use hirsel_core_layout::FieldTy;

// These package-private functions express the evaluator's atomic admission.
// Native callers lend the same exclusive six-word Inline to the scheduler.
fn operation(module: &Module, id: FuncId) -> Option<Option<hirsel_core_ids::work_steps::Work>> {
    let f = &module.functions[id.index()];
    let path = &module.instances[f.instance.index()].definition;
    named_operation(path)
}

pub fn cursor_definition(path: &hirsel_core_ids::DefPath) -> bool {
    named_operation(path).is_some()
}

fn named_operation(
    path: &hirsel_core_ids::DefPath,
) -> Option<Option<hirsel_core_ids::work_steps::Work>> {
    if !path.package_is("core", "1") {
        return None;
    }
    if path.0.modules == ["core"] {
        return match path.0.name.as_str() {
            "$open_copy" => Some(Some(table::COPY)),
            "$open_items" => Some(Some(table::CLONE_ITEM)),
            "$progress" | "$transfer_copy" => Some(None),
            _ => None,
        };
    }
    if path.0.modules != ["int"] {
        return None;
    }
    use hirsel_core_ids::work_steps::table;
    let work = match path.0.name.as_str() {
        "work_progress" => return Some(None),
        "work_open_walk" => table::WALK,
        "work_open_parse" => table::PARSE,
        "work_open_utf8" => table::UTF8,
        "work_open_base64" => table::BASE64,
        "work_open_ascii" => table::ASCII_CASE,
        "work_open_columns" => table::COLUMNS_FILL,
        "work_open_copy" => table::COPY,
        "work_open_rsa" => table::RSA_VERIFY,
        "work_open_ed25519" => table::ED25519_VERIFY,
        "work_open_p256" => table::P256_VERIFY,
        "work_open_p384" => table::P384_VERIFY,
        _ => return None,
    };
    Some(Some(work))
}

pub fn cursor_call(module: &Module, id: FuncId) -> bool {
    operation(module, id).is_some()
}

pub fn uses_cursors(module: &Module) -> bool {
    module
        .functions
        .iter()
        .filter_map(|f| f.body.as_ref())
        .any(|b| uses(module, b))
}

fn uses(module: &Module, body: &Body) -> bool {
    body.calls
        .iter()
        .any(|c| matches!(c.callee, Callee::Direct(f) if cursor_call(module,f)))
}

pub(super) fn calls(module: &Module, body: &Body) -> Result<Pairs, &'static str> {
    let mut calls = Pairs::new();
    if !uses(module, body) {
        return Ok(calls);
    }
    if !module.toolchain_cursors {
        return Err("untrusted core work cursor");
    }
    let mut incoming = vec![0usize; body.blocks.len()];
    for bi in 0..body.blocks.len() {
        ir::for_each_successor(body, bi, |next| incoming[next.index()] += 1);
    }
    for (bi, block) in body.blocks.iter().enumerate() {
        for (i, inst) in block.insts.get(&body.insts).unwrap().iter().enumerate() {
            let Inst::Call { call } = *inst else { continue };
            let site = &body.calls[call.index()];
            let Callee::Direct(f) = site.callee else {
                continue;
            };
            let Some(work) = operation(module, f) else {
                continue;
            };
            let function = &module.functions[f.index()];
            let key = &module.instances[function.instance.index()];
            let generated = key.definition.0.modules == ["core"];
            if generated
                && !matches!((key.arguments.as_slice(), module.signatures[site.signature.index()].params.first()), ([row], Some(Param::Address {place:PlaceTy::Declared(t),..})) if row==t)
                || !generated && !key.arguments.is_empty()
                || !key.dictionaries.is_empty()
                || function.pack_export
                || function.signature != site.signature
            {
                return Err("invalid core work cursor identity");
            }
            let pair = lower(module, body, site, work, generated)
                .ok_or("invalid core work cursor signature")?;
            if generated && key.definition.0.name == "$transfer_copy" {
                let fail = site.fail.ok_or("invalid clone transfer")?;
                let (index, span) = transfer(module, body, &incoming, bi, i + 1, fail)
                    .ok_or("unpaired clone transfer")?;
                // The call refreshes at the completed prefix. The payload
                // transfer remains at its own checked instruction, after the
                // capacity or length guards. Both failures own the same prefix.
                let mut args = pair.args.clone();
                args[2] = Operand::Span(span);
                if calls
                    .insert(
                        index,
                        Pair {
                            symbol: pair.symbol,
                            args,
                        },
                    )
                    .is_some()
                {
                    return Err("duplicate clone transfer");
                }
            }
            calls.insert(block.insts.start as usize + i, pair);
        }
    }
    Ok(calls)
}

fn lower(
    module: &Module,
    body: &Body,
    call: &CallSite,
    work: Option<hirsel_core_ids::work_steps::Work>,
    generated: bool,
) -> Option<Pair> {
    use Operand::*;
    let sig = &module.signatures[call.signature.index()];
    let [
        Param::Address {
            place: PlaceTy::Declared(t),
            loan: Loan::Mut,
        },
        rest @ ..,
    ] = sig.params.as_slice()
    else {
        return None;
    };
    let [field] = module.types[t.index()].fields(None)? else {
        return None;
    };
    if module.types[t.index()].finalizer.is_some()
        || !matches!(
            module.types[t.index()].body,
            hirsel_core_layout::Body::Record(_)
        )
        || field.ty != FieldTy::Array(Box::new(FieldTy::Scalar(Scalar::U64)), CURSOR_WORDS)
        || sig.dest.is_some()
        || !sig.results.is_empty()
        || !rest
            .iter()
            .all(|p| *p == Param::Value(Ty::Scalar(Scalar::U64)))
    {
        return None;
    }
    match (work, call.args.get(&body.pools.args)?) {
        (Some(w), [Arg::Address(c), Arg::Value(n)]) => Some(Pair {
            symbol: hirsel_core_work_open,
            args: vec![
                Address(*c),
                Word(*n),
                Immediate(w.shift.into()),
                Immediate(w.weight),
            ],
        }),
        (None, [Arg::Address(c), Arg::Value(done)]) if generated => Some(Pair {
            symbol: hirsel_core_work_progress,
            args: vec![Address(*c), Word(*done), Immediate(0)],
        }),
        (None, [Arg::Address(c), Arg::Value(done), Arg::Value(finish)]) if !generated => {
            Some(Pair {
                symbol: hirsel_core_work_progress,
                args: vec![Address(*c), Word(*done), Word(*finish)],
            })
        }
        _ => None,
    }
}

// Follow only the generated bounds checks. No join, side effect, nested
// charge or unbounded search can intervene. The original verified
// instruction supplies both addresses and the exact ownership mode.
fn transfer(
    module: &Module,
    body: &Body,
    incoming: &[usize],
    mut bi: usize,
    mut skip: usize,
    fail: BlockId,
) -> Option<(usize, TransferSpan)> {
    for _ in 0..=2 {
        let block = &body.blocks[bi];
        for (i, inst) in block.insts.get(&body.insts)?.iter().enumerate().skip(skip) {
            let span = match *inst {
                Inst::Address { .. }
                | Inst::Read {
                    mode: ReadMode::Bits,
                    ..
                }
                | Inst::Compare { .. } => continue,
                Inst::SeqPush { carrier, from }
                    if matches!(
                        crate::closed_edge(&module.types, body.addresses[carrier.index()].ty),
                        Some(FieldTy::Seq(_))
                    ) =>
                {
                    TransferSpan {
                        to: carrier,
                        from,
                        push: true,
                        fail,
                    }
                }
                Inst::Copy {
                    to,
                    from,
                    len: CopyLen::Whole,
                    transfer: Transfer::Plain | Transfer::Lend,
                } => TransferSpan {
                    to,
                    from,
                    push: false,
                    fail,
                },
                _ => return None,
            };
            return Some((block.insts.start as usize + i, span));
        }
        let Terminator::Branch { yes, no, .. } = body.terminators[bi] else {
            return None;
        };
        let rejected = body.edges[no.index()].target.index();
        if !matches!(body.terminators[rejected], Terminator::Unreachable) {
            return None;
        }
        bi = body.edges[yes.index()].target.index();
        if bi == 0 || incoming[bi] != 1 {
            return None;
        }
        skip = 0;
    }
    None
}

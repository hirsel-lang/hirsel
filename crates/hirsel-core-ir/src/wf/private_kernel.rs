use crate::*;
use hirsel_core_ids::DefPath;
use hirsel_core_layout::{Body as ShapeBody, FieldTy};

fn byte_header(m: &Module, place: PlaceTy) -> bool {
    matches!(place, PlaceTy::Declared(id) if m.types[id.index()].name == "core@1/core/List[u8]")
}

fn plain_record(m: &Module, id: TypeId) -> bool {
    let shape = &m.types[id.index()];
    shape.finalizer.is_none()
        && matches!(&shape.body, ShapeBody::Record(fields)
        if fields.iter().all(|field| matches!(field.ty,
            FieldTy::Scalar(s) if !matches!(s, Scalar::F32 | Scalar::F64))))
}

fn word_storage(m: &Module, place: PlaceTy) -> bool {
    matches!(place, PlaceTy::Declared(id) if word_record(&m.types, id.index()))
}

fn private_storage_loan(
    b: &Body,
    pointers: &[Option<AddressId>],
    m: &Module,
    a: AddressId,
) -> bool {
    let AddressBase::Address(at) = projection_root(b, pointers, a, true) else {
        return false;
    };
    let info = &b.addresses[at.index()];
    info.steps.get(&b.pools.steps).unwrap() == [Step::Deref]
        && matches!(info.ty, PlaceTy::Declared(id) if private_storage(&m.types, id.index()))
}

pub fn check_entry(m: &Module, b: &Body, kernel: impl Fn(&DefPath) -> bool) -> Result<(), String> {
    let mut pointers = vec![None; b.values.len()];
    for i in &b.insts {
        if let Inst::Pointer { result, address } = i {
            pointers[result.index()] = Some(*address);
        }
    }
    for i in &b.insts {
        let Inst::Call { call } = i else {
            continue;
        };
        let call = &b.calls[call.index()];
        let Callee::Direct(f) = call.callee else {
            continue;
        };
        if !kernel(&m.instances[m.functions[f.index()].instance.index()].definition) {
            continue;
        }
        let sig = &m.signatures[call.signature.index()];
        if sig.dest.is_some() || !sig.results.is_empty() {
            return Err("a private kernel entered from ordinary code cannot return a value".into());
        }
        let args = call.args.get(&b.pools.args).unwrap();
        for (&arg, param) in args.iter().zip(&sig.params) {
            if matches!(
                param,
                Param::Address {
                    loan: Loan::Mut,
                    ..
                }
            ) && !matches!(arg, Arg::Address(a)
                if private_storage_loan(b, &pointers, m, a))
            {
                return Err(
                    "a private kernel entered from ordinary code writes only into private storage"
                        .into(),
                );
            }
        }
    }
    Ok(())
}

// Strip only identity projections. A field, element, byte offset or a load
// from memory cannot turn an ordinary pointer into a borrowed buffer header.
fn origin(b: &Body, pointers: &[Option<AddressId>], address: AddressId) -> AddressBase {
    projection_root(b, pointers, address, false)
}

fn projection_root(
    b: &Body,
    pointers: &[Option<AddressId>],
    mut address: AddressId,
    allow_fields: bool,
) -> AddressBase {
    loop {
        let a = &b.addresses[address.index()];
        if !a
            .steps
            .get(&b.pools.steps)
            .unwrap()
            .iter()
            .all(|step| allow_fields && matches!(step, Step::Field(_)))
        {
            return AddressBase::Address(address);
        }
        match a.base {
            AddressBase::Address(parent) => address = parent,
            AddressBase::Value(v) if pointers[v.index()].is_some() => {
                address = pointers[v.index()].unwrap();
            }
            base => return base,
        }
    }
}

fn direct_slot(b: &Body, mut a: AddressId) -> Option<SlotId> {
    loop {
        let info = &b.addresses[a.index()];
        if info.steps.get(&b.pools.steps)?.contains(&Step::Deref) {
            return None;
        }
        match info.base {
            AddressBase::Slot(slot) => return Some(slot),
            AddressBase::Address(parent) => a = parent,
            AddressBase::Value(_) => return None,
        }
    }
}

pub fn check(
    m: &Module,
    b: &Body,
    sig: &Signature,
    checked: impl Fn(&DefPath) -> bool,
) -> Result<(), String> {
    if b.values.iter().any(|t| {
        matches!(t, Ty::Scalar(Scalar::F32 | Scalar::F64))
            || matches!(t, Ty::Vector(v) if !v.is_integer())
    }) {
        return Err("floating-point operations are outside the private kernel contract".into());
    }
    if sig.dest.is_some_and(|id| !plain_record(m, id))
        || sig.returns_pointer()
        || sig.params.iter().any(|p| match *p {
            Param::Value(Ty::Ptr(_)) | Param::Own(_) | Param::Borrow { .. } => true,
            Param::Value(_) => false,
            Param::Address { place, loan } => {
                if word_storage(m, place) || byte_header(m, place) {
                    !matches!(loan, Loan::View | Loan::Mut)
                } else {
                    loan != Loan::View
                        || !matches!(place, PlaceTy::Declared(id) if plain_record(m,id))
                }
            }
        })
    {
        return Err(
            "private kernels require values, fixed integer arrays, byte loans, or immutable scalar-record views"
                .into(),
        );
    }
    let entry = b.blocks[0].params.get(&b.pools.values).unwrap();
    let mut private = vec![false; b.values.len() + b.addresses.len()];
    let mut slots = vec![false; b.slots.len()];
    let mut pointers = vec![None; b.values.len()];
    let dest = sig.dest.map(|_| entry[0]);
    let public_buffers: Vec<_> = sig
        .params
        .iter()
        .zip(&entry[usize::from(dest.is_some())..])
        .filter_map(|(p, &v)| {
            matches!(p, Param::Address {place, loan: Loan::View} if byte_header(m, *place))
                .then_some(v)
        })
        .collect();
    // A mutable byte loan is a fixed-length destination: its length stays
    // public and only its elements may be written, at public indices.
    let bytes_mut: Vec<_> = sig
        .params
        .iter()
        .zip(&entry[usize::from(dest.is_some())..])
        .filter_map(|(p, &v)| {
            matches!(p, Param::Address {place, loan: Loan::Mut} if byte_header(m, *place))
                .then_some(v)
        })
        .collect();
    let array_mut: Vec<_> = sig
        .params
        .iter()
        .zip(&entry[usize::from(dest.is_some())..])
        .filter_map(|(p, &v)| {
            matches!(p, Param::Address { place, loan: Loan::Mut }
            if word_storage(m, *place))
            .then_some(v)
        })
        .collect();
    for &v in entry {
        private[v.index()] = !matches!(b.values[v.index()], Ty::Ptr(_));
    }
    for i in &b.insts {
        if let Inst::Pointer { result, address } = i {
            pointers[result.index()] = Some(*address);
        }
        if let Inst::Call { call } = i {
            let call = &b.calls[call.index()];
            let signature = &m.signatures[call.signature.index()];
            let args = call.args.get(&b.pools.args).unwrap();
            let destinations =
                signature
                    .dest
                    .iter()
                    .map(|_| true)
                    .chain(signature.params.iter().map(|param| {
                        matches!(
                            param,
                            Param::Address {
                                loan: Loan::Mut,
                                ..
                            }
                        )
                    }));
            for (arg, writes) in args.iter().zip(destinations) {
                if writes
                    && let Arg::Address(a) = *arg
                    && let Some(slot) = direct_slot(b, a)
                {
                    slots[slot.index()] = true;
                }
            }
        }
        if let Inst::Pointer { address, .. } = i
            && let Some(s) = direct_slot(b, *address)
        {
            slots[s.index()] = true;
        }
    }
    let base_origin = |base| match base {
        AddressBase::Address(a) => origin(b, &pointers, a),
        AddressBase::Value(v) => pointers[v.index()].map_or(base, |a| origin(b, &pointers, a)),
        AddressBase::Slot(_) => base,
    };
    let base_origin_fields = |base| match base {
        AddressBase::Address(a) => projection_root(b, &pointers, a, true),
        AddressBase::Value(v) => {
            pointers[v.index()].map_or(base, |a| projection_root(b, &pointers, a, true))
        }
        AddressBase::Slot(_) => base,
    };
    let byte_loan = |v: ValueId| public_buffers.contains(&v) || bytes_mut.contains(&v);
    let public_header = |address: AddressId| {
        let a = &b.addresses[address.index()];
        matches!(base_origin(a.base), AddressBase::Value(v) if byte_loan(v))
            && matches!(
                a.steps.get(&b.pools.steps).unwrap(),
                [Step::Field(0), Step::Seq(_)] | [Step::Seq(_)]
            )
    };
    let carrier_element = |address: AddressId, loans: &[ValueId]| {
        let a = &b.addresses[address.index()];
        matches!(base_origin_fields(a.base), AddressBase::Value(v) if loans.contains(&v))
            && matches!(
                a.steps.get(&b.pools.steps).unwrap(),
                [Step::Field(0), Step::Deref, Step::Index(_) | Step::Byte(_)]
                    | [Step::Deref, Step::Index(_) | Step::Byte(_)]
            )
    };
    let writable = |address: AddressId| {
        if direct_slot(b, address).is_some() {
            return true;
        }
        let a = &b.addresses[address.index()];
        let steps = a.steps.get(&b.pools.steps).unwrap();
        if let AddressBase::Address(at) = origin(b, &pointers, address)
            && carrier_element(at, &bytes_mut)
        {
            return true;
        }
        match base_origin(a.base) {
            AddressBase::Value(v) if Some(v) == dest => matches!(steps, [] | [Step::Field(_)]),
            AddressBase::Value(v) if array_mut.contains(&v) => {
                matches!(steps, [Step::Field(_), Step::Element(_)])
            }
            _ => false,
        }
    };
    let operands: Vec<_> = b
        .insts
        .iter()
        .map(|i| crate::extent::operands(b, i))
        .collect();
    loop {
        let mut changed = false;
        for (i, (uses, defs)) in b.insts.iter().zip(&operands) {
            let taint = uses.iter().any(|&v| private[v]);
            let result_private = match *i {
                Inst::Read { address, .. } if !public_header(address) => {
                    taint || direct_slot(b, address).is_none_or(|s| slots[s.index()])
                }
                Inst::Store { address, value } => {
                    if private[value.index()]
                        && let Some(s) = direct_slot(b, address)
                        && !slots[s.index()]
                    {
                        slots[s.index()] = true;
                        changed = true;
                    }
                    false
                }
                Inst::Call { .. } => true,
                _ => taint,
            };
            for &v in defs {
                if result_private && !private[v] {
                    private[v] = true;
                    changed = true;
                }
            }
        }
        for edge in &b.edges {
            let args = edge.args.get(&b.pools.values).unwrap();
            let params = b.blocks[edge.target.index()]
                .params
                .get(&b.pools.values)
                .unwrap();
            for (arg, param) in args.iter().zip(params) {
                if private[arg.index()] && !private[param.index()] {
                    private[param.index()] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for (i, (uses, _)) in b.insts.iter().zip(&operands) {
        let taint = uses.iter().any(|&v| private[v]);
        match *i {
            Inst::Const { .. }
            | Inst::ReadStatic { .. }
            | Inst::StorageLive { .. }
            | Inst::StorageDead { .. }
            | Inst::LayoutConst { .. }
            | Inst::Read { .. }
            | Inst::Pointer { .. }
            | Inst::Compare { .. }
            | Inst::Step { .. }
            | Inst::LoopIteration
            | Inst::StackCheck { .. }
            | Inst::BuiltinUse { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. } => {}
            Inst::Address { address, .. } => {
                let steps = b.addresses[address.index()]
                    .steps
                    .get(&b.pools.steps)
                    .unwrap();
                if taint
                    || (steps.contains(&Step::Deref)
                        && !carrier_element(address, &public_buffers)
                        && !carrier_element(address, &bytes_mut))
                {
                    return Err("private address or unchecked pointer indirection".into());
                }
            }
            Inst::Store { address, .. } if writable(address) => {}
            Inst::Unary { op, .. } if !taint || matches!(op, UnaryOp::BitNot | UnaryOp::Not) => {}
            Inst::Binary { op, right, .. } => {
                let allowed = match op {
                    BinaryOp::BitAnd | BinaryOp::BitOr | BinaryOp::BitXor => true,
                    BinaryOp::Shl | BinaryOp::Shr | BinaryOp::Rotl => !private[right.index()],
                    _ => false,
                };
                if taint && !allowed {
                    return Err(format!(
                        "unsupported binary operation on private data: {op:?}"
                    ));
                }
            }
            // Saturation selects on the private carry, and division time
            // depends on its operands on common targets.
            Inst::IntArith { op, mode, .. }
                if !taint || (op != ArithOp::Div && mode != ArithMode::Saturating) => {}
            Inst::Convert { mode, .. }
                if !taint || matches!(mode, ConvertMode::Widen | ConvertMode::Truncate) => {}
            Inst::Call { call } => {
                let call = &b.calls[call.index()];
                match call.callee {
                    Callee::Runtime(RtOp::CtBarrier) => continue,
                    Callee::Runtime(RtOp::WorkSteps) if !taint => continue,
                    Callee::Direct(f)
                        if checked(
                            &m.instances[m.functions[f.index()].instance.index()].definition,
                        ) => {}
                    _ => return Err("private kernel called an unchecked operation".into()),
                }
                let args = call.args.get(&b.pools.args).unwrap();
                let sig = &m.signatures[call.signature.index()];
                let start = usize::from(sig.dest.is_some());
                if start != 0 && !matches!(args[0], Arg::Address(a) if writable(a)) {
                    return Err("private result needs a local or caller-owned destination".into());
                }
                for (&arg, param) in args[start..].iter().zip(&sig.params) {
                    let Param::Address { place, loan } = *param else {
                        continue;
                    };
                    let Arg::Address(a) = arg else {
                        return Err("private call requires a proven view".into());
                    };
                    if loan == Loan::Mut
                        && matches!(projection_root(b, &pointers, a, true),
                            AddressBase::Value(v)
                            if word_storage(m, place) && array_mut.contains(&v)
                                || byte_header(m, place) && bytes_mut.contains(&v))
                    {
                        continue;
                    }
                    let public_shape = !byte_header(m, place)
                        || matches!(origin(b, &pointers, a), AddressBase::Value(v) if byte_loan(v));
                    if loan != Loan::View || !public_shape {
                        return Err(
                            "private call requires an immutable view with public shape".into()
                        );
                    }
                }
            }
            _ => return Err(format!("operation outside private kernel contract: {i:?}")),
        }
    }
    for end in &b.terminators {
        match *end {
            Terminator::Branch { condition, .. } if private[condition.index()] => {
                return Err("private branch or loop condition".into());
            }
            Terminator::Switch { value, .. } if private[value.index()] => {
                return Err("private switch".into());
            }
            Terminator::Raise {
                cause: RaiseCause::Bounds,
                ..
            } => {}
            Terminator::Raise { .. } => return Err("explicit failure in a private kernel".into()),
            _ => {}
        }
    }
    Ok(())
}

/// Resolve the actual kernel and its canonical reachable bodies and data.
pub fn implementation(
    m: &Module,
    root: FuncId,
    inputs: usize,
) -> Result<crate::normal::EncodedBody, &'static str> {
    let bad = "invalid protected kernel signature";
    let function = m.functions.get(root.index()).ok_or(bad)?;
    let sig = &m.signatures[function.signature.index()];
    if inputs>4 || function.body.is_none() || sig.dest.is_some() || !sig.results.is_empty()
        || sig.never || !sig.anchors.is_empty() || sig.params.len()!=inputs.max(1)+5
        || !sig.params.iter().enumerate().all(|(i,param)| matches!(param,Param::Address{place,loan}
            if byte_header(m,*place) && *loan == if i+2>=sig.params.len() { Loan::Mut } else { Loan::View })) {
        return Err(bad);
    }
    let mut closed = true;
    let reach = crate::normal::RetainedReach::visit(m, root, |_, body, _| {
        closed &= body.calls.iter().all(|site| {
            matches!(
                site.callee,
                Callee::Direct(_) | Callee::Runtime(RtOp::CtBarrier | RtOp::WorkSteps)
            )
        });
        closed &= !body
            .insts
            .iter()
            .any(|i| matches!(i, Inst::FunctionRef { .. } | Inst::DescriptorRef { .. }));
    });
    let encoded = crate::normal::encode(m, root);
    if !closed
        || reach.external_functions().next().is_some()
        || reach.finalizers().next().is_some()
        || !encoded.constants.is_empty()
        || !encoded.described.is_empty()
        || encoded
            .slots
            .iter()
            .any(|s| matches!(s, crate::normal::Slot::External(_)))
    {
        return Err("unaccounted protected kernel target");
    }
    Ok(encoded)
}

pub const ROW_PREFIX: &str = "hirsel_protected_row_";
pub const CALL_PREFIX: &str = "hirsel_protected_call_";

pub fn symbol(row: &[u8]) -> String {
    format!(
        "{ROW_PREFIX}{}",
        hirsel_core_ids::hex::encode(&row[96..160])
    )
}

pub fn imported_call(module: &Module, body: &Body, call: &CallSite) -> Option<String> {
    if !matches!(call.callee, Callee::Runtime(RtOp::ProtectedInvoke { .. })) {
        return None;
    }
    let Arg::Value(row) = call.args.get(&body.pools.args)?.first()? else {
        return None;
    };
    let id = body.insts.iter().find_map(|inst| match inst {
        Inst::ReadStatic { result, data } if result == row => Some(data.index()),
        _ => None,
    })?;
    let Static::Bytes { align: 4096, bytes } = module.statics.get(id)? else {
        return None;
    };
    let row: &[u8; 160] = bytes.as_slice().try_into().ok()?;
    Some(format!(
        "{CALL_PREFIX}{}",
        hirsel_core_ids::hex::encode(&row[96..])
    ))
}

/// Resolve the two SSA definitions at the invoke itself. Row discovery by
/// size alone would also accept unrelated byte strings in the same module.
pub fn bindings(module: &Module) -> Result<Vec<(FuncId, &[u8; 160])>, &'static str> {
    let bad = "protected invoke requires a static row and a direct kernel";
    let mut bindings = Vec::new();
    for body in module.functions.iter().filter_map(|f| f.body.as_ref()) {
        for call in &body.calls {
            let Callee::Runtime(RtOp::ProtectedInvoke { inputs, random }) = call.callee else {
                continue;
            };
            let [Arg::Value(row), Arg::Value(kernel), ..] =
                call.args.get(&body.pools.args).ok_or(bad)?
            else {
                return Err(bad);
            };
            let (mut data, mut code) = (None, None);
            for inst in &body.insts {
                match inst {
                    Inst::ReadStatic { result, data: id } if result == row => data = Some(*id),
                    Inst::FunctionRef { result, function } if result == kernel => {
                        code = Some(*function)
                    }
                    _ => {}
                }
            }
            let Some(Static::Bytes {
                bytes,
                align: 8 | 4096,
            }) = module.statics.get(data.ok_or(bad)?.index())
            else {
                return Err(bad);
            };
            let bytes: &[u8; 160] = bytes.as_slice().try_into().map_err(|_| bad)?;
            if !super::protected::row(bytes, inputs, random) {
                return Err(bad);
            }
            bindings.push((code.ok_or(bad)?, bytes));
        }
    }
    Ok(bindings)
}

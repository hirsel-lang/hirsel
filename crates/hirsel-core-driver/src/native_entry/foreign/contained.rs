//! FFI-15: a contained module's descriptor, its import table and the reverse
//! wrapper through which the engine calls each import's Hirsel target.
use super::*;
use hirsel_core_ir::release_recipe::ContainedImport;
use hirsel_core_layout::abi_layout::contained_v4::{self as v4, Lane};

#[derive(Serialize)]
pub(in crate::native_entry) struct Import {
    namespace: String,
    field: String,
    params: Vec<u8>,
    result: u8,
    requesting: bool,
    target: String,
    /// Whether the target takes the interface's host state first.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    state: bool,
    allocator: bool,
}

impl Import {
    pub(super) fn new(row: &ContainedImport, state: bool, allocator: bool) -> Self {
        Self {
            state: state || allocator,
            allocator,
            namespace: row.namespace.clone(),
            field: row.field.clone(),
            params: row.params.iter().map(|lane| lane.tag()).collect(),
            result: row.result.map_or(v4::RESULT_UNIT, Lane::tag),
            requesting: row.requesting,
            target: row.target.identity.symbol(),
        }
    }

    fn lanes(&self) -> impl Iterator<Item = Lane> + '_ {
        let params = if self.allocator {
            &[v4::LANE_U32; 6][..]
        } else {
            self.params.as_slice()
        };
        params
            .iter()
            .map(|&tag| Lane::from_tag(tag).expect("an admitted lane tag"))
    }

    fn result(&self) -> Option<Lane> {
        if self.allocator {
            Some(Lane::U64)
        } else {
            Lane::from_tag(self.result)
        }
    }
}

/// The module's artifact, in the read-execute segment at 64 KiB, and its
/// descriptor, which points at its import table.
pub(super) fn module_data(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    wrappers: &mut BTreeMap<(String, bool), FuncId>,
    index: usize,
    module: &Contained<'_>,
) -> Result<DataId> {
    let artifact = module
        .artifact
        .ok_or_else(|| format!("contained module {} was not compiled", module.pin))?;
    let signature = object.make_signature();
    let code = object
        .declare_function(
            &format!("hirsel.contained.artifact.{index}"),
            Linkage::Local,
            &signature,
        )
        .map_err(error)?;
    object
        .define_function_bytes(code, 1 << 16, artifact, &[])
        .map_err(error)?;
    let name = data::bytes(
        object,
        None,
        if module.loan_area.is_empty() {
            vec![0]
        } else {
            module.loan_area.as_bytes().to_vec()
        },
        1,
    )?;
    let memory = data::bytes(object, None, module.memory.as_bytes().to_vec(), 1)?;
    let initialize = data::bytes(object, None, module.initialize.as_bytes().to_vec(), 1)?;
    let imports = table(object, unwind, c_abi, wrappers, index, &module.imports)?;
    let mut bytes = vec![0; v4::MODULE_BYTES];
    for (offset, value) in [
        (v4::MODULE_LEN, artifact.len()),
        (v4::MODULE_MEMORY_LEN, module.memory.len()),
        (v4::MODULE_INITIALIZE_LEN, module.initialize.len()),
        (v4::MODULE_LOAN_AREA_LEN, module.loan_area.len()),
        (v4::MODULE_IMPORT_COUNT, module.imports.len()),
    ] {
        bytes[offset..offset + 8].copy_from_slice(&(value as u64).to_le_bytes());
    }
    bytes[v4::MODULE_MODE] = module.mode;
    let heap_base = if let Some(a) = module.allocator {
        bytes.resize(v4::ALLOCATOR_MODULE_BYTES, 0);
        bytes[v4::MODULE_RESERVED] = 1;
        bytes[v4::HEAP_BASE_LEN..v4::HEAP_BASE_LEN + 8]
            .copy_from_slice(&(a.heap_base.len() as u64).to_le_bytes());
        bytes[v4::HEAP_END..v4::HEAP_END + 8].copy_from_slice(&a.end.to_le_bytes());
        for (at, value) in [
            (v4::HEAP_START, a.start),
            (v4::HEAP_ALIGNMENT, a.alignment),
            (
                v4::HEAP_STATE_BYTES,
                hirsel_core_ids::Allocator::STATE_BYTES,
            ),
            (v4::HEAP_SLOT, a.slot),
        ] {
            bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        }
        bytes[v4::HEAP_PLACE_INPUTS] = u8::from(a.place_inputs);
        bytes[v4::HEAP_GROW] = u8::from(a.grow);
        if a.heap_base.is_empty() {
            None
        } else {
            Some(data::bytes(
                object,
                None,
                a.heap_base.as_bytes().to_vec(),
                1,
            )?)
        }
    } else {
        None
    };
    let mut data = DataDescription::new();
    data.define(bytes.into_boxed_slice());
    data.set_align(8);
    if let Some(id) = heap_base {
        let address = object.declare_data_in_data(id, &mut data);
        data.write_data_addr(v4::HEAP_BASE, address, 0);
    }
    let code = object.declare_func_in_data(code, &mut data);
    data.write_function_addr(v4::MODULE_ARTIFACT, code);
    let name = object.declare_data_in_data(name, &mut data);
    data.write_data_addr(v4::MODULE_LOAN_AREA, name, 0);
    for (offset, id) in [
        (v4::MODULE_MEMORY, memory),
        (v4::MODULE_INITIALIZE, initialize),
    ] {
        let global = object.declare_data_in_data(id, &mut data);
        data.write_data_addr(offset, global, 0);
    }
    let operations = object
        .declare_data(
            "hirsel_core_contained_ops_bounded_v4",
            Linkage::Import,
            false,
            false,
        )
        .map_err(error)?;
    let operations = object.declare_data_in_data(operations, &mut data);
    data.write_data_addr(v4::MODULE_OPERATIONS, operations, 0);
    if let Some(imports) = imports {
        let imports = object.declare_data_in_data(imports, &mut data);
        data.write_data_addr(v4::MODULE_IMPORTS, imports, 0);
    }
    define(object, &format!("hirsel.contained.module.{index}"), &data)
}

fn table(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    wrappers: &mut BTreeMap<(String, bool), FuncId>,
    index: usize,
    imports: &[Import],
) -> Result<Option<DataId>> {
    if imports.is_empty() {
        return Ok(None);
    }
    let mut bytes = vec![0; imports.len() * v4::IMPORT_ROW_BYTES];
    let mut addresses = Vec::with_capacity(imports.len());
    for (row, import) in imports.iter().enumerate() {
        let at = row * v4::IMPORT_ROW_BYTES;
        for (offset, value) in [
            (v4::IMPORT_MOD_LEN, import.namespace.len()),
            (v4::IMPORT_FIELD_LEN, import.field.len()),
            (v4::IMPORT_PARAM_COUNT, import.params.len()),
        ] {
            bytes[at + offset..at + offset + 8].copy_from_slice(&(value as u64).to_le_bytes());
        }
        bytes[at + v4::IMPORT_RESULT_TAG] = import.result;
        bytes[at + v4::IMPORT_REQUESTING] = u8::from(import.requesting);
        let mut text = |bytes: &[u8]| {
            data::bytes(
                object,
                None,
                if bytes.is_empty() {
                    vec![0]
                } else {
                    bytes.to_vec()
                },
                1,
            )
        };
        let namespace = text(import.namespace.as_bytes())?;
        let field = text(import.field.as_bytes())?;
        let lanes = text(&import.params)?;
        let key = (import.target.clone(), import.allocator);
        let wrapper = match wrappers.get(&key) {
            Some(&wrapper) => wrapper,
            None => {
                let wrapper = invoke(object, unwind, c_abi, wrappers.len(), import)?;
                wrappers.insert(key, wrapper);
                wrapper
            }
        };
        addresses.push((at, namespace, field, lanes, wrapper));
    }
    let mut data = DataDescription::new();
    data.define(bytes.into_boxed_slice());
    data.set_align(8);
    for (at, namespace, field, lanes, wrapper) in addresses {
        let at = at as u32;
        for (offset, id) in [
            (v4::IMPORT_MOD_PTR, namespace),
            (v4::IMPORT_FIELD_PTR, field),
            (v4::IMPORT_LANES_PTR, lanes),
        ] {
            let global = object.declare_data_in_data(id, &mut data);
            data.write_data_addr(at + offset, global, 0);
        }
        let wrapper = object.declare_func_in_data(wrapper, &mut data);
        data.write_function_addr(at + v4::IMPORT_FN_PTR, wrapper);
    }
    define(object, &format!("hirsel.contained.imports.{index}"), &data).map(Some)
}

fn invoke(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    index: usize,
    import: &Import,
) -> Result<FuncId> {
    let mut context = object.make_context();
    context.func.signature = signature(object, &[I64; 6], Some(I8));
    let id = object
        .declare_function(
            &format!("hirsel.contained.invoke.{index}"),
            Linkage::Local,
            &context.func.signature,
        )
        .map_err(error)?;
    let place = Param::Address {
        place: PlaceTy::Value(Ty::Ptr(hirsel_core_layout::PtRef(0))),
        loan: Loan::Mut,
    };
    let params = (import.state.then_some(place).into_iter())
        .chain([place])
        .chain(
            import
                .lanes()
                .map(|lane| Param::Value(Ty::Scalar(lane.scalar()))),
        )
        .collect();
    let results = import
        .result()
        .filter(|_| !import.requesting)
        .map(|lane| hirsel_core_ir::Result_::Value(Ty::Scalar(lane.scalar())))
        .into_iter()
        .collect();
    let dest = import.requesting.then_some(TypeId(0));
    let target = NativeSignature::foreign(&Signature::new(params, results, dest), object, c_abi);
    let mut frontend = FunctionBuilderContext::new();
    let mut f = Code {
        object,
        b: FunctionBuilder::new(&mut context.func, &mut frontend),
    };
    let entry = f.b.create_block();
    f.b.append_block_params_for_function_params(entry);
    f.b.switch_to_block(entry);
    let [ctx, state, token, words, out, site] = f.b.block_params(entry)[..] else {
        unreachable!("the wrapper takes six words")
    };
    let memory = f.stack(8, 3);
    f.store(token, memory, 0);
    let mut args = vec![ctx];
    let reply = import.result().map(Lane::scalar);
    let request = import
        .requesting
        .then(|| outcome::OutcomeLayout::request(&mut f, reply))
        .transpose()?;
    if let Some((_, dest)) = &request {
        args.push(*dest);
    }
    args.extend(import.state.then_some(state));
    args.push(memory);
    for (lane, index) in import.lanes().zip(0..) {
        let bits = f.load(I64, words, index * 8);
        args.push(from_word(&mut f, bits, scalar_type(lane.scalar())));
    }
    args.push(site);
    let callee = f
        .object
        .declare_function(&import.target, Linkage::Import, &target.clif)
        .map_err(error)?;
    let callee = f.object.declare_func_in_func(callee, f.b.func);
    let call = f.b.ins().call(callee, &args);
    let carriers = f.b.inst_results(call).to_vec();
    let mut values = Vec::new();
    target.unpack(&mut f.b, &carriers, None, |value| values.push(value));
    let status = values.pop().expect("a Hirsel call returns its status");
    let (failed, done) = f.if_nonzero(status);
    f.b.switch_to_block(failed);
    let code = f.b.ins().iconst(I8, i64::from(v4::RECORDED_CAUSE));
    f.b.ins().return_(&[code]);
    f.b.switch_to_block(done);
    if import.allocator {
        use cranelift_codegen::ir::condcodes::IntCC;
        let reply = values[0];
        let tag = f.b.ins().ushr_imm_s(reply, 32);
        let grow = f.b.ins().icmp_imm_s(IntCC::Equal, tag, 1);
        let (request, offset) = f.if_nonzero(grow);
        f.b.switch_to_block(request);
        let pages = f.b.ins().ireduce(I32, reply);
        let pages = f.b.ins().uextend(I64, pages);
        f.store(pages, out, 0);
        let status = f.b.ins().iconst(I8, i64::from(v4::REQUEST_GROW));
        f.b.ins().return_(&[status]);
        f.b.switch_to_block(offset);
    }
    if let Some((layout, dest)) = request {
        layout.respond(&mut f, dest, out, reply);
    } else if let Some(&value) = values.first() {
        let word = as_word(&mut f, value);
        f.store(word, out, 0);
    }
    let code = f.b.ins().iconst(I8, i64::from(v4::OK));
    f.b.ins().return_(&[code]);
    f.b.seal_all_blocks();
    f.b.finalize(f.object.target_config());
    unwind.define(object, id, &mut context).map_err(error)?;
    Ok(id)
}

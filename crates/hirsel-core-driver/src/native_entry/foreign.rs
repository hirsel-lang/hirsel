//! One shared pair of Abi adapters: Hirsel slot -> runtime -> System V C.
//! Each C thunk sees real typed parameters while the runtime only handles words.
use super::*;
use crate::foreign_archive::LinkArchives;
use crate::foreign_header::{Abi, Argument, Return};
use cranelift_codegen::ir::{AbiParam, InstBuilder, MemFlagsData, Value};
use hirsel_core_ir::release_recipe::ForeignLeaf;
use hirsel_core_ir::{Loan, Param, PlaceTy, Signature, TypeId};
use hirsel_core_layout::abi_layout::{self as abi, contained_v4 as v4};
use hirsel_core_layout::{Body, CAbi, Carried, Case, Field, FieldTy, Repr, Scalar, Shape, Ty};
use hirsel_cranelift::core::{NativeSignature, c_param};
use std::collections::BTreeMap;

mod contained;
mod outcome;

#[derive(Serialize)]
pub(super) struct Function<'a> {
    hirsel_symbol: String,
    c_symbol: String,
    header: &'a str,
    /// FFI-12: the contained interface's host state, which the slot takes
    /// after `Foreign` and lends to the import targets.
    #[serde(skip_serializing_if = "Option::is_none")]
    state: Option<&'a str>,
    interface: u32,
    /// The contained module (FFI-12) whose export `c_symbol` this calls.
    /// Absent from a native function's encoding, which keeps its link key.
    #[serde(skip_serializing_if = "Option::is_none")]
    contained: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    byte_result: Option<hirsel_core_ids::ByteResult>,
}

/// A contained module the entry object holds: its pin, loan-area export name
/// and import bindings enter the plan, its artifact (FFI-15) follows from the pin.
#[derive(Serialize)]
pub(super) struct Contained<'a> {
    abi: u8,
    pin: String,
    loan_area: String,
    allocator: Option<&'a hirsel_core_ids::Allocator>,
    mode: u8,
    memory: String,
    initialize: String,
    binding: String,
    imports: Vec<contained::Import>,
    #[serde(skip)]
    artifact: Option<&'a [u8]>,
}

impl<'a> Function<'a> {
    pub(super) fn collect(
        leaves: impl IntoIterator<Item = &'a ForeignLeaf>,
        archives: Option<&'a LinkArchives>,
    ) -> (Vec<Self>, Vec<u8>, Vec<Contained<'a>>) {
        let mut modules = Vec::new();
        let mut functions = Vec::new();
        let mut pins = Vec::new();
        for leaf in leaves {
            let contained = leaf.wasm().map(|module| {
                let table = leaf.imports().expect("contained table");
                let binding = &table.binding;
                let digest = table.digest(&leaf.symbols);
                modules.push(Contained {
                    abi: v4::VERSION,
                    pin: module.hash.to_string(),
                    loan_area: binding.allocator(&leaf.symbols),
                    allocator: binding.host_allocator.as_ref(),
                    mode: binding.instances as u8,
                    memory: binding.memory_name().to_owned(),
                    initialize: if binding.initialize.is_empty() {
                        "_initialize".into()
                    } else {
                        binding.initialize.clone()
                    },
                    binding: digest.to_string(),
                    imports: (leaf.imports().into_iter())
                        .flat_map(|table| {
                            let state = table.state.is_some();
                            table.rows.iter().enumerate().map(move |(i, row)| {
                                contained::Import::new(
                                    row,
                                    state,
                                    binding
                                        .host_allocator
                                        .as_ref()
                                        .is_some_and(|a| a.slot as usize == i),
                                )
                            })
                        })
                        .collect(),
                    artifact: archives.and_then(|archives| archives.artifact(module.hash, digest)),
                });
                modules.len() - 1
            });
            let interface = if contained.is_none() {
                pins.push(leaf.thread() as u8);
                if leaf.thread() == hirsel_core_ids::ForeignThread::Any {
                    0
                } else {
                    u32::try_from(pins.len()).expect("foreign interface count fits u32")
                }
            } else {
                0
            };
            functions.extend(leaf.functions.iter().map(|function| Self {
                hirsel_symbol: function.identity.symbol(),
                c_symbol: leaf.imports().map_or_else(
                    || format!("{}{}", leaf.symbols, function.identity.definition.0.name),
                    |t| {
                        t.binding
                            .symbol(&leaf.symbols, &function.identity.definition.0.name)
                    },
                ),
                byte_result: leaf.imports().and_then(|table| {
                    table
                        .binding
                        .byte_result(&function.identity.definition.0.name)
                }),
                header: &function.header,
                state: leaf.imports().and_then(|table| table.state.as_deref()),
                interface,
                contained,
            }));
        }
        (functions, pins, modules)
    }
}

/// The engine a link's reached foreign leaves need, before a plan exists:
/// contained exactly when one of them is a contained module.
pub(crate) fn reached_engine<'a>(
    leaves: impl IntoIterator<Item = &'a hirsel_core_ir::release_recipe::ForeignLeaf>,
) -> super::Engine {
    match leaves.into_iter().any(|leaf| leaf.wasm().is_some()) {
        true => super::Engine::Contained,
        false => super::Engine::Base,
    }
}

pub(super) fn engine(modules: &[Contained<'_>]) -> super::Engine {
    match modules.is_empty() {
        true => super::Engine::Base,
        false => super::Engine::Contained,
    }
}

#[derive(Clone, Copy)]
enum Runtime {
    Foreign,
    Contained,
}

#[derive(Clone, Copy)]
enum Route {
    Native(FuncId),
    Contained(DataId),
}

pub(super) fn emit(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    functions: &[Function<'_>],
    modules: &[Contained<'_>],
) -> Result<bool> {
    let mut wrappers = BTreeMap::new();
    let modules = modules
        .iter()
        .enumerate()
        .map(|(index, module)| {
            contained::module_data(object, unwind, c_abi, &mut wrappers, index, module)
        })
        .collect::<Result<Vec<_>>>()?;
    let mut entries = Vec::with_capacity(functions.len());
    let mut kinds = BTreeMap::new();
    let mut pending = Vec::new();
    let mut waits = false;
    for (index, function) in functions.iter().enumerate() {
        let parsed = Abi::parse(
            function.header,
            function.contained.is_some(),
            function.state,
        )
        .ok_or("invalid checked foreign header")?;
        let route = match function.contained {
            None => Route::Native(thunk(
                object,
                unwind,
                c_abi,
                &function.c_symbol,
                index,
                &parsed,
            )?),
            Some(module) => Route::Contained(modules[module]),
        };
        let mut release = false;
        for argument in parsed.arguments() {
            if let Argument::Handle {
                kind,
                release: true,
            } = argument
            {
                let id = match route {
                    Route::Native(thunk) => {
                        kind_data(object, index, thunk, parsed.waits, function.interface)?
                    }
                    Route::Contained(_) => {
                        let id = object
                            .declare_data(
                                &format!("hirsel.foreign.kind.{index}"),
                                Linkage::Local,
                                false,
                                false,
                            )
                            .map_err(error)?;
                        pending.push((id, index));
                        id
                    }
                };
                if kinds.insert(kind, id).is_some() {
                    return Err(format!("FFI-5: two releases for {kind}"));
                }
                release = true;
            }
        }
        waits |= parsed.waits && function.interface == 0 && function.contained.is_none();
        entries.push((function, parsed, route, release));
    }
    let mut calls = Vec::with_capacity(entries.len());
    for (index, (function, parsed, route, release)) in entries.into_iter().enumerate() {
        let (descriptor, runtime) = match route {
            Route::Native(thunk) => (
                descriptor(
                    object,
                    index,
                    &parsed,
                    thunk,
                    release,
                    function.interface,
                    &kinds,
                )?,
                Runtime::Foreign,
            ),
            Route::Contained(module) if matches!(parsed.result, Return::Instance(_)) => {
                (module, Runtime::Contained)
            }
            Route::Contained(module) => (
                contained_call(object, index, function, &parsed, module, release, &kinds)?,
                Runtime::Contained,
            ),
        };
        calls.push(descriptor);
        slot(
            object,
            unwind,
            c_abi,
            &function.hirsel_symbol,
            &parsed,
            descriptor,
            runtime,
        )?;
    }
    for (id, index) in pending {
        contained_kind(object, id, calls[index])?;
    }
    Ok(waits)
}

/// A contained kind: never entered through its thunk, released by the
/// runtime through `release`, its module's release call.
fn contained_kind(object: &mut ObjectModule, id: DataId, release: DataId) -> Result<()> {
    let mut data = DataDescription::new();
    data.define(vec![0; abi::FOREIGN_KIND_BYTES].into_boxed_slice());
    data.set_align(8);
    let signature = signature(object, &[I64], Some(I64));
    let thunk = object
        .declare_function("hirsel_core_contained_thunk", Linkage::Import, &signature)
        .map_err(error)?;
    let thunk = object.declare_func_in_data(thunk, &mut data);
    data.write_function_addr(abi::FOREIGN_KIND_RELEASE, thunk);
    let release = object.declare_data_in_data(release, &mut data);
    data.write_data_addr(abi::FOREIGN_KIND_CONTAINED, release, 0);
    object.define_data(id, &data).map_err(error)
}

fn scalar_argument_type(scalar: Scalar) -> u8 {
    match scalar {
        Scalar::Bool | Scalar::U8 => abi::CONTAINED_ARG_U8,
        Scalar::U16 => abi::CONTAINED_ARG_U16,
        Scalar::Char | Scalar::U32 => abi::CONTAINED_ARG_U32,
        Scalar::I8 => abi::CONTAINED_ARG_I8,
        Scalar::I16 => abi::CONTAINED_ARG_I16,
        Scalar::I32 => abi::CONTAINED_ARG_I32,
        Scalar::I64 | Scalar::U64 => abi::CONTAINED_ARG_I64,
        Scalar::F32 => abi::CONTAINED_ARG_F32,
        Scalar::F64 => abi::CONTAINED_ARG_F64,
    }
}

/// FFI-12's packed argument type, with the element's scalar tag for a loan.
fn argument_type(argument: Argument<'_>) -> [u8; 2] {
    match argument {
        Argument::Scalar(scalar) => [scalar_argument_type(scalar), 0],
        Argument::List { element, mutable } => [
            if mutable {
                abi::CONTAINED_ARG_MUT
            } else {
                abi::CONTAINED_ARG_VIEW
            },
            scalar_argument_type(element),
        ],
        Argument::Handle { .. } => [abi::CONTAINED_ARG_HANDLE, 0],
        Argument::Dir => unreachable!("a contained header admits no Dir"),
    }
}

#[allow(clippy::too_many_arguments)]
fn contained_call(
    object: &mut ObjectModule,
    index: usize,
    function: &Function<'_>,
    parsed: &Abi<'_>,
    module: DataId,
    release: bool,
    kinds: &BTreeMap<&str, DataId>,
) -> Result<DataId> {
    let count = parsed.arguments().count();
    let params = parameters(object, index, parsed, kinds)?;
    let types: Vec<u8> = parsed.arguments().flat_map(argument_type).collect();
    let types = data::bytes(
        object,
        None,
        if types.is_empty() { vec![0] } else { types },
        1,
    )?;
    let name = data::bytes(object, None, function.c_symbol.as_bytes().to_vec(), 1)?;
    if matches!(parsed.result, Return::Bytes) != function.byte_result.is_some() {
        return Err("unmatched contained byte result".into());
    }
    let mut bytes = vec![0; v4::CALL_BYTES];
    if let Some(result) = function.byte_result {
        use hirsel_core_ids::PackedLayout;
        bytes.resize(v4::BYTE_CALL_BYTES, 0);
        bytes[v4::CALL_MAX_BYTES..v4::CALL_MAX_BYTES + 4]
            .copy_from_slice(&result.max_bytes.to_le_bytes());
        let offset = match result.layout {
            PackedLayout::OffsetLow => 0,
            PackedLayout::LengthLow => 32,
        };
        bytes[v4::CALL_OFFSET_SHIFT] = offset;
        bytes[v4::CALL_LENGTH_SHIFT] = 32 - offset;
    }
    bytes[v4::CALL_NAME_LEN..v4::CALL_NAME_LEN + 8]
        .copy_from_slice(&(function.c_symbol.len() as u64).to_le_bytes());
    bytes[v4::CALL_COUNT..v4::CALL_COUNT + 8].copy_from_slice(&(count as u64).to_le_bytes());
    bytes[v4::CALL_RESULT] = match parsed.result {
        Return::Instance(_) => unreachable!("host operation"),
        Return::Bytes => v4::RESULT_BYTES,
        Return::Unit => abi::CONTAINED_RESULT_UNIT,
        Return::Scalar(Scalar::I64 | Scalar::U64) => abi::CONTAINED_RESULT_I64,
        Return::Scalar(Scalar::F32) => abi::CONTAINED_RESULT_F32,
        Return::Scalar(Scalar::F64) => abi::CONTAINED_RESULT_F64,
        Return::Scalar(_) => abi::CONTAINED_RESULT_I32,
        Return::New(_) => abi::CONTAINED_RESULT_NEW,
    };
    bytes[v4::CALL_RELEASE] = u8::from(release);
    let mut data = DataDescription::new();
    data.define(bytes.into_boxed_slice());
    data.set_align(8);
    for (offset, id) in [
        (v4::CALL_MODULE, module),
        (v4::CALL_NAME, name),
        (v4::CALL_PARAMETERS, params),
        (v4::CALL_TYPES, types),
    ] {
        let global = object.declare_data_in_data(id, &mut data);
        data.write_data_addr(offset, global, 0);
    }
    if let Return::New(kind) = parsed.result {
        let id = *kinds
            .get(kind)
            .ok_or_else(|| format!("FFI-5: no reached release for {kind}"))?;
        let global = object.declare_data_in_data(id, &mut data);
        data.write_data_addr(v4::CALL_NEW, global, 0);
    }
    define(object, &format!("hirsel.contained.call.{index}"), &data)
}

fn kind_data(
    object: &mut ObjectModule,
    index: usize,
    thunk: FuncId,
    waits: bool,
    interface: u32,
) -> Result<DataId> {
    let mut bytes = vec![0; abi::FOREIGN_KIND_BYTES];
    bytes[abi::FOREIGN_KIND_WAITS] = u8::from(waits);
    bytes[abi::FOREIGN_KIND_INTERFACE..][..4].copy_from_slice(&interface.to_le_bytes());
    let mut data = DataDescription::new();
    data.define(bytes.into_boxed_slice());
    data.set_align(8);
    let function = object.declare_func_in_data(thunk, &mut data);
    data.write_function_addr(abi::FOREIGN_KIND_RELEASE, function);
    define(object, &format!("hirsel.foreign.kind.{index}"), &data)
}

fn descriptor(
    object: &mut ObjectModule,
    index: usize,
    parsed: &Abi<'_>,
    thunk: FuncId,
    release: bool,
    interface: u32,
    kinds: &BTreeMap<&str, DataId>,
) -> Result<DataId> {
    let count = parsed.arguments().count();
    let params = parameters(object, index, parsed, kinds)?;
    let mut bytes = vec![0; abi::FOREIGN_CALL_BYTES];
    bytes[abi::FOREIGN_CALL_COUNT..abi::FOREIGN_CALL_COUNT + 8]
        .copy_from_slice(&(count as u64).to_le_bytes());
    bytes[abi::FOREIGN_CALL_RESULT] = match parsed.result {
        Return::Scalar(Scalar::F32) => abi::FOREIGN_RESULT_F32,
        Return::Scalar(Scalar::F64) => abi::FOREIGN_RESULT_F64,
        _ => 0,
    };
    bytes[abi::FOREIGN_CALL_WAITS] = u8::from(parsed.waits);
    bytes[abi::FOREIGN_CALL_RELEASE] = u8::from(release);
    bytes[abi::FOREIGN_CALL_INTERFACE..][..4].copy_from_slice(&interface.to_le_bytes());
    let mut data = DataDescription::new();
    data.define(bytes.into_boxed_slice());
    data.set_align(8);
    let function = object.declare_func_in_data(thunk, &mut data);
    data.write_function_addr(abi::FOREIGN_CALL_THUNK, function);
    let params = object.declare_data_in_data(params, &mut data);
    data.write_data_addr(abi::FOREIGN_CALL_PARAMETERS, params, 0);
    if let Return::New(kind) = parsed.result {
        let id = *kinds
            .get(kind)
            .ok_or_else(|| format!("FFI-5: no reached release for {kind}"))?;
        let global = object.declare_data_in_data(id, &mut data);
        data.write_data_addr(abi::FOREIGN_CALL_NEW, global, 0);
    }
    define(object, &format!("hirsel.foreign.call.{index}"), &data)
}

/// FFI-6's parameter rows: each handle's kind and each `Dir` flag.
fn parameters(
    object: &mut ObjectModule,
    index: usize,
    parsed: &Abi<'_>,
    kinds: &BTreeMap<&str, DataId>,
) -> Result<DataId> {
    let count = parsed.arguments().count();
    let mut parameters = vec![0; count.max(1) * abi::FOREIGN_PARAMETER_BYTES];
    for (index, argument) in parsed.arguments().enumerate() {
        parameters[index * abi::FOREIGN_PARAMETER_BYTES + abi::FOREIGN_PARAMETER_DIR] =
            u8::from(matches!(argument, Argument::Dir));
    }
    let mut data = DataDescription::new();
    data.define(parameters.into_boxed_slice());
    data.set_align(8);
    for (word, argument) in parsed.arguments().enumerate() {
        if let Argument::Handle { kind, .. } = argument {
            let id = *kinds
                .get(kind)
                .ok_or_else(|| format!("FFI-5: no reached release for {kind}"))?;
            let global = object.declare_data_in_data(id, &mut data);
            data.write_data_addr((word * abi::FOREIGN_PARAMETER_BYTES) as u32, global, 0);
        }
    }
    define(object, &format!("hirsel.foreign.parameters.{index}"), &data)
}

fn define(object: &mut ObjectModule, name: &str, data: &DataDescription) -> Result<DataId> {
    let id = object
        .declare_data(name, Linkage::Local, false, false)
        .map_err(error)?;
    object.define_data(id, data).map_err(error)?;
    Ok(id)
}

fn thunk(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    name: &str,
    index: usize,
    parsed: &Abi<'_>,
) -> Result<FuncId> {
    let mut context = object.make_context();
    context.func.signature = signature(object, &[I64], Some(I64));
    let id = object
        .declare_function(
            &format!("hirsel.foreign.thunk.{index}"),
            Linkage::Local,
            &context.func.signature,
        )
        .map_err(error)?;
    let mut frontend = FunctionBuilderContext::new();
    let mut f = Code {
        object,
        b: FunctionBuilder::new(&mut context.func, &mut frontend),
    };
    let entry = f.b.create_block();
    f.b.append_block_params_for_function_params(entry);
    f.b.switch_to_block(entry);
    let words = f.b.block_params(entry)[0];
    let mut c_signature = f.object.make_signature();
    let mut params = Vec::new();
    let mut float_loans = Vec::new();
    for (index, argument) in parsed.arguments().enumerate() {
        let offset = (index * 16) as i32;
        match argument {
            Argument::Scalar(s) => {
                c_signature.params.push(c_param(c_abi, Ty::Scalar(s)));
                params.push(f.load(scalar_type(s), words, offset));
            }
            Argument::List { element, mutable } => {
                c_signature
                    .params
                    .extend([AbiParam::new(I64), AbiParam::new(I64)]);
                let address = f.load(I64, words, offset);
                let len = f.load(I64, words, offset + 8);
                params.extend([address, len]);
                if mutable && matches!(element, Scalar::F32 | Scalar::F64) {
                    float_loans.push((address, len, element));
                }
            }
            Argument::Handle { .. } => {
                c_signature.params.push(AbiParam::new(I64));
                params.push(f.load(I64, words, offset + 8));
            }
            Argument::Dir => {
                c_signature
                    .params
                    .extend([AbiParam::new(I32), AbiParam::new(I32)]);
                for at in [offset, offset + 8] {
                    let value = f.load(I64, words, at);
                    params.push(f.b.ins().ireduce(I32, value));
                }
            }
        }
    }
    c_signature.returns.extend(match parsed.result {
        Return::Instance(_) => unreachable!("host operation"),
        Return::Bytes => unreachable!("contained result"),
        Return::Unit => None,
        Return::Scalar(s) => Some(c_param(c_abi, Ty::Scalar(s))),
        Return::New(_) => Some(AbiParam::new(I64)),
    });
    let native = f
        .object
        .declare_function(name, Linkage::Import, &c_signature)
        .map_err(error)?;
    let native = f.object.declare_func_in_func(native, f.b.func);
    let call = f.b.ins().call(native, &params);
    let result = f.b.inst_results(call).first().copied();
    for (address, len, element) in float_loans {
        let size = f.constant(element.size());
        f.void_call("hirsel_core_foreign_deliver_float", &[address, len, size])?;
    }
    let word = match result {
        Some(value) => as_word(&mut f, value),
        None => f.constant(0),
    };
    f.b.ins().return_(&[word]);
    f.b.seal_all_blocks();
    f.b.finalize(f.object.target_config());
    unwind.define(object, id, &mut context).map_err(error)?;
    Ok(id)
}

fn slot(
    object: &mut ObjectModule,
    unwind: &mut Unwind,
    c_abi: CAbi,
    name: &str,
    parsed: &Abi<'_>,
    descriptor: DataId,
    runtime: Runtime,
) -> Result<()> {
    let address = |loan| Param::Address {
        place: PlaceTy::Value(Ty::Ptr(hirsel_core_layout::PtRef(0))),
        loan,
    };
    let state = parsed.state.map(|_| address(Loan::Mut));
    let params = std::iter::once(Param::Value(Ty::Scalar(Scalar::U64)))
        .chain(parsed.instance.then(|| address(Loan::Mut)))
        .chain(state)
        .chain(parsed.arguments().map(|arg| match arg {
            Argument::Scalar(s) => Param::Value(Ty::Scalar(s)),
            Argument::Handle { .. } | Argument::Dir => Param::Value(Ty::Scalar(Scalar::U64)),
            Argument::List { mutable, .. } => address(if mutable { Loan::Mut } else { Loan::View }),
        }))
        .collect();
    let (results, dest) = match parsed.result {
        _ if matches!(runtime, Runtime::Contained) => (vec![], Some(TypeId(0))),
        Return::Unit => (vec![], None),
        Return::Scalar(s) => (vec![hirsel_core_ir::Result_::Value(Ty::Scalar(s))], None),
        Return::Bytes | Return::New(_) | Return::Instance(_) => (vec![], Some(TypeId(0))),
    };
    let sig = NativeSignature::foreign(&Signature::new(params, results, dest), object, c_abi);
    let mut context = object.make_context();
    context.func.signature = sig.clif.clone();
    let id = object
        .declare_function(name, Linkage::Export, &context.func.signature)
        .map_err(error)?;
    let mut frontend = FunctionBuilderContext::new();
    let mut f = Code {
        object,
        b: FunctionBuilder::new(&mut context.func, &mut frontend),
    };
    let entry = f.b.create_block();
    f.b.append_block_params_for_function_params(entry);
    f.b.switch_to_block(entry);
    let incoming = f.b.block_params(entry).to_vec();
    let ctx = incoming[0];
    let site = *incoming.last().unwrap();
    let words = f.stack(
        u32::try_from(parsed.arguments().count().max(1) * 16).map_err(error)?,
        3,
    );
    let after_grant = 2 + usize::from(dest.is_some());
    // A mutable resource operand borrows the slot holding its block pointer.
    let instance = parsed
        .instance
        .then(|| f.load(I64, incoming[after_grant], 0));
    let state_at = after_grant + usize::from(parsed.instance);
    let state = state.map(|_| incoming[state_at]);
    let first = state_at + usize::from(state.is_some());
    for (index, (arg, value)) in parsed
        .arguments()
        .zip(incoming[first..].iter().copied())
        .enumerate()
    {
        let offset = (index * 16) as i32;
        match arg {
            Argument::List { .. } => {
                let ptr = f.load(I64, value, 0);
                let len = f.load(I64, value, 8);
                let empty = f
                    .object
                    .declare_data("hirsel_core_foreign_empty", Linkage::Import, false, false)
                    .map_err(error)?;
                let empty = f.address(empty);
                let pointer = f.b.ins().select(len, ptr, empty);
                f.store(pointer, words, offset);
                f.store(len, words, offset + 8);
            }
            _ => {
                let word = as_word(&mut f, value);
                f.store(word, words, offset);
            }
        }
    }
    let instantiate = matches!(parsed.result, Return::Instance(_));
    let result = f.stack(
        if instantiate {
            v4::INSTANCE_BYTES as u32
        } else if matches!(parsed.result, Return::Bytes) {
            24
        } else {
            8
        },
        3,
    );
    if matches!(runtime, Runtime::Foreign) {
        let zero = f.constant(0);
        f.store(zero, result, 0);
    }
    let descriptor = f.address(descriptor);
    let status = match runtime {
        Runtime::Foreign => f.value_call(
            "hirsel_core_foreign_call",
            I8,
            &[ctx, descriptor, words, result, site],
        )?,
        Runtime::Contained if instantiate => {
            f.value_call(v4::INSTANTIATE_SYMBOL, I8, &[ctx, descriptor, result, site])?
        }
        Runtime::Contained => {
            let null = f.constant(0);
            let args = [
                ctx,
                descriptor,
                state.unwrap_or(null),
                instance.unwrap_or(null),
                words,
                result,
                site,
            ];
            f.value_call(v4::CALL_SYMBOL, I8, &args)?
        }
    };
    if matches!(runtime, Runtime::Contained) {
        outcome::deliver(
            &mut f,
            parsed.result,
            incoming[1],
            status,
            result,
            [ctx, descriptor, site],
        )?;
    } else {
        let bits = f.load(I64, result, 0);
        match parsed.result {
            Return::Instance(_) => unreachable!("host operation"),
            Return::Bytes => unreachable!("contained result"),
            Return::Unit => sig.return_(&mut f.b, &[status], None),
            Return::Scalar(s) => {
                let value = from_word(&mut f, bits, scalar_type(s));
                sig.return_(&mut f.b, &[value, status], None);
            }
            Return::New(_) => {
                let (failed, done) = f.if_nonzero(status);
                f.b.switch_to_block(failed);
                sig.return_(&mut f.b, &[status], None);
                f.b.switch_to_block(done);
                outcome::option(&mut f, incoming[1], bits)?;
                sig.return_(&mut f.b, &[status], None);
            }
        }
    }
    f.b.seal_all_blocks();
    f.b.finalize(f.object.target_config());
    unwind.define(object, id, &mut context).map_err(error)
}

fn scalar_type(scalar: Scalar) -> ir::Type {
    match scalar {
        Scalar::F32 => ir::types::F32,
        Scalar::F64 => ir::types::F64,
        _ => ir::Type::int((scalar.size() * 8) as u16).unwrap(),
    }
}

fn as_word(f: &mut Code<'_, '_>, value: Value) -> Value {
    let ty = f.b.func.dfg.value_type(value);
    let value = if ty.is_float() {
        f.b.ins().bitcast(
            ir::Type::int(ty.bits() as u16).unwrap(),
            MemFlagsData::new(),
            value,
        )
    } else {
        value
    };
    if ty == I64 || ty == ir::types::F64 {
        value
    } else {
        f.b.ins().uextend(I64, value)
    }
}

fn from_word(f: &mut Code<'_, '_>, bits: Value, ty: ir::Type) -> Value {
    let value = if ty.bits() < 64 {
        f.b.ins()
            .ireduce(ir::Type::int(ty.bits() as u16).unwrap(), bits)
    } else {
        bits
    };
    if ty.is_float() {
        f.b.ins().bitcast(ty, MemFlagsData::new(), value)
    } else {
        value
    }
}

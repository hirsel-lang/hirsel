//! Ahead-of-time native lowering of the linked Compute program. Offsets in
//! guest data stay 32-bit. Only the generated host boundary owns pointers.
use super::CallGraph;
use function::Func;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
#[cfg(test)]
use wasmparser::FunctionBody;
use wasmparser::{DataKind, ElementItems, ElementKind, Operator, Parser, Payload, ValType};

mod abi;
mod function;
mod memory;
mod scalar;
mod simd;

type Result<T> = std::result::Result<T, String>;

#[derive(Default)]
struct Module {
    types: Vec<wasmparser::FuncType>,
    funcs: Vec<u32>,
    globals: Vec<ValType>,
    table: Vec<Option<u32>>,
    memory_bytes: u64,
    recursive: Vec<u32>,
}

fn ty(t: ValType) -> &'static str {
    match t {
        ValType::I32 => "i32",
        ValType::I64 => "i64",
        ValType::F32 => "float",
        ValType::F64 => "double",
        ValType::V128 => "<16 x i8>",
        ValType::Ref(_) => unreachable!("references excluded by Compute admission"),
    }
}

// Widen before checking. In particular 0xffffffff + 1 must not alias byte 0.
fn address(f: &mut Func<'_>, base: String, offset: u64, width: u64) -> String {
    let base = f.value(format!("zext i32 {base} to i64"));
    let start = f.value(format!("add i64 {base}, {offset}"));
    let end = f.value(format!("add i64 {start}, {width}"));
    let valid = f.value(format!("icmp ule i64 {end}, {}", f.module.memory_bytes));
    f.guard(valid);
    f.value(format!("getelementptr i8, ptr %mem, i64 {start}"))
}

fn marker(out: &mut String, id: usize) {
    writeln!(
        out,
        "  call void (i64, i32, ...) @llvm.experimental.stackmap(i64 {id}, i32 0)"
    )
    .unwrap();
}

fn placement(expr: &wasmparser::ConstExpr<'_>) -> Result<u32> {
    super::compute::address(expr)?.ok_or_else(|| "expected a constant arena offset".into())
}

#[derive(Default)]
struct Initial<'a> {
    globals: Vec<u32>,
    data: Vec<(u32, &'a [u8])>,
    exports: BTreeMap<&'a str, u32>,
}

/// Keep the checked graph alongside the IR for final machine stack admission.
pub fn lower(
    image: &[u8],
    pages: u32,
    descriptor: &[u8],
    symbol: &str,
    private_memory: bool,
) -> Result<(String, CallGraph)> {
    if !symbol.starts_with("hirsel_compute_v2_")
        || !symbol
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err("invalid Compute product name".into());
    }
    let mut graph = super::check_compute_abi(image, pages)?;
    let mut module = Module {
        memory_bytes: u64::from(pages) << 16,
        recursive: graph.native_recursion()?,
        ..Module::default()
    };
    if module.memory_bytes < 40 {
        return Err("missing control memory".into());
    }
    let mut init = Initial::default();
    let mut table_size = 0;
    let mut declarations = BTreeSet::new();
    declarations.insert("declare void @llvm.memset.p0.i64(ptr, i8, i64, i1 immarg)".into());
    let mut ir = String::new();
    let mut index = 0;
    let error = |e: wasmparser::BinaryReaderError| e.to_string();
    for payload in Parser::new(0).parse_all(image) {
        match payload.map_err(error)? {
            Payload::TypeSection(types) => {
                module.types = types
                    .into_iter_err_on_gc_types()
                    .collect::<std::result::Result<_, _>>()
                    .map_err(error)?
            }
            Payload::FunctionSection(funcs) => {
                module.funcs = funcs
                    .into_iter()
                    .collect::<std::result::Result<_, _>>()
                    .map_err(error)?
            }
            Payload::GlobalSection(globals) => {
                for g in globals {
                    let g = g.map_err(error)?;
                    init.globals.push(placement(&g.init_expr)?);
                    module.globals.push(g.ty.content_type);
                }
            }
            Payload::ExportSection(exports) => {
                for export in exports {
                    let e = export.map_err(error)?;
                    init.exports.insert(e.name, e.index);
                }
            }
            Payload::TableSection(tables) => {
                for table in tables {
                    table_size = table.map_err(error)?.ty.initial;
                }
            }
            Payload::ElementSection(elements) => {
                for elem in elements {
                    let elem = elem.map_err(error)?;
                    let (ElementKind::Active { offset_expr, .. }, ElementItems::Functions(items)) =
                        (elem.kind, elem.items)
                    else {
                        return Err("unsupported table initializer".into());
                    };
                    let start = placement(&offset_expr)? as usize;
                    let end = start + items.count() as usize;
                    // The linker emits a dense table. Do not expand an untrusted
                    // sparse initialization proportional to a 32-bit offset.
                    if end as u64 > table_size || end > image.len() {
                        return Err("invalid Compute table extent".into());
                    }
                    module.table.resize(module.table.len().max(end), None);
                    for (slot, item) in module.table[start..end].iter_mut().zip(items) {
                        *slot = Some(item.map_err(error)?);
                    }
                }
            }
            Payload::DataSection(data) => {
                for d in data {
                    let d = d.map_err(error)?;
                    let DataKind::Active { offset_expr, .. } = d.kind else {
                        return Err("passive Compute segment".into());
                    };
                    let base = placement(&offset_expr)?;
                    if u64::from(base) + d.data.len() as u64 > module.memory_bytes {
                        return Err("initial data exceeds Compute arena".into());
                    }
                    init.data.push((base, d.data));
                }
            }
            Payload::CodeSectionEntry(body) => {
                ir.push_str(&function::emit(&module, index, body, &mut declarations)?);
                index += 1;
            }
            _ => {}
        }
    }
    for declaration in declarations {
        writeln!(ir, "{declaration}").unwrap();
    }
    let n = module.funcs.len();
    write!(ir, "@llvm.compiler.used = appending global [{n} x ptr] [").unwrap();
    for i in 0..n {
        if i != 0 {
            ir.push_str(", ");
        }
        write!(ir, "ptr @f{i}").unwrap();
    }
    ir.push_str("], section \"llvm.metadata\"\n");
    abi::emit(&mut ir, &module, &init, descriptor, symbol, private_memory);
    Ok((ir, graph))
}

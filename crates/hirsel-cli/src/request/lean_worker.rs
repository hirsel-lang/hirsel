use hirsel_core_driver::{CheckProduct, CheckRequest, Driver, LibraryInput, Meter};
use hirsel_core_ids::DefPath;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ir::{Body as IrBody, Callee, Inst, Module, Param as IrParam, RtOp};
use hirsel_core_layout::Body as ShapeBody;
use hirsel_core_syntax::{Item, NodeId, NodeKind as K};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;
use std::sync::{Arc, LazyLock};

type R<T> = Result<T, String>;
macro_rules! bail {
    ($($t:tt)*) => { return Err(format!($($t)*)) };
}

#[path = "lean/audit.rs"]
mod audit;
#[path = "lean/coreir.rs"]
mod coreir;
#[path = "lean/expr_worker.rs"]
mod expr;
#[path = "lean/probe.rs"]
mod probe;
#[path = "lean/projection.rs"]
mod projection;
#[path = "lean/snapshot.rs"]
mod snapshot;
#[path = "lean/stmt_worker.rs"]
mod stmt;
#[cfg(test)]
#[path = "lean/tests.rs"]
mod tests;

use hirsel_cli_args::{LeanOption as Opt, Request};
use projection::*;

type ExtractProgram = dyn Fn(Vec<u8>) -> R<Vec<u8>> + Send + Sync;

fn call_extract<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> R<T> {
    static PROGRAM: LazyLock<R<Box<ExtractProgram>>> = LazyLock::new(|| {
        Ok(Box::new(hirsel_core_eval::validate::prepare_program(
            "hirsel.lean-extract.v1",
            include_bytes!(concat!("../../lean-extract.", "ir")),
            include_bytes!(concat!("../../lean-extract.", "digest")),
        )?))
    });
    let program = PROGRAM.as_ref().map_err(Clone::clone)?;
    let bytes = encode_fixed(&input).map_err(|e| e.to_string())?;
    read_fixed(&program(bytes)?).map_err(|e| e.to_string())
}

fn mangle(name: &str) -> String {
    call_extract((0u8, name)).expect("sealed lean extract mangle")
}

fn check(
    compiler: hirsel_core_ids::CompilerIdentity,
    inputs: &Path,
    store: &Path,
) -> R<Arc<CheckProduct>> {
    let manifest = inputs
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let inputs = serde_json::from_slice(&std::fs::read(inputs).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let product = Driver::new(compiler)
        .check(
            CheckRequest {
                manifest: Some(manifest.to_owned()),
                inputs,
                store: store.to_owned(),
                library: LibraryInput::Sources,
                entry: None,
            },
            &mut Meter::new(false),
        )
        .map_err(|e| e.to_string())?;
    if let Some(first) = product.diagnostics.first() {
        let rendered = product.render_refusal(first).map_err(|e| e.to_string())?;
        bail!(
            "the package does not check ({} refusals)\n{rendered}",
            product.diagnostics.len()
        );
    }
    Ok(product)
}

fn item_of<'a>(product: &'a CheckProduct, path: &DefPath) -> Option<(Item<'a>, usize)> {
    let (_, def) = product
        .index
        .definitions()
        .find(|(id, _)| product.index.definition_path(*id) == *path)?;
    let (fi, file) = product
        .files
        .iter()
        .enumerate()
        .find(|(_, f)| Some(f.file) == def.site.source)?;
    Some((file.syntax.item(def.site.item as usize), fi))
}

#[derive(Default)]
struct JoinStats {
    calls_joined: usize,
    builtins_joined: usize,
    helpers: usize,
    ctors: usize,
    compares_joined: usize,
    literals_joined: usize,
    literals_unanchored: usize,
    params_checked: usize,
    unresolved_syntax: Vec<String>,
    unresolved_ir: Vec<String>,
    refused: Vec<String>,
    drops_checked: usize,
    kinds: BTreeMap<String, (usize, usize)>,
}

enum Resolved<'m> {
    Ctor(String, Option<usize>),
    Extracted(String),
    Prelude(&'m PreludeFn),
    Builtin(&'m str, &'m str),
}

struct Join<'a> {
    ir: &'a Module,
    body: &'a IrBody,
    by_span: BTreeMap<(u32, u32), Vec<usize>>,
}

impl<'a> Join<'a> {
    fn new(ir: &'a Module, body: &'a IrBody) -> Self {
        let mut by_span: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        for (i, a) in body.inst_anchors.iter().enumerate() {
            if let Some(a) = a {
                by_span.entry((a.start, a.end)).or_default().push(i);
            }
        }
        Join { ir, body, by_span }
    }
    fn at(&self, span: (u32, u32)) -> impl Iterator<Item = &'a Inst> + '_ {
        self.by_span
            .get(&span)
            .into_iter()
            .flatten()
            .map(|&i| &self.body.insts[i])
    }
    fn direct_path(&self, inst: &Inst) -> Option<String> {
        if let Inst::Call { call } = inst
            && let Callee::Direct(f) = self.body.calls[call.index()].callee
        {
            let key = &self.ir.instances[self.ir.functions[f.index()].instance.index()];
            return Some(key.definition.to_string());
        }
        None
    }
}

struct Fx<'a, 'm> {
    m: &'m ModuleInfo<'a>,
    f: &'m FnInfo<'a>,
    s: Src<'a>,
    join: Join<'m>,
    stats: JoinStats,
    has_causes: bool,
    muts: BTreeSet<String>,
    joined_ir: BTreeSet<(u32, u32)>,
    joined_failures: BTreeSet<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tail {
    Result,
    Pure,
    Unit,
}

struct Extraction {
    lean: String,
    report: String,
    refusals: Vec<String>,
}

#[derive(Deserialize)]
struct ModulePlan {
    ctors: Vec<(String, String, Option<u64>, String)>,
    tables: Option<String>,
    ordered_types: Vec<(String, String)>,
    ordered_fns: Vec<String>,
    header_lean: String,
    footer_lean: String,
}

fn extract(
    product: &CheckProduct,
    prefix: &str,
    names: &[String],
    bindings: &Bindings,
) -> R<Extraction> {
    let mut file_index = None;
    let mut items = Vec::new();
    for name in names {
        let path = DefPath::from_full(&format!("{prefix}/{name}"))
            .ok_or_else(|| format!("{name}: bad path"))?;
        let (item, fi) =
            item_of(product, &path).ok_or_else(|| format!("{name}: no syntax item"))?;
        if *file_index.get_or_insert(fi) != fi {
            bail!("{name}: not in the same file as the others");
        }
        items.push((name.clone(), path, item));
    }
    let file = &product.files[file_index.ok_or("no functions named")?];
    let mut m = ModuleInfo {
        bindings,
        prefix: prefix.to_owned(),
        types: BTreeMap::new(),
        fns: BTreeMap::new(),
        ctors: BTreeMap::new(),
        tables: None,
    };
    let module_files = std::iter::once(file).chain(
        product
            .files
            .iter()
            .filter(|f| f.module == file.module && f.file != file.file),
    );
    let mut declarations = Vec::new();
    for (rank, f) in module_files.enumerate() {
        for (i, item) in f.syntax.items().enumerate() {
            let src = Src { item };
            if src.kind(item.root) == K::TypeDecl {
                declarations.push((src, (rank, i)));
            }
        }
    }
    m.load_types(&declarations)?;
    for (name, path, item) in &items {
        let src = Src { item: *item };
        if src.kind(item.root) != K::Function {
            bail!("{name}: not a function");
        }
        let order = file
            .syntax
            .items
            .iter()
            .position(|r| r.root == item.root)
            .unwrap();
        let f = fn_info(src, item.root, path.clone(), order)?;
        m.fns.insert(name.clone(), f);
    }

    let mut type_path_refs = Vec::new();
    let mut path_refs = Vec::new();
    let mut fn_entries = Vec::new();
    for f in m.fns.values() {
        let mut callees = Vec::new();
        f.src.walk(f.root, &mut |n| match f.src.kind(n) {
            K::TypePath => type_path_refs.push(f.src.text(n)),
            K::Path => path_refs.push(f.src.text(n)),
            K::Call => callees.push(f.src.text(f.src.kids(n)[0])),
            _ => {}
        });
        fn_entries.push((&f.name, f.order as u64, callees));
    }
    m.tables = Some(String::new());
    let type_inputs: Vec<_> = m
        .types
        .values()
        .map(|t| {
            let (is_record, variant_ctors, projected_deps) = match &t.body {
                TypeBody::Record(fs) => (
                    true,
                    Vec::new(),
                    fs.iter()
                        .filter_map(|(_, n)| m.projected_field(t, *n).map(|p| p.value.as_str()))
                        .collect(),
                ),
                TypeBody::Variant(cs) => (
                    false,
                    cs.iter()
                        .map(|(c, ps)| (c.as_str(), ps.len() as u64))
                        .collect(),
                    Vec::new(),
                ),
            };
            let deps: Vec<_> = t.dependencies.iter().map(String::as_str).collect();
            (
                t.name.as_str(),
                t.order.0 as u64,
                t.order.1 as u64,
                t.generics.len() as u64,
                t.tables,
                is_record,
                variant_ctors,
                deps,
                projected_deps,
            )
        })
        .collect();
    let fn_names: Vec<_> = m.fns.keys().map(String::as_str).collect();
    let has_tx_fn = m.fns.values().any(|f| f.prog == Some(State::Tx));
    let bctors: Vec<_> = bindings
        .constructors
        .iter()
        .map(|(c, l, k)| (c.as_str(), l.as_str(), *k as u64))
        .collect();
    let plan: ModulePlan = call_extract::<R<ModulePlan>>((
        1u8,
        prefix,
        fn_names,
        has_tx_fn,
        type_inputs,
        bctors,
        &bindings.constructor,
        type_path_refs,
        path_refs,
        fn_entries,
    ))??;
    for (c, lean, arity, owner) in plan.ctors {
        m.ctors.insert(c, (lean, arity.map(|a| a as usize), owner));
    }
    m.tables = plan.tables;

    let mut shapes: BTreeMap<String, Arc<hirsel_core_layout::Shape>> = BTreeMap::new();
    for f in m.fns.values() {
        let def = product
            .definitions
            .get(&f.path)
            .ok_or_else(|| format!("{}: not checked", f.name))?;
        if let Some(gap) = def.incomplete.first() {
            bail!("{}: incomplete checked body: {gap:?}", f.name);
        }
        let ir = def.ir().map_err(|e| e.to_string())?;
        for row in &ir.types {
            shapes
                .entry(row.name.clone())
                .or_insert_with(|| row.clone());
        }
    }

    let mut out = plan.header_lean;
    let program = audit::prepare()?;
    let mut shapes_checked = 0u64;
    let mut no_shape: Vec<String> = Vec::new();
    let mut type_refusals = Vec::new();
    for (t, key) in &plan.ordered_types {
        let ti = &m.types[t];
        let missing = audit::declaration(&program, &m, ti)?;
        if !missing.is_empty() {
            type_refusals.extend(missing);
            continue;
        }
        let (lean_type, checked) = emit_type(&m, ti, shapes.get(key).map(Arc::as_ref))?;
        out.push_str(&lean_type);
        if checked {
            shapes_checked += 1;
        } else {
            no_shape.push(t.clone());
        }
    }

    let mut report_rows = Vec::new();
    for fn_name in &plan.ordered_fns {
        let f = &m.fns[fn_name];
        let def = &product.definitions[&f.path];
        let ir = def.ir().map_err(|e| e.to_string())?;
        let func = ir
            .functions
            .iter()
            .find(|g| ir.instances[g.instance.index()].definition == f.path && g.body.is_some())
            .ok_or_else(|| format!("{}: no IR body", f.name))?;
        let body = func.body.as_ref().unwrap();
        let sig = &ir.signatures[func.signature.index()];
        let new_fx = || Fx {
            m: &m,
            f,
            s: f.src,
            join: Join::new(ir, body),
            stats: JoinStats::default(),
            has_causes: body.insts.iter().any(|inst| {
                matches!(inst, Inst::Binary { .. } | Inst::Address { .. }) && inst.can_fail(body)
            }),
            muts: BTreeSet::new(),
            joined_ir: BTreeSet::new(),
            joined_failures: BTreeSet::new(),
        };
        let mut fx = new_fx();
        let mut missing = f.refusals.clone();
        missing.extend(audit::syntax(&program, &mut new_fx())?);
        if missing.is_empty()
            && let Err(error) = emit_fn(&mut fx, &mut out)
        {
            missing.push(error);
        }
        audit::body(&program, &mut fx, sig, missing.is_empty())?;
        fx.stats.refused.extend(missing);
        let st = fx.stats;
        let kinds: Vec<_> = st
            .kinds
            .into_iter()
            .map(|(k, (n, c))| (k, n as u64, c as u64))
            .collect();
        report_rows.push((
            f.name.clone(),
            st.calls_joined as u64,
            st.builtins_joined as u64,
            st.helpers as u64,
            st.ctors as u64,
            st.compares_joined as u64,
            st.literals_joined as u64,
            st.literals_unanchored as u64,
            st.params_checked as u64,
            st.drops_checked as u64,
            st.unresolved_syntax,
            st.unresolved_ir,
            st.refused,
            kinds,
        ));
    }
    out.push_str(&plan.footer_lean);
    let (report, refusals): (String, Vec<String>) = call_extract((
        4u8,
        report_rows,
        plan.ordered_types.len() as u64,
        shapes_checked,
        no_shape,
        type_refusals,
    ))?;
    Ok(Extraction {
        lean: out,
        report,
        refusals,
    })
}

fn emit_type(
    m: &ModuleInfo,
    t: &TypeInfo,
    shape: Option<&hirsel_core_layout::Shape>,
) -> R<(String, bool)> {
    let src = t.src;
    let tok = src.item.tree.node(t.root).token.unwrap();
    let mut name_end = src.item.token_span(tok).end;
    for &c in src.kids(t.root) {
        if src.kind(c) == K::Generics {
            name_end = src.span(c).1;
        }
    }
    let header = src.header(t.root, name_end);
    let self_recursive = t.dependencies.contains(&t.name);
    let (is_record, record_fields, variant_ctors) = match &t.body {
        TypeBody::Record(fs) => {
            let mut fields = Vec::with_capacity(fs.len());
            for (f, n) in fs {
                let field_ty = if !t.tables && self_recursive {
                    m.ty(src, *n, &t.generics)?
                } else {
                    m.field_ty(t, *n)?
                };
                let is_store_table = t.tables && src.text(*n).starts_with("store.Table[");
                let (table_key, table_val) = if is_store_table {
                    let k = src.kids(*n);
                    let key = m.ty(src, k[1], &t.generics)?;
                    let val = m
                        .projected_field(t, *n)
                        .map(|p| p.value.clone())
                        .unwrap_or(m.ty(src, k[2], &t.generics)?);
                    (key, val)
                } else {
                    (String::new(), String::new())
                };
                fields.push((f.as_str(), field_ty, is_store_table, table_key, table_val));
            }
            (true, fields, Vec::new())
        }
        TypeBody::Variant(cs) => {
            let mut ctors = Vec::with_capacity(cs.len());
            for (c, ps) in cs {
                let params = ps
                    .iter()
                    .map(|n| m.ty(src, *n, &t.generics))
                    .collect::<R<Vec<_>>>()?;
                ctors.push((c.as_str(), params));
            }
            (false, Vec::new(), ctors)
        }
    };
    let shape_input = shape.map(|sh| match &sh.body {
        ShapeBody::Record(gs) => (
            sh.name.as_str(),
            true,
            gs.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            Vec::new(),
        ),
        ShapeBody::Variant(ds) => (
            sh.name.as_str(),
            false,
            Vec::new(),
            ds.iter()
                .map(|d| (d.name.as_str(), d.fields.len() as u64))
                .collect::<Vec<_>>(),
        ),
    });
    call_extract::<R<(String, bool)>>((
        2u8,
        t.name.as_str(),
        header,
        &t.generics,
        t.plain,
        t.tables,
        self_recursive,
        is_record,
        record_fields,
        variant_ctors,
        shape_input,
    ))?
}

fn emit_fn(fx: &mut Fx, out: &mut String) -> R<()> {
    let f = fx.f;
    let s = f.src;
    let block = *s
        .kids(f.root)
        .iter()
        .find(|&&c| s.kind(c) == K::Block)
        .ok_or("no body")?;
    let header = s.header(f.root, s.span(block).0);
    let mut params = Vec::new();
    for p in &f.params {
        if p.tx || (p.mode == Mode::Mut && f.prog == Some(State::Param(p.name.clone()))) {
            continue;
        }
        if p.mode == Mode::Mut {
            fx.muts.insert(p.name.clone());
        }
        let ty = if let Some((function, name, source, lean)) = &fx.m.bindings.parameter
            && &f.name == function
            && &p.name == name
            && s.text(p.ty) == source
        {
            lean.clone()
        } else {
            fx.m.ty(s, p.ty, &f.generics)?
        };
        params.push((p.name.as_str(), ty));
    }
    let Some(result) = f.result else {
        bail!("{}: no result type", f.name);
    };
    let (kind, state_is_tx, state_is_generic, state_ty, ret_ty, err_ty, expr_text) = match &f.prog {
        Some(state) => {
            let k = s.kids(result);
            let (ok_ty, err_ty) = (
                fx.m.ty(s, k[1], &f.generics)?,
                fx.m.ty(s, k[2], &f.generics)?,
            );
            let (is_tx, is_gen, st) = match state {
                State::Tx => (true, false, fx.m.tables.clone().unwrap()),
                State::Param(p) => {
                    let pi = f.params.iter().find(|q| &q.name == p).unwrap();
                    (false, false, fx.m.ty(s, pi.ty, &f.generics)?)
                }
                State::Generic => (false, true, String::new()),
            };
            (0u8, is_tx, is_gen, st, ok_ty, err_ty, String::new())
        }
        None => {
            let ret_ty = fx.m.ty(s, result, &f.generics)?;
            if fx.has_causes {
                (
                    1u8,
                    false,
                    false,
                    String::new(),
                    ret_ty,
                    String::new(),
                    String::new(),
                )
            } else {
                let kids = s.kids(block);
                let mut has_return = false;
                s.walk(block, &mut |n| has_return |= s.kind(n) == K::Return);
                if let ([e], false) = (kids, has_return) {
                    let e = s.kid(*e, 0)?;
                    let v = if s.kind(e) == K::Match {
                        let (value, effectful) = fx.match_expr(e, 2)?;
                        if effectful {
                            bail!("{}: effect in a pure match value", f.name);
                        }
                        value
                    } else {
                        fx.expr(e)?
                    };
                    (2u8, false, false, String::new(), ret_ty, String::new(), v)
                } else {
                    (
                        3u8,
                        false,
                        false,
                        String::new(),
                        ret_ty,
                        String::new(),
                        String::new(),
                    )
                }
            }
        }
    };
    let rendered: String = call_extract((
        3u8,
        header,
        f.name.as_str(),
        &f.generics,
        params,
        kind,
        state_is_tx,
        state_is_generic,
        state_ty,
        ret_ty,
        err_ty,
        expr_text,
    ))?;
    out.push_str(&rendered);
    match kind {
        0 => {
            fx.block(out, block, 2, Tail::Result)?;
            out.push('\n');
        }
        1 | 3 => {
            fx.block(out, block, 2, Tail::Pure)?;
            out.push('\n');
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn run(compiler: hirsel_core_ids::CompilerIdentity, invocation: Request<Opt>) -> R<()> {
    if invocation.command.name == "lean probe" {
        let out = probe::run_request(invocation, |i, s| check(compiler, i, s))?;
        print!("{out}");
        return Ok(());
    }
    let (mut inputs, mut store, mut output, mut target, mut coreir) =
        (None, None, None, None, false);
    for option in invocation.options {
        match option {
            Opt::Inputs(value) => inputs = Some(value),
            Opt::Store(value) => store = Some(value),
            Opt::Output(value) => output = Some(value),
            Opt::Target(value) => target = Some(value),
            Opt::CoreIr => coreir = true,
        }
    }
    let inputs = inputs.as_deref().ok_or("--inputs is required")?;
    let store = store.as_deref().ok_or("--store is required")?;
    let module = invocation
        .positional
        .as_deref()
        .ok_or("a module is required")?;
    if target.is_some() && !coreir {
        bail!("--target requires --coreir");
    }
    let product = check(compiler, Path::new(inputs), Path::new(store))?;
    let output = Path::new(output.as_deref().ok_or("--output is required")?);
    if invocation.command.name == "prof residue" {
        return coreir::write_residue(&product, module, &invocation.arguments, output);
    }
    if coreir {
        let target = target
            .as_deref()
            .unwrap_or(hirsel_core_driver::reachability::TARGET);
        let target = hirsel_core_layout::Target::from_triple(target)
            .ok_or_else(|| format!("unsupported target `{target}`"))?;
        let snapshot = coreir::capture(&product, module, &invocation.arguments, target)?;
        return write_output(output, |file| {
            snapshot.write(file).map_err(|error| error.to_string())
        });
    }
    let extracted = extract(
        &product,
        module,
        &invocation.arguments,
        &Bindings::load(module)?,
    )?;
    print!("{}", extracted.report);
    if !extracted.refusals.is_empty() {
        bail!("extraction refused: unresolved calls or excluded operations");
    }
    if invocation.command.name == "lean status" {
        match std::fs::read(output) {
            Ok(bytes) if bytes == extracted.lean.as_bytes() => println!("current extraction"),
            Ok(_) => println!("stale"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => println!("stale"),
            Err(error) => bail!("{}: {error}", output.display()),
        }
    } else {
        write_output(output, |file| {
            std::io::Write::write_all(file, extracted.lean.as_bytes())
                .map_err(|error| error.to_string())
        })?;
    }
    Ok(())
}

fn write_output(
    output: &Path,
    write: impl FnOnce(&mut std::io::BufWriter<&mut std::fs::File>) -> R<()>,
) -> R<()> {
    use std::io::Write;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    {
        let mut buffer = std::io::BufWriter::new(file.as_file_mut());
        write(&mut buffer)?;
        buffer.flush().map_err(|error| error.to_string())?;
    }
    let (_, staged) = file.into_parts();
    hirsel_durable_publish::durable_publish(&staged, output).map_err(|error| error.to_string())?;
    staged.keep().map(drop).map_err(|error| error.to_string())
}

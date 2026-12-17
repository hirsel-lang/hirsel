use super::{Module, Result, memory, scalar, simd, ty};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{Display, Write};
use wasmparser::{BlockType, BrTable, FuncType, FunctionBody, Operator, ValType};

#[cfg(test)]
mod tests;

struct Frame {
    base: usize,
    result: Option<ValType>,
    header: Option<usize>,
    alternate: Option<usize>,
    exit: usize,
    incoming: bool,
}

impl Frame {
    fn new(base: usize, result: Option<ValType>, exit: usize) -> Self {
        Self {
            base,
            result,
            header: None,
            alternate: None,
            exit,
            incoming: false,
        }
    }
}

pub(super) struct Func<'a> {
    pub(super) module: &'a Module,
    pub(super) out: String,
    declarations: &'a mut BTreeSet<String>,
    locals: Vec<ValType>,
    stack: Vec<(ValType, String)>,
    frames: Vec<Frame>,
    live: bool,
    next: usize,
}

fn signature(module: &Module, index: u32) -> Result<&FuncType> {
    let sig = module
        .types
        .get(index as usize)
        .ok_or("unknown function type")?;
    if sig.results().len() > 1
        || sig
            .params()
            .iter()
            .chain(sig.results())
            .any(ValType::is_reference_type)
    {
        return Err(format!("unsupported native function signature {sig}"));
    }
    Ok(sig)
}

fn function_type(module: &Module, index: u32) -> Result<&FuncType> {
    signature(
        module,
        *module.funcs.get(index as usize).ok_or("unknown function")?,
    )
}

pub(super) fn emit(
    module: &Module,
    index: u32,
    body: FunctionBody<'_>,
    declarations: &mut BTreeSet<String>,
) -> Result<String> {
    let sig = function_type(module, index)?;
    let result = sig.results().first().copied();
    // Mirror wasmparser's validated maximum before expanding local groups.
    const MAX_LOCALS: u64 = 50_000;
    let mut locals = sig.params().to_vec();
    for group in body.get_locals_reader().map_err(|e| e.to_string())? {
        let (count, t) = group.map_err(|e| e.to_string())?;
        if t.is_reference_type() || locals.len() as u64 + u64::from(count) > MAX_LOCALS {
            return Err("unsupported local type or too many function locals".into());
        }
        locals.extend(std::iter::repeat_n(t, count as usize));
    }
    let mut out = format!("define internal i32 @f{index}(ptr %ctx, ptr %mem");
    for (i, &t) in sig.params().iter().enumerate() {
        write!(out, ", {} %p{i}", ty(t)).unwrap();
    }
    out.push_str(
        ", ptr %ret) noinline nounwind {\nentry:\n  %scratch = alloca [16 x i8], align 16\n",
    );
    for (i, &t) in locals.iter().enumerate() {
        writeln!(out, "  %l{i} = alloca {}", ty(t)).unwrap();
    }
    for (i, &t) in locals.iter().enumerate() {
        let t = ty(t);
        let init = if i < sig.params().len() {
            format!("%p{i}")
        } else {
            "zeroinitializer".into()
        };
        writeln!(out, "  store {t} {init}, ptr %l{i}").unwrap();
    }
    let mut f = Func {
        module,
        out,
        declarations,
        locals,
        stack: Vec::new(),
        frames: vec![Frame::new(0, result, 0)],
        live: true,
        next: 1,
    };
    super::marker(&mut f.out, index as usize);
    // Each admitted recursive member has a distinct counter outside guest
    // memory. Fault paths retire the instance and cannot be re-entered.
    let counter = module
        .recursive
        .iter()
        .position(|&i| i == index)
        .map(|slot| {
            let offset = module.globals.len() * 16 + slot * 4;
            let p = f.value(format!("getelementptr i8, ptr %ctx, i64 {offset}"));
            let depth = f.value(format!("load i32, ptr {p}"));
            let allowed = f.value(format!(
                "icmp ult i32 {depth}, {}",
                super::CallGraph::NATIVE_RECURSION_LIMIT
            ));
            f.guard(allowed);
            let next = f.value(format!("add i32 {depth}, 1"));
            writeln!(f.out, "  store i32 {next}, ptr {p}").unwrap();
            (p, depth)
        });
    let mut ops = body.get_operators_reader().map_err(|e| e.to_string())?;
    let mut skipped = 0usize;
    while !ops.eof() {
        let (op, offset) = ops.read_with_offset().map_err(|e| e.to_string())?;
        if f.frames.is_empty() {
            return Err("operators after function end".into());
        }
        // In a polymorphic tail only an enclosing else or end can restore a live stack.
        if !f.live {
            match op {
                Operator::Block { .. } | Operator::Loop { .. } | Operator::If { .. } => {
                    skipped += 1
                }
                Operator::End if skipped > 0 => skipped -= 1,
                Operator::Else | Operator::End if skipped == 0 => {
                    f.operator(&op)?;
                }
                _ => {}
            }
            continue;
        }
        f.operator(&op)
            .map_err(|e| format!("function {index} at {offset:#x}: {e}"))?;
    }
    ops.finish().map_err(|e| e.to_string())?;
    if !f.frames.is_empty() {
        return Err("missing function end".into());
    }
    if f.live {
        if let Some(t) = result {
            let v = f.pop(t)?;
            writeln!(f.out, "  store {} {v}, ptr %ret, align 1", ty(t)).unwrap();
        }
        if let Some((p, depth)) = counter {
            writeln!(f.out, "  store i32 {depth}, ptr {p}").unwrap();
        }
        f.out.push_str("  ret i32 0\n");
    }
    f.out.push_str("fault:\n  ret i32 8\n}\n");
    Ok(f.out)
}

impl Func<'_> {
    fn id(&mut self) -> usize {
        let id = self.next;
        self.next += 1;
        id
    }

    pub(super) fn value(&mut self, rhs: impl Display) -> String {
        let name = format!("%v{}", self.id());
        writeln!(self.out, "  {name} = {rhs}").unwrap();
        name
    }

    pub(super) fn declare(&mut self, declaration: String) {
        self.declarations.insert(declaration);
    }

    pub(super) fn guard(&mut self, valid: String) {
        let next = self.id();
        writeln!(
            self.out,
            "  br i1 {valid}, label %b{next}, label %fault\nb{next}:"
        )
        .unwrap();
    }

    pub(super) fn push(&mut self, t: ValType, value: String) {
        self.stack.push((t, value));
    }

    fn take(&mut self) -> Result<(ValType, String)> {
        if self.stack.len() <= self.frames.last().map_or(0, |f| f.base) {
            return Err("operand stack underflow".into());
        }
        Ok(self.stack.pop().unwrap())
    }

    pub(super) fn pop(&mut self, t: ValType) -> Result<String> {
        let (actual, v) = self.take()?;
        if actual != t {
            return Err(format!("expected {t} operand, got {actual}"));
        }
        Ok(v)
    }

    fn condition(&mut self) -> Result<String> {
        let v = self.pop(ValType::I32)?;
        Ok(self.value(format_args!("icmp ne i32 {v}, 0")))
    }

    fn operator(&mut self, op: &Operator<'_>) -> Result<()> {
        use Operator::*;
        match *op {
            Nop => {}
            Unreachable => {
                self.out.push_str("  br label %fault\n");
                self.live = false;
            }
            Block { blockty } | Loop { blockty } | If { blockty } => {
                let result = match blockty {
                    BlockType::Empty => None,
                    BlockType::Type(t) if !t.is_reference_type() => Some(t),
                    _ => return Err("unsupported native block signature".into()),
                };
                let exit = self.id();
                let test = matches!(op, If { .. })
                    .then(|| self.condition())
                    .transpose()?;
                let mut frame = Frame::new(self.stack.len(), result, exit);
                if let Some(cond) = test {
                    let yes = self.id();
                    let no = self.id();
                    writeln!(
                        self.out,
                        "  br i1 {cond}, label %b{yes}, label %b{no}\nb{yes}:"
                    )
                    .unwrap();
                    frame.alternate = Some(no);
                } else if matches!(op, Loop { .. }) {
                    let header = self.id();
                    writeln!(self.out, "  br label %b{header}\nb{header}:").unwrap();
                    frame.header = Some(header);
                }
                self.frames.push(frame);
            }
            Else => self.alternate()?,
            End => self.end()?,
            Br { relative_depth } => self.branch(relative_depth, None)?,
            BrIf { relative_depth } => {
                let test = self.condition()?;
                self.branch(relative_depth, Some(test))?;
            }
            BrTable { ref targets } => self.branch_table(targets)?,
            Return => self.branch((self.frames.len() - 1) as u32, None)?,
            Drop => {
                self.take()?;
            }
            Select | TypedSelect { .. } => {
                let test = self.condition()?;
                let (t, no) = self.take()?;
                if matches!(op, TypedSelect { ty } if *ty != t) {
                    return Err("select type mismatch".into());
                }
                let yes = self.pop(t)?;
                let ll = ty(t);
                let v = self.value(format_args!("select i1 {test}, {ll} {yes}, {ll} {no}"));
                self.push(t, v);
            }
            LocalGet { local_index } | LocalSet { local_index } | LocalTee { local_index } => {
                let t = *self
                    .locals
                    .get(local_index as usize)
                    .ok_or("unknown local")?;
                let ll = ty(t);
                if matches!(op, LocalGet { .. }) {
                    let v = self.value(format_args!("load {ll}, ptr %l{local_index}"));
                    self.push(t, v);
                } else {
                    let v = self.pop(t)?;
                    writeln!(self.out, "  store {ll} {v}, ptr %l{local_index}").unwrap();
                    if matches!(op, LocalTee { .. }) {
                        self.push(t, v);
                    }
                }
            }
            Call { function_index } => {
                let module = self.module;
                let sig = function_type(module, function_index)?;
                let args = self.arguments(sig)?;
                let ok = self.invoke(function_index, &args);
                self.guard(ok);
                self.read_result(sig.results().first().copied());
            }
            CallIndirect {
                type_index,
                table_index: 0,
            } => self.indirect(type_index)?,
            _ => {
                if !scalar::emit(self, op)? && !memory::emit(self, op)? && !simd::emit(self, op)? {
                    return Err(format!("unsupported native compute operator {op:?}"));
                }
            }
        }
        Ok(())
    }

    fn target(&mut self, depth: u32) -> Result<(usize, Option<ValType>)> {
        let frame = self
            .frames
            .iter_mut()
            .rev()
            .nth(depth as usize)
            .ok_or("invalid branch depth")?;
        if let Some(header) = frame.header {
            return Ok((header, None));
        }
        frame.incoming = true;
        Ok((frame.exit, frame.result))
    }

    // Every taken edge consumes its single carried value immediately at the
    // destination. A conditional branch must also leave it on the fallthrough stack.
    fn carry(&mut self, result: Option<ValType>) -> Result<()> {
        if let Some(t) = result {
            let v = self.pop(t)?;
            writeln!(self.out, "  store {} {v}, ptr %scratch, align 1", ty(t)).unwrap();
            self.push(t, v);
        }
        Ok(())
    }

    fn read_result(&mut self, result: Option<ValType>) {
        if let Some(t) = result {
            let v = self.value(format_args!("load {}, ptr %scratch, align 1", ty(t)));
            self.push(t, v);
        }
    }

    fn branch(&mut self, depth: u32, test: Option<String>) -> Result<()> {
        let (dest, result) = self.target(depth)?;
        self.carry(result)?;
        if let Some(test) = test {
            let next = self.id();
            writeln!(
                self.out,
                "  br i1 {test}, label %b{dest}, label %b{next}\nb{next}:"
            )
            .unwrap();
        } else {
            writeln!(self.out, "  br label %b{dest}").unwrap();
            self.live = false;
        }
        Ok(())
    }

    fn branch_table(&mut self, targets: &BrTable<'_>) -> Result<()> {
        let key = self.pop(ValType::I32)?;
        let (default, result) = self.target(targets.default())?;
        self.carry(result)?;
        writeln!(self.out, "  switch i32 {key}, label %b{default} [").unwrap();
        for (i, depth) in targets.targets().enumerate() {
            let (dest, other) = self.target(depth.map_err(|e| e.to_string())?)?;
            if result != other {
                return Err("inconsistent branch table results".into());
            }
            writeln!(self.out, "    i32 {i}, label %b{dest}").unwrap();
        }
        self.out.push_str("  ]\n");
        self.live = false;
        Ok(())
    }

    fn finish_arm(&mut self) -> Result<()> {
        let frame = self.frames.last().unwrap();
        let base = frame.base;
        if self.live {
            if self.stack.len() != base + usize::from(frame.result.is_some()) {
                return Err("unexpected operand count at block end".into());
            }
            let exit = frame.exit;
            self.carry(frame.result)?;
            writeln!(self.out, "  br label %b{exit}").unwrap();
            self.frames.last_mut().unwrap().incoming = true;
        }
        self.stack.truncate(base);
        Ok(())
    }

    fn alternate(&mut self) -> Result<()> {
        let no = self
            .frames
            .last_mut()
            .unwrap()
            .alternate
            .take()
            .ok_or("unexpected else")?;
        self.finish_arm()?;
        writeln!(self.out, "b{no}:").unwrap();
        self.live = true;
        Ok(())
    }

    fn end(&mut self) -> Result<()> {
        if self.frames.last().unwrap().alternate.is_some() {
            self.alternate()?;
        }
        self.finish_arm()?;
        let frame = self.frames.pop().unwrap();
        self.live = frame.incoming;
        if self.live {
            writeln!(self.out, "b{}:", frame.exit).unwrap();
            self.read_result(frame.result);
        }
        Ok(())
    }

    fn arguments(&mut self, sig: &FuncType) -> Result<String> {
        let mut args = String::from("ptr %ctx, ptr %mem");
        let params = sig.params();
        let base = self.frames.last().unwrap().base;
        if self.stack.len() - base < params.len() {
            return Err("missing call arguments".into());
        }
        let start = self.stack.len() - params.len();
        for (&t, (actual, v)) in params.iter().zip(self.stack.drain(start..)) {
            if t != actual {
                return Err(format!("expected {t} call argument, got {actual}"));
            }
            write!(args, ", {} {v}", ty(t)).unwrap();
        }
        args.push_str(if sig.results().is_empty() {
            ", ptr null"
        } else {
            ", ptr %scratch"
        });
        Ok(args)
    }

    fn invoke(&mut self, index: u32, args: &str) -> String {
        let status = self.value(format_args!("call i32 @f{index}({args})"));
        self.value(format_args!("icmp eq i32 {status}, 0"))
    }

    fn indirect(&mut self, type_index: u32) -> Result<()> {
        let key = self.pop(ValType::I32)?;
        let module = self.module;
        let sig = signature(module, type_index)?;
        let args = self.arguments(sig)?;
        let mut cases = BTreeMap::new();
        writeln!(self.out, "  switch i32 {key}, label %fault [").unwrap();
        for (slot, &entry) in module.table.iter().enumerate() {
            if let Some(index) = entry
                && function_type(module, index)? == sig
            {
                let dest = cases.entry(index).or_insert_with(|| self.id());
                writeln!(self.out, "    i32 {slot}, label %b{dest}").unwrap();
            }
        }
        self.out.push_str("  ]\n");
        if cases.is_empty() {
            self.live = false;
            return Ok(());
        }
        let join = self.id();
        for (index, label) in cases {
            writeln!(self.out, "b{label}:").unwrap();
            let ok = self.invoke(index, &args);
            writeln!(self.out, "  br i1 {ok}, label %b{join}, label %fault").unwrap();
        }
        writeln!(self.out, "b{join}:").unwrap();
        self.read_result(sig.results().first().copied());
        Ok(())
    }
}

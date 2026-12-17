//! Private validation operations. Admission and data witness construction use
//! this same projection of a joined, bound graph, before backend optimization.
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::*;
use hirsel_core_layout::{self as layout, FieldTy, Layout, RecipeRow, Repr};
use std::collections::HashMap;

mod guest;
mod layouts;
mod operands;

type Result<T> = std::result::Result<T, String>;

pub(super) struct Code(Vec<u8>);

impl Code {
    pub(super) fn sizing(
        &self,
        address: ContentHash,
        entry: &str,
        triple: &str,
        root: Option<u64>,
    ) -> Result<Vec<u8>> {
        let mut section = Wire::default();
        section.u(4);
        section.u(1);
        self.append(&mut section.0, 0, address, entry)?;
        let mut header = Wire::default();
        header.blob(triple.as_bytes())?;
        header.u(u32::from(root.is_some()));
        if let Some(root) = root {
            header.w(root);
        }
        header.0.extend_from_slice(&address.0);
        header.blob(entry.as_bytes())?;
        let digest = ContentHash::of_parts(
            "hirsel.closed-sizing.v1",
            [header.0.as_slice(), section.0.as_slice()],
        );
        header.0.extend_from_slice(&digest.0);
        let mut request = Wire::default();
        request.w((header.0.len() + section.0.len()) as u64);
        request.w(header.0.len() as u64);
        request.0.extend_from_slice(&header.0);
        request.w(section.0.len() as u64);
        request.0.extend_from_slice(&section.0);
        Ok(request.0)
    }

    pub(super) fn append(
        &self,
        out: &mut Vec<u8>,
        nominal: usize,
        artifact: ContentHash,
        source: &str,
    ) -> Result<()> {
        let mut row = Wire::default();
        row.count(nominal)?;
        row.0.extend_from_slice(&artifact.0);
        row.blob(source.as_bytes())?;
        row.u(0);
        row.u(0);
        row.u(0); // the root is interned first
        row.0.extend_from_slice(&self.0);
        out.extend_from_slice(
            &u32::try_from(row.0.len())
                .map_err(|_| "validation rule too long")?
                .to_le_bytes(),
        );
        out.extend_from_slice(&row.0);
        Ok(())
    }
}

#[derive(Default)]
struct Wire(Vec<u8>);

impl Wire {
    fn b(&mut self, b: u8) {
        self.0.push(b);
    }
    fn u(&mut self, n: u32) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    fn w(&mut self, n: u64) {
        self.0.extend_from_slice(&n.to_le_bytes());
    }
    fn count(&mut self, n: usize) -> Result<()> {
        self.u(u32::try_from(n).map_err(|_| "validation section too long")?);
        Ok(())
    }
    fn blob(&mut self, bytes: &[u8]) -> Result<()> {
        self.count(bytes.len())?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }
    fn option(&mut self, id: Option<u32>) {
        self.b(u8::from(id.is_some()));
        if let Some(id) = id {
            self.u(id);
        }
    }
    fn registers(&mut self, ids: &[ValueId]) -> Result<()> {
        self.count(ids.len())?;
        for id in ids {
            self.u(id.0);
        }
        Ok(())
    }
}

struct Graph<'a> {
    m: &'a Module,
    recipes: &'a [RecipeRow],
    types: usize,
    pointers: usize,
    functions: Vec<(FuncId, Option<FuncId>)>,
    local: HashMap<FuncId, u32>,
    descriptors: Vec<(FuncId, StaticId)>,
    leaves: Vec<FieldTy>,
    interned: HashMap<FieldTy, u32>,
}

impl Graph<'_> {
    fn intern(&mut self, f: FuncId, parent: Option<FuncId>) -> u32 {
        *self.local.entry(f).or_insert_with(|| {
            let id = self.functions.len() as u32;
            self.functions.push((f, parent));
            id
        })
    }

    fn reason(&self, mut f: FuncId, cause: &str) -> String {
        let mut reason = format!("unsupported closed operation {cause}, in ");
        loop {
            let row = &self.m.functions[f.index()];
            reason.push_str(
                &self.m.instances[row.instance.index()]
                    .definition
                    .to_string(),
            );
            let Some(parent) = self.functions[self.local[&f] as usize].1 else {
                break;
            };
            reason.push_str(" called by ");
            f = parent;
        }
        reason
    }

    fn function(&mut self, f: FuncId, price: u64) -> Result<Wire> {
        let function = &self.m.functions[f.index()];
        let body = function.body.as_ref().ok_or("Descriptor.Body")?;
        let mut out = Wire::default();
        out.u(function.signature.0);
        out.w(price);
        out.count(body.values.len())?;
        for &ty in &body.values {
            self.value(&mut out, ty)?;
        }
        out.count(body.slots.len())?;
        for &ty in &body.slots {
            self.slot(&mut out, ty)?;
        }
        out.count(body.addresses.len())?;
        for a in &body.addresses {
            out.operand(&a.base)?;
            let steps = a.steps.get(&body.pools.steps).ok_or("Layout.Address")?;
            out.count(steps.len())?;
            for step in steps {
                out.operand(step)?;
            }
            self.slot(&mut out, a.ty)?;
        }
        out.count(body.blocks.len())?;
        for (index, block) in body.blocks.iter().enumerate() {
            let mut row = Wire::default();
            row.registers(
                block
                    .params
                    .get(&body.pools.values)
                    .ok_or("Layout.Params")?,
            )?;
            let ops = block
                .insts
                .get(&body.insts)
                .ok_or("Inst.Range")?
                .iter()
                .filter(|op| !matches!(op, Inst::BuiltinUse { .. } | Inst::LoopIteration));
            row.count(ops.clone().count())?;
            for op in ops {
                self.instruction(&mut row, op, body, f)?;
            }
            row.terminator(&body.terminators[index], body)?;
            out.blob(&row.0)?;
        }
        Ok(out)
    }

    fn instruction(&mut self, out: &mut Wire, op: &Inst, body: &Body, f: FuncId) -> Result<()> {
        match op {
            Inst::FunctionRef { result, function } => {
                out.instruction_tag("FunctionRef")?;
                out.u(result.0);
                out.u(self.intern(*function, Some(f)));
            }
            Inst::DescriptorRef {
                result,
                function,
                identity,
                spawn,
            } => {
                // Plain single-take function values also carry the native
                // spawn recipe. Only the closed descriptor is observable.
                check_descriptor(self.m, body, *result, *function, *identity, *spawn)?;
                self.intern(*function, Some(f));
                out.instruction_tag("DescriptorRef")?;
                out.u(result.0);
                out.count(self.descriptors.len())?;
                self.descriptors.push((*function, *identity));
            }
            Inst::Call { call } => {
                let site = &body.calls[call.index()];
                out.instruction_tag("Call")?;
                match site.callee {
                    Callee::Direct(g) => {
                        out.b(0);
                        out.u(self.intern(g, Some(f)));
                    }
                    Callee::Indirect(v) => {
                        out.b(1);
                        out.u(v.0);
                    }
                    Callee::Closure(a) => {
                        out.b(2);
                        out.u(a.0);
                    }
                    Callee::Runtime(rt) => {
                        out.b(3);
                        if !rt.check_call_sig(
                            self.m,
                            self.recipes,
                            &self.m.signatures[site.signature.index()],
                        ) {
                            return Err("RtOp.Signature".into());
                        }
                        out.primitive(rt)?;
                    }
                    Callee::PackExport(_) => return Err("Inst.PackExport".into()),
                }
                out.u(site.signature.0);
                let args = site.args.get(&body.pools.args).ok_or("Inst.Args")?;
                out.count(args.len())?;
                for arg in args {
                    out.operand(arg)?;
                }
                out.registers(site.results.get(&body.pools.values).ok_or("Inst.Results")?)?;
                out.option(site.fail.map(|b| b.0));
            }
            Inst::Read {
                mode: ReadMode::PackEntry,
                ..
            } => return Err("ReadMode.PackEntry".into()),
            Inst::LimitEnter { .. } => return Err("Inst.LimitEnter".into()),
            Inst::LimitExit => return Err("Inst.LimitExit".into()),
            Inst::Alloc {
                result,
                available,
                region_entry,
                kind,
                place,
                charge,
                overflow,
                size,
                align,
            } => {
                out.instruction_tag("Alloc")?;
                out.operand(&(result, available, region_entry))?;
                if let AllocKind::Own { edge } = kind {
                    out.b(0);
                    self.field(out, edge)?;
                } else {
                    out.operand(kind)?;
                }
                out.operand(&(place, charge, overflow, size, align))?;
            }
            _ => out.operand(op)?,
        }
        Ok(())
    }
}

impl Wire {
    fn edge(&mut self, id: EdgeId, body: &Body) -> Result<()> {
        let edge = &body.edges[id.index()];
        self.u(edge.target.0);
        self.registers(edge.args.get(&body.pools.values).ok_or("Terminator.Args")?)
    }
    fn terminator(&mut self, term: &Terminator, body: &Body) -> Result<()> {
        match *term {
            Terminator::Jump(id) => {
                self.b(64);
                self.edge(id, body)?;
            }
            Terminator::Branch { condition, yes, no } => {
                self.b(65);
                self.u(condition.0);
                self.edge(yes, body)?;
                self.edge(no, body)?;
            }
            Terminator::Switch {
                value,
                arms,
                otherwise,
            } => {
                self.b(66);
                self.u(value.0);
                let arms = arms.get(&body.pools.arms).ok_or("Terminator.Switch")?;
                self.count(arms.len())?;
                for arm in arms {
                    self.w(arm.value);
                    self.edge(arm.edge, body)?;
                }
                self.edge(otherwise, body)?;
            }
            Terminator::Return(values) => {
                self.b(67);
                self.registers(values.get(&body.pools.values).ok_or("Terminator.Return")?)?;
            }
            Terminator::Unreachable => self.b(68),
            Terminator::Raise { cause, cleanup } => {
                self.b(69);
                self.operand(&cause)?;
                self.option(cleanup.map(|b| b.0));
            }
            Terminator::Propagate => self.b(70),
        }
        Ok(())
    }
}

fn check_descriptor(
    m: &Module,
    body: &Body,
    result: ValueId,
    function: FuncId,
    identity: StaticId,
    spawn: Option<SpawnTypes>,
) -> Result<()> {
    if spawn.is_some_and(|s| s.x.index().max(s.r.index()) >= m.types.len()) {
        return Err("Descriptor.Spawn".into());
    }
    let Some(target) = m.functions.get(function.index()) else {
        return Err("Descriptor.Function".into());
    };
    let Some(Ty::Ptr(pt)) = body.values.get(result.index()) else {
        return Err("Descriptor.Result".into());
    };
    if m.pointees.get(pt.index()) != Some(&Pointee::Descriptor(target.signature)) {
        return Err("Descriptor.Signature".into());
    }
    if m.statics
        .get(identity.index())
        .and_then(Static::literal_bytes)
        .is_none()
    {
        return Err("Descriptor.Identity".into());
    }
    Ok(())
}

pub(super) fn lower(m: &Module, entry: FuncId) -> Result<Code> {
    wf::module(m).map_err(|why| format!("invalid validation module: {why}"))?;
    let recipes = layout::compute(&m.types).map_err(|_| "invalid validation layout")?;
    let resolved = native_layout::resolve(std::borrow::Cow::Borrowed(m), &recipes);
    emit(&resolved, entry, &recipes, None)
}

pub(super) fn guest(m: Module, entry: FuncId) -> Result<Code> {
    wf::module(&m).map_err(|why| format!("invalid guest module: {why}"))?;
    let recipes = layout::compute(&m.types).map_err(|_| "invalid guest layout")?;
    let mut m = native_layout::resolve(std::borrow::Cow::Owned(m), &recipes).into_owned();
    let projection = guest::project(&mut m, entry)?;
    let recipes = layout::compute(&m.types).map_err(|_| "invalid guest projection")?;
    emit(&m, entry, &recipes, Some(projection))
}

fn emit(
    m: &Module,
    entry: FuncId,
    recipes: &[RecipeRow],
    guest: Option<guest::Guest>,
) -> Result<Code> {
    let prices = hirsel_core_eval::frame_charges(m, recipes);
    let mut graph = Graph {
        m,
        recipes,
        types: guest.as_ref().map_or(m.types.len(), |g| g.types),
        pointers: guest.as_ref().map_or(m.pointees.len(), |g| g.pointers),
        functions: Vec::new(),
        local: HashMap::new(),
        descriptors: Vec::new(),
        leaves: Vec::new(),
        interned: HashMap::new(),
    };
    graph.intern(entry, None);
    let mut bodies = Wire::default();
    let mut i = 0;
    while i < graph.functions.len() {
        let f = graph.functions[i].0;
        let price = prices[f.index()].ok_or_else(|| graph.reason(f, "Layout.Frame"))?;
        let body = graph
            .function(f, price)
            .map_err(|cause| graph.reason(f, &cause))?;
        bodies.blob(&body.0)?;
        i += 1;
        if i == graph.functions.len() {
            for shape in &m.types[..graph.types] {
                if let Some(cleanup) = shape.finalizer {
                    graph.intern(FuncId(cleanup.0), Some(entry));
                }
            }
        }
    }
    let mut signatures = Wire::default();
    signatures.count(m.signatures.len())?;
    for (i, signature) in m.signatures.iter().enumerate() {
        if guest.as_ref().is_some_and(|g| !g.called[i]) {
            signatures.b(2);
            signatures
                .0
                .extend_from_slice(&normal::abi_signature(m, signature).0);
            continue;
        }
        graph
            .signature(&mut signatures, signature)
            .map_err(|e| graph.reason(entry, &e))?;
    }
    let mut out = graph.layouts().map_err(|e| graph.reason(entry, &e))?;
    out.0.extend_from_slice(&signatures.0);
    out.count(m.statics.len())?;
    for data in &m.statics {
        if matches!(data, Static::Computed { .. } | Static::DataWitness { .. }) {
            return Err(graph.reason(entry, "Static.Unbound"));
        }
        let (align, bytes) = data.native(&m.types, recipes);
        out.w(align.into());
        out.blob(&bytes)?;
        // Constant values contain bits, fields and length-prefixed static
        // bytes. None contains a process address.
        out.u(0);
    }
    out.count(graph.descriptors.len())?;
    for &(f, identity) in &graph.descriptors {
        out.u(graph.local[&f]);
        out.u(identity.0);
        match m.revision_root(f) {
            RevisionRoot::Item(_) => out.b(0),
            RevisionRoot::Intrinsic(id) => {
                out.b(1);
                out.0.extend_from_slice(&intrinsic_revision(&id).0);
            }
        }
    }
    out.count(graph.functions.len())?;
    out.0.extend_from_slice(&bodies.0);
    Ok(Code(out.0))
}

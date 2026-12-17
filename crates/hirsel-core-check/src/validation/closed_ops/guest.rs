use super::*;
use renumber::Renumber;
use std::sync::Arc;

// Signature IDs stay in the checked module's namespace. Only bodies and
// call sites (including indirect calls) require an executable signature.
// A callback field names its ABI without owning its parameters or result.
pub(super) struct Guest {
    pub types: usize,
    pub pointers: usize,
    pub called: Vec<bool>,
}

struct Rows {
    ids: Vec<Option<u32>>,
    order: Vec<usize>,
}

impl Rows {
    fn new(count: usize) -> Self {
        Self {
            ids: vec![None; count],
            order: Vec::new(),
        }
    }

    fn intern(&mut self, row: usize) -> u32 {
        *self.ids[row].get_or_insert_with(|| {
            let id = self.order.len() as u32;
            self.order.push(row);
            id
        })
    }

    fn complete(&mut self) {
        for row in 0..self.ids.len() {
            self.intern(row);
        }
    }
}

struct Uses {
    types: Rows,
    pointers: Rows,
    functions: Rows,
    called: Vec<bool>,
}

impl Renumber for Uses {
    fn ty(&mut self, ty: TypeId) -> TypeId {
        TypeId(self.types.intern(ty.index()))
    }
    fn pointee(&mut self, pt: PtId) -> PtId {
        layout::PtRef(self.pointers.intern(pt.index()))
    }
    fn signature(&mut self, sig: SigId) -> SigId {
        sig
    }
    fn function(&mut self, f: FuncId) -> FuncId {
        self.functions.intern(f.index());
        f
    }
    fn data(&mut self, data: StaticId) -> StaticId {
        data
    }
    fn item(&mut self, item: ItemId) -> ItemId {
        item
    }
}

impl layout::RefMap for Uses {
    fn ty(&mut self, ty: layout::TypeRef) -> layout::TypeRef {
        self.row(ty)
    }
    fn sig(&mut self, sig: layout::SigRef) -> layout::SigRef {
        sig
    }
    fn pointee(&mut self, pt: PtId) -> PtId {
        Renumber::pointee(self, pt)
    }
}

impl Uses {
    fn call(&mut self, signatures: &mut [Signature], sig: SigId) {
        if !std::mem::replace(&mut self.called[sig.index()], true) {
            renumber::signature(self, &mut signatures[sig.index()]);
        }
    }
}

pub(super) fn project(m: &mut Module, entry: FuncId) -> Result<Guest> {
    let mut uses = Uses {
        types: Rows::new(m.types.len()),
        pointers: Rows::new(m.pointees.len()),
        functions: Rows::new(m.functions.len()),
        called: vec![false; m.signatures.len()],
    };
    uses.function(entry);
    for data in &mut m.statics {
        renumber::data(&mut uses, data);
    }
    let (mut functions, mut types, mut pointers) = (0, 0, 0);
    loop {
        if let Some(&i) = uses.functions.order.get(functions) {
            functions += 1;
            let f = &mut m.functions[i];
            uses.call(&mut m.signatures, f.signature);
            let body = f.body.as_mut().ok_or("Descriptor.Body")?;
            for site in &body.calls {
                uses.call(&mut m.signatures, site.signature);
            }
            renumber::body(&mut uses, body);
        } else if let Some(&i) = uses.types.order.get(types) {
            types += 1;
            if let Some(hook) = m.types[i].finalizer {
                let f = FuncId(hook.0);
                super::super::admit(m, f)?;
                uses.function(f);
            }
            Arc::make_mut(&mut m.types[i]).map_refs(&mut uses);
        } else if let Some(&i) = uses.pointers.order.get(pointers) {
            pointers += 1;
            renumber::pointee(&mut uses, &mut m.pointees[i]);
        } else {
            break;
        }
    }

    // Keep a complete, consistently renumbered module for ABI hashes,
    // descriptors and primitive checks. Only the prefixes are materialized.
    uses.types.complete();
    uses.pointers.complete();
    for i in types..m.types.len() {
        let row = uses.types.order[i];
        Arc::make_mut(&mut m.types[row]).map_refs(&mut uses);
    }
    for i in pointers..m.pointees.len() {
        let row = uses.pointers.order[i];
        renumber::pointee(&mut uses, &mut m.pointees[row]);
    }
    for (i, sig) in m.signatures.iter_mut().enumerate() {
        if !uses.called[i] {
            renumber::signature(&mut uses, sig);
        }
    }
    for key in &mut m.instances {
        renumber::instance(&mut uses, key);
    }
    for (i, f) in m.functions.iter_mut().enumerate() {
        if uses.functions.ids[i].is_none_or(|id| id as usize >= functions)
            && let Some(body) = &mut f.body
        {
            renumber::body(&mut uses, body);
        }
    }
    m.types = uses
        .types
        .order
        .iter()
        .map(|&i| m.types[i].clone())
        .collect();
    m.pointees = uses
        .pointers
        .order
        .iter()
        .map(|&i| m.pointees[i].clone())
        .collect();
    Ok(Guest {
        types,
        pointers,
        called: uses.called,
    })
}

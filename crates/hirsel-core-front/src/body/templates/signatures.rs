use super::*;

impl Substitution<'_> {
    fn signature_type(&mut self, old: TypeId) -> TypeId {
        let mut ty = self.ty(old);
        while let Some(target) = crate::layout::view_target(&self.module.types[ty.index()]) {
            ty = TypeId(target.0);
        }
        ty
    }
    pub(super) fn signature(&mut self, old: SigId) -> SigId {
        if let Some(&id) = self.signatures.get(&old) {
            return id;
        }
        let mut sig = self.module.signatures[old.index()].clone();
        self.remap_signature_parts(&mut sig);
        let abi = self.signature_abis.get(&old).cloned().unwrap_or_default();
        let plan = scalar_abi::Plan::signature(self.module, &mut sig, &abi);
        self.plans.insert(old, plan);
        let id = self.intern_signature(sig);
        self.signatures.insert(old, id);
        id
    }
    pub(super) fn raw_signature(&mut self, old: SigId) -> SigId {
        let mut sig = self.module.signatures[old.index()].clone();
        for param in &mut sig.params {
            match param {
                Param::Value(t) => self.ty_val(t),
                Param::Address { place, .. } => self.place(place),
                Param::Own(pt) | Param::Borrow { pt, .. } => *pt = self.pt(*pt),
            }
        }
        for r in &mut sig.results {
            if let Some(pt) = r.pt_mut() {
                *pt = self.pt(*pt);
            }
        }
        sig.dest = sig.dest.map(|id| self.ty(id));
        self.intern_signature(sig)
    }
    fn remap_signature_parts(&mut self, sig: &mut Signature) {
        for param in &mut sig.params {
            match param {
                Param::Value(t) => self.ty_val(t),
                Param::Address { place, .. } => match place {
                    PlaceTy::Declared(id) => *id = self.signature_type(*id),
                    PlaceTy::Value(t) => self.ty_val(t),
                },
                Param::Own(pt) | Param::Borrow { pt, .. } => *pt = self.pt(*pt),
            }
        }
        for r in &mut sig.results {
            if let Some(pt) = r.pt_mut() {
                *pt = self.pt(*pt);
            }
        }
        sig.dest = sig.dest.map(|id| self.signature_type(id));
    }
    pub(super) fn intern_signature(&mut self, sig: Signature) -> SigId {
        if let Some(row) = self.module.signatures.iter().position(|old| *old == sig) {
            return SigId(row as u32);
        }
        let id = SigId(self.module.signatures.len() as u32);
        self.module.signatures.push(sig);
        id
    }
    pub(super) fn fill_shape_codecs(&mut self, old: TypeId, shape: &mut hirsel_core_layout::Shape) {
        shape.codec = shape.codec.map(|f| FuncRef(self.function(FuncId(f.0)).0));
        if shape.codec.is_none()
            && let Some(recipe) = self.codecs.get(&old).cloned()
        {
            shape.codec = self.codec(recipe).map(|f| FuncRef(f.0));
        }
        shape.key_codec = shape
            .key_codec
            .map(|f| FuncRef(self.function(FuncId(f.0)).0));
        if shape.key_codec.is_none()
            && let Some((of, rows)) = self.key_codecs.get(&old).cloned()
        {
            shape.key_codec = self
                .composite_codec(&of, rows, ordered_codec::available)
                .map(|f| FuncRef(f.0));
        }
    }
    pub(super) fn fill_existing_codecs(&mut self, old: TypeId, row: TypeId) {
        if self.module.types[row.index()].codec.is_none() {
            let codec = self.module.types[old.index()]
                .codec
                .map(|f| FuncRef(self.function(FuncId(f.0)).0))
                .or_else(|| {
                    self.codecs
                        .get(&old)
                        .cloned()
                        .and_then(|recipe| self.codec(recipe).map(|f| FuncRef(f.0)))
                });
            if let Some(codec) = codec {
                std::sync::Arc::make_mut(&mut self.module.types[row.index()]).codec = Some(codec);
            }
        }
        if self.module.types[row.index()].key_codec.is_none() {
            let key_codec = self.module.types[old.index()]
                .key_codec
                .map(|f| FuncRef(self.function(FuncId(f.0)).0))
                .or_else(|| {
                    self.key_codecs.get(&old).cloned().and_then(|(of, rows)| {
                        self.composite_codec(&of, rows, ordered_codec::available)
                            .map(|f| FuncRef(f.0))
                    })
                });
            if let Some(key_codec) = key_codec {
                std::sync::Arc::make_mut(&mut self.module.types[row.index()]).key_codec =
                    Some(key_codec);
            }
        }
    }
}

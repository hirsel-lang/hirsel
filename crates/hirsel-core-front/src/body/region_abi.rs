//! Runtime arguments for region generics named in a published result.
use super::*;
use crate::TypeDecl;
use crate::library::Rows;

pub(crate) fn fields(t: &impl TyRead, ty: TyId, root: TyId) -> Vec<Vec<u32>> {
    fn visit(t: &impl TyRead, ty: TyId, root: TyId, path: &mut Vec<u32>, out: &mut Vec<Vec<u32>>) {
        if let TyKind::Tuple(items) = t.kind(ty) {
            for (i, &item) in items.iter().enumerate() {
                path.push(i as u32);
                visit(t, item, root, path, out);
                path.pop();
            }
        } else {
            let mut roots = Vec::new();
            crate::decls::collect_roots(t, ty, &mut roots);
            if roots.contains(&root) {
                out.push(path.clone());
            }
        }
    }
    let mut out = Vec::new();
    visit(t, ty, root, &mut Vec::new(), &mut out);
    out
}

pub(crate) fn bind_inputs(
    t: &impl TyRead,
    params: &[(TyId, u32)],
    root: TyId,
    witness: u32,
    anchors: &mut Vec<Kept>,
) {
    for &(ty, k) in params {
        for fields in fields(t, ty, root) {
            anchors.push(Kept {
                into: Held::Input(k),
                from: hirsel_core_ir::KeptFrom::Region(witness),
                fields,
            });
        }
    }
}

/// Region arguments embedded in region-buffer types (`Writer`, `Builder`,
/// `SpanBuilder`) have a physical witness when a callable receives them across
/// an activation boundary. Ordinary borrow lifetimes (such as `CutInput[in a]`)
/// carry no region buffer and take no runtime region token.
pub(crate) fn external_inputs(
    decls: &Rows<TypeDecl>,
    t: &impl TyRead,
    params: impl Iterator<Item = TyId>,
) -> Vec<TyId> {
    fn resolve(t: &impl TyRead, ty: TyId, env: &[TyId]) -> TyId {
        match *t.kind(ty) {
            TyKind::Param(i) | TyKind::Region(Root::Generic(i)) => {
                env.get(i as usize).copied().unwrap_or(ty)
            }
            _ => ty,
        }
    }
    fn collect_buffer_roots(t: &impl TyRead, ty: TyId, env: &[TyId], roots: &mut Vec<TyId>) {
        let ty = resolve(t, ty, env);
        match t.kind(ty) {
            TyKind::Region(Root::Generic(_) | Root::Local(_) | Root::Parameter(_)) => {
                if !roots.contains(&ty) {
                    roots.push(ty);
                }
            }
            TyKind::Adt(_, args) => {
                for &arg in args {
                    collect_buffer_roots(t, arg, env, roots);
                }
            }
            TyKind::Tuple(items) => {
                for &item in items {
                    collect_buffer_roots(t, item, env, roots);
                }
            }
            TyKind::View(inner) | TyKind::Anchored(inner, _) | TyKind::Array(inner, _) => {
                collect_buffer_roots(t, *inner, env, roots);
            }
            _ => {}
        }
    }
    fn visit(
        decls: &Rows<TypeDecl>,
        t: &impl TyRead,
        ty: TyId,
        env: &[TyId],
        seen: &mut Vec<DeclId>,
        roots: &mut Vec<TyId>,
    ) {
        let ty = resolve(t, ty, env);
        if env.is_empty() && !has_region(t, ty) {
            return;
        }
        match t.kind(ty) {
            TyKind::Adt(d, args) => {
                let decl = &decls[d.index()];
                if matches!(
                    decl.role,
                    Some(Role::Writer | Role::Builder | Role::SpanBuilder)
                ) {
                    for &arg in args {
                        collect_buffer_roots(t, arg, env, roots);
                    }
                    return;
                }
                for &arg in args {
                    visit(decls, t, arg, env, seen, roots);
                }
                if seen.contains(d) {
                    return;
                }
                let child_env: Vec<TyId> = args.iter().map(|&a| resolve(t, a, env)).collect();
                seen.push(*d);
                match &decl.body {
                    DeclBody::Record(fields) => {
                        for f in fields {
                            visit(decls, t, f.ty, &child_env, seen, roots);
                        }
                    }
                    DeclBody::Variant(cases) => {
                        for c in cases {
                            for f in &c.fields {
                                visit(decls, t, f.ty, &child_env, seen, roots);
                            }
                        }
                    }
                    DeclBody::Alias(target) => {
                        visit(decls, t, *target, &child_env, seen, roots);
                    }
                }
                seen.pop();
            }
            TyKind::Tuple(items) => {
                for &ty in items {
                    visit(decls, t, ty, env, seen, roots);
                }
            }
            TyKind::View(inner) | TyKind::Anchored(inner, _) | TyKind::Array(inner, _) => {
                visit(decls, t, *inner, env, seen, roots)
            }
            _ => {}
        }
    }
    let mut roots = vec![];
    let mut seen = vec![];
    for ty in params {
        visit(decls, t, ty, &[], &mut seen, &mut roots);
    }
    roots
}

pub(super) fn generic_regions(decls: &Rows<TypeDecl>, t: &impl TyRead, fd: &FnDecl) -> Vec<TyId> {
    if !fd.generics.iter().any(|g| g.region) {
        return vec![];
    }
    let mut roots = external_inputs(decls, t, fd.params.iter().map(|p| p.ty));
    roots.retain(|r| matches!(t.kind(*r), TyKind::Region(Root::Generic(_))));
    roots
}

impl Cx<'_, '_, '_> {
    pub(super) fn call_region_witnesses(
        &mut self,
        callee: &FnDecl,
        types: &[TyId],
        n: NodeId,
    ) -> Option<Vec<ValueId>> {
        generic_regions(&self.p.decls, &self.t, callee)
            .into_iter()
            .map(|root| {
                let actual = subst(&mut self.t, root, types);
                self.lexical_region(actual, n).or_else(|| {
                    self.gap(n, "a generic region argument has no runtime witness");
                    None
                })
            })
            .collect()
    }

    pub(super) fn lexical_region(&mut self, root: TyId, n: NodeId) -> Option<ValueId> {
        let hidden = if self.capture_frame.is_some() {
            external_inputs(&self.p.decls, &self.t, self.fd.params.iter().map(|p| p.ty))
        } else {
            generic_regions(&self.p.decls, &self.t, &self.fd)
        };
        if let Some(idx) = hidden.iter().position(|&r| r == root) {
            let entry = self.block_params(BlockId(0));
            let value = entry
                .get(entry.len().checked_sub(hidden.len())? + idx)
                .copied()?;
            if self.b.values[value.index()] == self.e.token_ptr(IrTokenKind::Region) {
                return Some(value);
            }
        }
        let slot = match *self.t.kind(root) {
            TyKind::Region(Root::Parameter(i)) => {
                let p = self.fd.params.get(i as usize)?;
                if !self.region_handle(p.ty) {
                    return None;
                }
                *self.binder_at.get(&(p.site.span.start, p.site.span.end))?
            }
            TyKind::Region(Root::Local(slot)) => slot,
            _ => return None,
        };
        let var = self.vars.get(slot as usize).copied().flatten()?;
        if !self.region_handle(var.ty) {
            return None;
        }
        match var.binding {
            Binding::Value(v) => v,
            Binding::Slot(Some(a)) => {
                let ty = self.e.token_ptr(IrTokenKind::Region);
                Some(self.read_bits(a, ty, n))
            }
            Binding::Slot(None) => None,
        }
    }

    pub(super) fn push_callable_region_witnesses(
        &mut self,
        params: &[(Mode, TyId)],
        explicit: &[ValueId],
        out: &mut Vec<Arg>,
        n: NodeId,
    ) -> Option<()> {
        if !explicit.is_empty() {
            out.extend(explicit.iter().copied().map(Arg::Value));
            return Some(());
        }
        for root in external_inputs(&self.p.decls, &self.t, params.iter().map(|p| p.1)) {
            let Some(token) = self.lexical_region(root, n) else {
                self.gap(n, "a callable region argument has no runtime witness");
                return None;
            };
            out.push(Arg::Value(token));
        }
        Some(())
    }
}

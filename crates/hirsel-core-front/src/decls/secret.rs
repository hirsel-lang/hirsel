use super::*;

pub(crate) const PAYLOAD: &str = "Secret requires Bytes or a closed record of two Bytes fields";

impl Program<'_> {
    pub(crate) fn bytes_payload(&self, t: &impl TyRead, ty: TyId) -> bool {
        matches!(t.kind(ty), TyKind::Adt(d, args) if self.decls[d.index()].role == Some(Role::List)
            && args.as_slice() == [scalar(Scalar::U8)])
    }

    pub(crate) fn secret_payload(&self, t: &impl TyRead, ty: TyId) -> bool {
        if self.bytes_payload(t, ty) {
            return true;
        }
        let TyKind::Adt(d, args) = t.kind(ty) else {
            return false;
        };
        let decl = &self.decls[d.index()];
        args.is_empty()
            && decl.generics.is_empty()
            && decl.role.is_none()
            && decl.repr == Repr::Own
            && decl.finalizer.is_none()
            && decl.compact.is_none()
            && decl.extra.as_ref().is_none_or(|e| e.validate.is_none())
            && matches!(&decl.body, DeclBody::Record(fields) if fields.len() == 2
                && fields.iter().all(|f| self.bytes_payload(t, f.ty)))
    }

    pub fn byte_secret(&self, ty: TyId) -> bool {
        matches!(self.types.kind(ty), TyKind::Adt(d, args) if self.decls[d.index()].role == Some(Role::Secret)
            && matches!(args.as_slice(), [t] if self.bytes_payload(&self.types, *t)))
    }

    pub(crate) fn grant_args(&self, ty: TyId, names: &[&str]) -> Option<&[TyId]> {
        let TyKind::Adt(d, args) = self.types.kind(ty) else {
            return None;
        };
        let decl = &self.decls[d.index()];
        (is_grant_type(&decl.path, names)
            && (decl.role != Some(Role::Secret) || self.byte_secret(ty)))
        .then_some(args)
    }
}

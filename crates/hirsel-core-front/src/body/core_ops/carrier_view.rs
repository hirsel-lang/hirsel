use super::*;

impl Cx<'_, '_, '_> {
    /// A whole-carrier view of a place (string.as_bytes, string.view_string) is that place
    /// read as the view's row, as a view of any place is the place itself: no slot and no
    /// header copy. The two rows hold the one same field, so the address agrees with the
    /// place it reads. The view is a fresh pointer, never the owner's value, so it moves and
    /// drops nothing; its anchor freezes the owner for as long as the view lives.
    pub(super) fn carrier_view(
        &mut self,
        value: ValueId,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        if let Ok(Rep::Place(id)) = self.rep(result)
            && let Some(Pointee::Place(PlaceTy::Declared(from))) =
                self.e.pointee_of(self.b.values[value.index()]).cloned()
            && self.live()
            && self.same_carrier(from, id)
        {
            let at = self.address(AddressBase::Value(value), &[], PlaceTy::Declared(id), n);
            return Some(self.pointer(at, n));
        }
        self.runtime_carrier_view(value, result, n)
    }

    /// Two owned single-field record rows whose one field is the same carrier.
    fn same_carrier(&self, a: TypeId, b: TypeId) -> bool {
        let field = |t: TypeId| {
            let row = &self.e.module.types[t.index()];
            match &row.body {
                hirsel_core_layout::Body::Record(fields)
                    if row.repr == LRepr::Own && fields.len() == 1 =>
                {
                    Some(&fields[0].ty)
                }
                _ => None,
            }
        };
        field(a).is_some_and(|f| matches!(f, FieldTy::Seq(_)) && field(b) == Some(f))
    }

    pub(super) fn runtime_carrier_view(
        &mut self,
        value: ValueId,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let id = match self.rep(result) {
            Ok(Rep::Place(id)) => id,
            Ok(_) => {
                self.gap(n, "a carrier view needs its value place");
                return None;
            }
            Err(what) => {
                self.gap(n, what);
                return None;
            }
        };
        let to = self.new_slot(PlaceTy::Declared(id), n);
        self.install_view(to, self.bare(result), value, n)?;
        Some(self.pointer(to, n))
    }
}

use super::*;

impl Cx<'_, '_, '_> {
    pub(super) fn instance_drop(&mut self, vals: &[Option<ValueId>], n: NodeId) -> Option<ValueId> {
        self.runtime_row(
            RtOp::InstanceDrop,
            &[Arg::Value(vals[0]?), Arg::Value(vals[1]?)],
            n,
        );
        None
    }

    pub(super) fn guest_memory(
        &mut self,
        op: GuestOp,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let slot = self.address(
            AddressBase::Value(vals[0]?),
            &[Step::Field(0)],
            PlaceTy::Value(Ty::Scalar(Scalar::U64)),
            n,
        );
        let mut args = vec![Arg::Value(self.pointer(slot, n))];
        for &value in &vals[1..] {
            args.push(Arg::Value(value?));
        }
        let output = match op {
            GuestOp::Size | GuestOp::LoadU64 => PlaceTy::Value(Ty::Scalar(Scalar::U64)),
            GuestOp::LoadU32 => PlaceTy::Value(Ty::Scalar(Scalar::U32)),
            GuestOp::Read => PlaceTy::Declared(self.runtime_type(result, n)?),
            GuestOp::ReadInto | GuestOp::Write | GuestOp::StoreU32 | GuestOp::StoreU64 => {
                self.runtime_row(RtOp::GuestMemory(op), &args, n)?;
                return None;
            }
        };
        let dest = self.new_slot(output, n);
        let value = self.pointer(dest, n);
        args.push(Arg::Value(value));
        self.runtime_row(RtOp::GuestMemory(op), &args, n)?;
        // A failed call leaves the destination uninitialized. In particular,
        // install cleanup for an owned copy only on the success edge.
        match output {
            PlaceTy::Value(ty) => Some(self.read_bits(dest, ty, n)),
            PlaceTy::Declared(_) => {
                self.temp(result, Some(value));
                Some(value)
            }
        }
    }
}

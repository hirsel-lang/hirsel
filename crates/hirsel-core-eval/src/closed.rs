//! The closed length instructions of a sequence carrier and `exchange` (CoreIR
//! normal form 11). Each runs as the load/store sequence a producer wrote before
//! them; the evaluator checks the bounds the body proves.
use super::*;

/// The cleanup a `seq_truncate` leaves: elements `[from, to)` of the carrier's
/// storage at `base`, each `stride` bytes of `element`.
pub(super) struct Cut {
    pub element: FieldTy,
    pub base: u64,
    pub stride: u64,
    pub from: u64,
    pub to: u64,
}

impl<'m, H: Host<'m>> Machine<'m, H> {
    /// The carrier at `carrier`: its address, storage, length, capacity and element.
    fn seq_carrier(
        &mut self,
        b: &Body,
        places: &[(u64, At)],
        carrier: AddressId,
    ) -> (u64, u64, u64, u64, FieldTy) {
        let at = places[carrier.index()].0;
        let Some(FieldTy::Seq(element)) =
            sequence_edge(&self.m.types, b.addresses[carrier.index()].ty)
        else {
            unreachable!("wf: a closed instruction names a sequence carrier")
        };
        let element = (**element).clone();
        self.touch(carrier, at, hirsel_core_layout::SEQ_CARRIER as usize, true);
        let (data, len, cap) = (
            self.load(at, 8),
            self.load(at + 8, 8),
            self.load(at + 16, 8),
        );
        (at, data, len, cap, element)
    }

    pub(super) fn closed(&mut self, b: &Body, places: &[(u64, At)], inst: &Inst) {
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let (at, data, len, cap, element) = self.seq_carrier(b, places, carrier);
                assert!(len < cap, "push onto a full carrier");
                let n = self.stride(&element);
                // A zero-sized element has no storage: its carrier's data may be null.
                if n > 0 {
                    let f = places[from.index()].0;
                    self.touch(from, f, n as usize, false);
                    self.copy_bytes(f, data + len * n, n as usize);
                }
                self.store(at + 8, 8, len + 1);
            }
            Inst::SeqPop { carrier, to } => {
                let (at, data, len, _, element) = self.seq_carrier(b, places, carrier);
                assert!(len > 0, "pop from an empty carrier");
                let n = self.stride(&element);
                self.store(at + 8, 8, len - 1);
                if n > 0 {
                    let t = places[to.index()].0;
                    self.touch(to, t, n as usize, true);
                    self.copy_bytes(data + (len - 1) * n, t, n as usize);
                }
            }
            Inst::Exchange { a, b: other } => {
                let n = self.place_size(b.addresses[a.index()].ty) as usize;
                let (pa, pb) = (places[a.index()].0, places[other.index()].0);
                if n == 0 {
                    return;
                }
                self.touch(a, pa, n, true);
                self.touch(other, pb, n, true);
                let (block, offset) = split(pa);
                assert!(self.mem[block].live, "use of a freed block");
                let saved = self.mem[block].bytes[offset..offset + n].to_vec();
                self.copy_bytes(pb, pa, n);
                self.put(pb, &saved);
            }
            _ => unreachable!("not a closed instruction"),
        }
    }

    /// `seq_truncate`'s length store; the cut elements are the cleanup it returns.
    pub(super) fn truncate(
        &mut self,
        b: &Body,
        vals: &[u64],
        places: &[(u64, At)],
        carrier: AddressId,
        to: ValueId,
    ) -> Cut {
        let (at, data, len, _, element) = self.seq_carrier(b, places, carrier);
        let to = vals[to.index()];
        assert!(to <= len, "truncate past the carrier's length");
        self.store(at + 8, 8, to);
        let stride = self.stride(&element);
        Cut {
            element,
            base: data,
            stride,
            from: to,
            to: len,
        }
    }
}

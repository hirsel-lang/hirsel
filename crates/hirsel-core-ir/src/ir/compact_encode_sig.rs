use super::*;

impl FastVec<'_> {
    pub(super) fn signature(&mut self, sig: &Signature) {
        self.ensure(
            9 + sig.params.len() * 10
                + 9
                + sig.results.len() * 6
                + 6
                + 9
                + sig.anchors.len() * 21
                + sig
                    .anchors
                    .iter()
                    .map(|k| k.fields.len() * 5)
                    .sum::<usize>()
                + 1,
        );
        self.var_u64_u(sig.params.len() as u64);
        for p in &sig.params {
            match *p {
                Param::Value(t) => {
                    self.u8_u(0);
                    self.ty_u(t);
                }
                Param::Address { place, loan } => {
                    self.u8_u(1);
                    self.place_ty_u(place);
                    self.u8_u(loan as u8);
                }
                Param::Own(pt) => {
                    self.u8_u(2);
                    self.var_u32_u(pt.0);
                }
                Param::Borrow { pt, loan } => {
                    self.u8_u(3);
                    self.var_u32_u(pt.0);
                    self.u8_u(loan as u8);
                }
            }
        }
        self.var_u64_u(sig.results.len() as u64);
        for &r in &sig.results {
            match r {
                Result_::Value(t) => {
                    self.u8_u(0);
                    self.ty_u(t);
                }
                Result_::Own(pt) => {
                    self.u8_u(1);
                    self.var_u32_u(pt.0);
                }
                Result_::Borrow(pt) => {
                    self.u8_u(2);
                    self.var_u32_u(pt.0);
                }
            }
        }
        self.opt_u32_u(sig.dest.map(|d| d.0));
        self.var_u64_u(sig.anchors.len() as u64);
        for a in &sig.anchors {
            match a.into {
                Held::Result => self.u8_u(0),
                Held::Input(k) => {
                    self.u8_u(2);
                    self.var_u32_u(k);
                }
                Held::Param(k) => {
                    self.u8_u(1);
                    self.var_u32_u(k);
                }
            }
            self.u8_u(match a.from {
                KeptFrom::Place(_) => 0,
                KeptFrom::Region(_) => 1,
                KeptFrom::RegionOf(_) => 2,
            });
            self.var_u32_u(a.from.parameter());
            self.var_u64_u(a.fields.len() as u64);
            for &f in &a.fields {
                self.var_u32_u(f);
            }
        }
        self.bool_u(sig.never);
    }
}

use super::*;
use crate::protected::{self as entry, Contract};

impl Cx<'_, '_, '_> {
    pub(super) fn runtime_protected(
        &mut self,
        form: u8,
        f: usize,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        if !self.fd.secret_fn
            && !(matches!(form, entry::DRAW | entry::SEAL_PRIVATE)
                && self.fd.path.package_is("core", "1"))
        {
            self.refuse(
                "SECRET-2",
                n,
                "a protected invocation requires a secret fn declaration",
            );
            return None;
        }
        let kids = self.kids(n);
        let target = |i: usize| kids.get(i).and_then(|&k| self.p.target(self.at, k));
        let checked = entry::operands(self.p, target(1), target(2)).and_then(|(k, c)| {
            let contract = Contract::read(self.p, c)?;
            self.protected_kernel_shape(f, form, k, contract.count)?;
            contract.check_typed(self.p, &self.fd, form, n)?;
            Ok((k, entry::identity(self.p, k, form, &contract)?, contract))
        });
        let (kernel, identity, contract) = match checked {
            Ok(checked) => checked,
            Err(message) => {
                self.refuse("CT-1", n, message);
                return None;
            }
        };
        let row = contract.row(form, &identity);
        use entry::qualification::{AUTHORITY, Evidence, RECEIPTS};
        let Ok(evidence) = Evidence::parse(AUTHORITY, RECEIPTS) else {
            self.refuse("CT-1", n, "invalid protected qualification inventory");
            return None;
        };
        let data = self.e.static_row(&row, evidence.has_native(&row));
        let ty = self.e.static_ptr(data);
        let entry_ptr = self.value(ty);
        self.inst(
            Inst::ReadStatic {
                result: entry_ptr,
                data,
            },
            n,
        );
        let u = Ty::Scalar(Scalar::U64);
        let byte = Ty::Scalar(Scalar::U8);
        let count = contract.count;
        let sample = vals[protected_bytes_param(form, count)]?;
        let null = self.konst(self.b.values[sample.index()], 0, n)?;
        let zero = self.konst(u, 0, n)?;
        let (function, signature) = match self.instance_row(kernel, &[], n) {
            Ok(row) => row,
            Err(why) => {
                self.gap(n, why);
                return None;
            }
        };
        let ty = self.e.fn_ptr(signature);
        let code = self.value(ty);
        self.inst(
            Inst::FunctionRef {
                result: code,
                function,
            },
            n,
        );
        let mut keys = [zero; 4];
        for (i, key) in keys[..count].iter_mut().enumerate() {
            *key = self.runtime_key(vals[i + 2]?, n);
        }
        let tail = &vals[2 + count..];
        let request = match form {
            entry::SEAL => [zero, tail[0]?, tail[1]?, tail[2]?, tail[3]?, null, null],
            entry::DISCLOSE => [tail[0]?, tail[1]?, tail[2]?, zero, null, null, tail[3]?],
            entry::REVEAL | entry::COMBINE | entry::UPDATE => {
                [zero, tail[0]?, tail[1]?, zero, null, null, tail[2]?]
            }
            entry::DRAW => [tail[0]?, null, null, zero, null, null, tail[1]?],
            entry::SEAL_PRIVATE => [zero, null, null, zero, null, tail[0]?, null],
            _ => unreachable!("only declared protected forms reach protected lowering"),
        };
        let invoke = RtOp::ProtectedInvoke {
            inputs: count as u8,
            random: matches!(form, entry::DISCLOSE | entry::DRAW),
        };
        let args: Vec<_> = [entry_ptr, code]
            .into_iter()
            .chain(keys)
            .chain(request)
            .map(Arg::Value)
            .collect();
        let [value, tag, _, written] = self.runtime_row(invoke, &args, n)?;
        let ok = self.runtime_compare(byte, tag, 0, n)?;
        self.runtime_result(
            result,
            ok,
            n,
            |cx, to, ty| {
                if let Some(at) =
                    cx.runtime_field(to, &[Step::CaseField { case: 0, field: 0 }], ty, n)
                {
                    cx.runtime_store(at, &[], u, value, n);
                }
            },
            |cx, to, ty| {
                let Some(at) =
                    cx.runtime_field(to, &[Step::CaseField { case: 1, field: 0 }], ty, n)
                else {
                    return;
                };
                if form == entry::SEAL {
                    cx.runtime_secret_error(at, tag, value, written, n);
                } else {
                    cx.runtime_key_error(at, tag, value, written, n);
                }
            },
        )
    }

    fn protected_kernel_shape(
        &self,
        f: usize,
        form: u8,
        k: usize,
        count: usize,
    ) -> Result<(), &'static str> {
        let trailing = match form {
            entry::SEAL | entry::DISCLOSE => 4,
            entry::REVEAL | entry::COMBINE | entry::UPDATE => 3,
            entry::DRAW => 2,
            _ => 1,
        };
        if self.p.fns[f].params.len() != 2 + count + trailing
            || (count == 0) != matches!(form, entry::DRAW | entry::SEAL_PRIVATE)
        {
            return Err("protected input roles must match the operand count");
        }
        let bytes = self.p.fns[f].params[protected_bytes_param(form, count)].ty;
        let kernel = &self.p.fns[k];
        let views = count.max(1) + 5;
        if !kernel.noalloc
            || kernel.result != UNIT
            || kernel.params.len() != views
            || kernel.params.iter().enumerate().any(|(i, p)| {
                let mode = if i + 2 >= views {
                    Mode::Mut
                } else {
                    Mode::View
                };
                p.ty != bytes || p.mode != mode || p.bytes
            })
        {
            return Err("a protected kernel takes ordered byte views and mut scratch and result");
        }
        Ok(())
    }

    /// KeyError: Denied, Invalid and Tampered by tags 1 to 3, else
    /// Capacity(requested, available).
    pub(super) fn runtime_key_error(
        &mut self,
        at: AddressId,
        error: ValueId,
        value: ValueId,
        written: ValueId,
        n: NodeId,
    ) {
        let byte = self.b.values[error.index()];
        let join = self.new_block(&[]);
        for case in 0..3 {
            let Some(this) = self.runtime_compare(byte, error, case as u64 + 1, n) else {
                return;
            };
            let yes = self.new_block(&[]);
            let no = self.new_block(&[]);
            self.runtime_branch(this, yes, no, n);
            self.start(yes);
            self.inst(Inst::SetCase { address: at, case }, n);
            self.jump(join, &[], n);
            self.start(no);
        }
        self.inst(
            Inst::SetCase {
                address: at,
                case: 3,
            },
            n,
        );
        let capacity = self.capacity_ty(n);
        if let Some(field) =
            self.runtime_field(at, &[Step::CaseField { case: 3, field: 0 }], capacity, n)
        {
            self.runtime_capacity(field, value, written, n);
        }
        self.jump(join, &[], n);
        self.start(join);
    }
}

/// A `Bytes` parameter every form declares after `kernel, contract`.
fn protected_bytes_param(form: u8, count: usize) -> usize {
    match form {
        entry::DISCLOSE | entry::DRAW => 3 + count,
        entry::SEAL_PRIVATE => 2,
        _ => 2 + count,
    }
}

impl Emitter {
    /// A read-only row the host reads as `u64` words.
    fn static_row(&mut self, bytes: &[u8], native: bool) -> hirsel_core_ir::StaticId {
        let id = hirsel_core_ir::StaticId(self.module.statics.len() as u32);
        self.module.statics.push(hirsel_core_ir::Static::Bytes {
            align: if native { 4096 } else { 8 },
            bytes: bytes.to_vec(),
        });
        id
    }
}

impl Cx<'_, '_, '_> {
    /// A protected form's kernel and contract are named, never evaluated.
    pub(in crate::body) fn named_operands(&self, f: usize) -> usize {
        let form = protected_form(self.p.core_operations[f]);
        if self.p.fns[f].body.is_none() && form.is_some() {
            2
        } else {
            0
        }
    }
}

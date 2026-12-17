use super::*;

impl FunctionEmitter<'_> {
    /// `rec` is the returnable form's word (`RtOp::Returnable`): its row
    /// takes the word after the context and has the `_rec` symbol.
    pub(super) fn host_call(
        &mut self,
        op: HostOp,
        args: &[Value],
        rec: Option<Value>,
    ) -> Vec<Value> {
        let operand = args.get(1).cloned().unwrap_or(Value::Null);
        let mode = args.get(2).cloned().unwrap_or(int(0));
        let at = self.site_word();
        let mut results = vec![U, K, Ty::Scalar(Scalar::U32), U, K];
        if matches!(op, HostOp::EnvGet | HostOp::EnvName) || op.tls_view() {
            results[0] = P;
        }
        if op.address_outcome() {
            results.extend([K, U, U, Ty::Scalar(Scalar::U16)]);
        } else if op.handshake_outcome() {
            results.extend([U; 4]);
        } else if op == HostOp::ExecSpawn {
            results.extend([U; 3]);
        } else if matches!(op, HostOp::Stat | HostOp::StatFile) {
            results[3] = Ty::Scalar(Scalar::I64);
            results.extend([K, U]);
        }
        let mut values = if let Some(symbol) = op.adapter_symbol() {
            let symbol = if rec.is_some() {
                op.returnable_symbol()
                    .expect("only owned waits have a returnable form")
            } else {
                symbol
            };
            let mut operands = vec![ptr(CONTEXT)];
            operands.extend(rec.clone().map(ptr));
            for (p, value) in RtOp::Host(op).descriptor().params.iter().zip(args) {
                let Some(t) = p.value() else {
                    unreachable!("the host-call descriptor passes every argument as a word")
                };
                operands.push(match t {
                    hirsel_core_ir::RtTy::Ptr(_) => ptr(value.clone()),
                    hirsel_core_ir::RtTy::Scalar(Scalar::Bool) => {
                        let flag = self.cast(Cast::Trunc, &Type::I8, value, &Type::I1);
                        zeroext(Type::I1, flag)
                    }
                    hirsel_core_ir::RtTy::Scalar(Scalar::U8) => zeroext(Type::I8, value.clone()),
                    hirsel_core_ir::RtTy::Scalar(Scalar::U16) => {
                        zeroext(Type::Int(16), value.clone())
                    }
                    hirsel_core_ir::RtTy::Scalar(s) => arg(ty(Ty::Scalar(s)), value.clone()),
                    hirsel_core_ir::RtTy::Vector(_) => unreachable!("host op has no vector param"),
                });
            }
            if let Some(stream) = op.terminal_stream() {
                operands.push(zeroext(Type::I8, int(stream)));
            }
            operands.push(word(at));
            self.native_call(symbol, &results, &operands)
        } else {
            match op {
                op if op.dir_entry() => self.native_call(
                    op.io_symbol(),
                    &results,
                    &[
                        ptr(CONTEXT),
                        zeroext(
                            Type::I8,
                            int(op.provider_code().expect("provider operation")),
                        ),
                        word(args[0].clone()),
                        ptr(operand),
                        ptr(args.get(2).cloned().unwrap_or(Value::Null)),
                        word(at),
                    ],
                ),
                HostOp::ZeroAt => self.native_call(
                    hirsel_core_host_zero_at,
                    &results,
                    &[
                        ptr(CONTEXT),
                        word(args[0].clone()),
                        word(args[1].clone()),
                        word(args[2].clone()),
                        word(at),
                    ],
                ),
                HostOp::ReadAt | HostOp::WriteAt => self.native_call(
                    hirsel_core_host_at,
                    &results,
                    &[
                        ptr(CONTEXT),
                        zeroext(
                            Type::I8,
                            int(op.provider_code().expect("provider operation")),
                        ),
                        word(args[0].clone()),
                        word(args[1].clone()),
                        ptr(args[2].clone()),
                        word(at),
                    ],
                ),
                HostOp::Rename | HostOp::RenameDir => self.native_call(
                    if op == HostOp::RenameDir {
                        hirsel_core_host_rename_dir
                    } else {
                        hirsel_core_host_rename
                    },
                    &results,
                    &[
                        ptr(CONTEXT),
                        word(args[0].clone()),
                        ptr(args[1].clone()),
                        ptr(args[2].clone()),
                        word(at),
                    ],
                ),
                HostOp::SleepUntil | HostOp::WaitUntil => self.native_call(
                    if op == HostOp::WaitUntil {
                        hirsel_core_host_wait_until
                    } else {
                        hirsel_core_host_sleep_until
                    },
                    &results,
                    &[
                        ptr(CONTEXT),
                        word(args[0].clone()),
                        word(args[1].clone()),
                        word(at),
                    ],
                ),
                HostOp::SleepUntilWall => self.native_call(
                    hirsel_core_host_sleep_until_wall,
                    &results,
                    &[
                        ptr(CONTEXT),
                        word(args[0].clone()),
                        word(args[1].clone()),
                        word(at),
                    ],
                ),
                _ => self.native_call(
                    op.io_symbol(),
                    &results,
                    &[
                        ptr(CONTEXT),
                        zeroext(
                            Type::I8,
                            int(op.provider_code().expect("provider operation")),
                        ),
                        word(args[0].clone()),
                        ptr(operand),
                        zeroext(Type::I8, mode),
                        word(at),
                    ],
                ),
            }
        };
        // Every provider row returns its status last (`runtime_call` branches on it):
        // a tape refuses any of them before issue (CAP-9).
        let status = values.remove(4);
        match op {
            HostOp::WallMs | HostOp::MonoNs | HostOp::BootNs => values.truncate(1),
            HostOp::Random | HostOp::Stopped => values.clear(),
            _ => {}
        }
        values.push(status);
        values
    }
}

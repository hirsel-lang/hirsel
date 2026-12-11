//! An append keeps its child, result and continuation in the caller's activation
//! until the checked closure returns, including across a frame-class transfer.
use super::*;

const APPEND_BYTES: u64 = 96;
const BUILD_BYTES: u64 = 168;
const RESULT: i128 = 56;
const LOCAL: Local = Local::Named("writer.append");

impl Dfn<'_, '_> {
    pub(in crate::core::compute) fn writer_scratch(&self) -> u64 {
        self.body
            .calls
            .iter()
            .map(|c| match c.callee {
                Callee::Runtime(RtOp::BuildStream { .. }) => BUILD_BYTES,
                Callee::Runtime(RtOp::WriterAppend { .. } | RtOp::WriterField { .. }) => {
                    APPEND_BYTES
                }
                _ => 0,
            })
            .max()
            .unwrap_or(0)
    }

    pub(in crate::core::compute) fn writer_local(&mut self) {
        let bytes = self.writer_scratch();
        if self.frame.is_none() && bytes > 0 {
            self.code.sink.alloca(LOCAL, &Type::bytes(bytes), 8);
        }
    }

    fn writer_buffer(&mut self) -> Value {
        if let Some(frame) = &self.frame {
            self.own(frame.writer_buffer)
        } else {
            LOCAL.into()
        }
    }

    pub(in crate::core::compute) fn writer_callback(
        &mut self,
        op: RtOp,
        args: &[Arg],
        fail: Option<BlockId>,
    ) -> Lower<()> {
        let scratch = self.writer_buffer();
        let site = (self.site.clone(), Type::I64);
        let (callback, build, field_info) = match op {
            RtOp::WriterAppend { callback } => (callback, None, None),
            RtOp::WriterField {
                row,
                case,
                field,
                callback,
            } => {
                let rec = hirsel_core_layout::writer::encode::record_plan(
                    &self.module().types,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                )
                .ok_or_else(|| Lowering("invalid compact record plan".into()))?
                .encode();
                (callback, None, Some((rec, u64::from(field))))
            }
            RtOp::BuildStream { callback, output } => (
                callback,
                Some(
                    hirsel_core_ir::writer_build(
                        self.module(),
                        self.input.recipes,
                        callback,
                        output,
                    )
                    .ok_or_else(|| Lowering("invalid root writer".into()))?
                    .result,
                ),
                None,
            ),
            _ => unreachable!("writer callback opcode"),
        };
        let info = hirsel_core_ir::writer_callback(self.module(), self.input.recipes, callback)
            .ok_or_else(|| Lowering("invalid writer callback".into()))?;
        let (plan, signature) = (info.plan(), info.signature);
        let start = if let Some(result) = build {
            let begin = [
                (scratch.clone(), Type::Ptr),
                self.arg(args[0]),
                self.arg(args[1]),
                self.arg(args[2]),
                (int(plan), Type::I64),
                (int(result), Type::I64),
                site.clone(),
            ];
            self.rt("hirsel_rt_begin_build", &begin)
        } else if let Some((rec, field)) = field_info {
            let begin = [
                self.arg(args[0]),
                (scratch.clone(), Type::Ptr),
                self.arg(args[3]),
                (int(rec), Type::I64),
                (int(field), Type::I64),
                (int(plan), Type::I64),
                site.clone(),
            ];
            self.rt("hirsel_rt_writer_begin_field", &begin)
        } else {
            let begin = [
                self.arg(args[0]),
                (scratch.clone(), Type::Ptr),
                self.arg(args[3]),
                (int(plan), Type::I64),
                site.clone(),
            ];
            self.rt("hirsel_rt_writer_begin_append", &begin)
        }
        .unwrap();
        self.stop_test();
        let bad = self.cmp(Predicate::Eq, &Type::I32, &start, &int(2));
        self.branch_failure(&bad, fail, None);
        let ready = self.cmp(Predicate::Eq, &Type::I32, &start, &int(1));
        let invoke = self.label("append");
        let done = self.label("appended");
        self.cond(&ready, invoke, done);
        self.block(invoke);
        let (closure, _) = self.arg(args[if build.is_some() { 3 } else { 2 }]);
        let code = self.load_at(&Type::I32, &closure, 4);
        let env_at = self.offset_word(&closure, compute_rt::OWN_FN_ENV);
        let env = self.load_at(&Type::I32, &env_at, 4);
        let result = self.offset(&scratch, RESULT);
        let arguments = [
            (result, Type::Ptr),
            (env, Type::I32),
            (scratch, Type::Ptr),
            self.arg(args[1]),
        ];
        if self.plan.classes.direct_site(self.module(), signature) {
            let mut sig = site_signature(self.module(), signature);
            let mut values: Vec<_> = arguments
                .iter()
                .zip(&sig.params)
                .map(|((v, t), p)| self.code.coerce(v, t, &p.ty))
                .collect();
            if self.plan.classes.options.site_word == classify::SiteWord::Indirect {
                values.push(self.site.clone());
            } else {
                sig.params.pop();
            }
            let pointer = self.code.coerce(&code, &Type::I32, &Type::Ptr);
            self.flush_steps();
            self.effect(Operation::Call(
                &sig,
                &pointer,
                &values,
                &CallAttrs::default(),
            ));
            self.reload_steps();
            self.stop_test();
        } else {
            let args: Vec<_> = arguments
                .iter()
                .map(|(v, t)| self.code.cell_in(v, t))
                .collect();
            let offsets = cells([compute_rt::FRAME_CELL; 4]).0;
            self.transfer(&code, &args, &offsets);
        }
        let scratch = self.writer_buffer();
        let status = if let Some(result) = build {
            self.rt(
                "hirsel_rt_receive_build",
                &[
                    (scratch, Type::Ptr),
                    (int(plan), Type::I64),
                    (int(result), Type::I64),
                    site,
                ],
            )
        } else if let Some((rec, field)) = field_info {
            self.rt(
                "hirsel_rt_writer_receive_field",
                &[
                    (scratch, Type::Ptr),
                    (int(rec), Type::I64),
                    (int(field), Type::I64),
                    (int(plan), Type::I64),
                    site,
                ],
            )
        } else {
            self.rt(
                "hirsel_rt_writer_receive_append",
                &[(scratch, Type::Ptr), (int(plan), Type::I64), site],
            )
        }
        .unwrap();
        let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
        self.branch_failure(&failed, fail, None);
        self.br(done);
        self.block(done);
        Ok(())
    }
}

use super::*;

impl Dfn<'_, '_> {
    pub(super) fn writer_runtime(
        &mut self,
        op: RtOp,
        signature: SigId,
        a: &[(Value, Type)],
        site: (Value, Type),
        fail: Option<BlockId>,
    ) -> Lower<()> {
        match op {
            RtOp::SealBuilder { .. } => {
                let status = self
                    .rt(
                        "hirsel_rt_seal_builder",
                        &[
                            a[0].clone(),
                            a[1].clone(),
                            a[3].clone(),
                            a[4].clone(),
                            a[5].clone(),
                            a[6].clone(),
                            a[7].clone(),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::FreezeSpan { .. } => {
                let status = self
                    .rt("hirsel_rt_freeze_span", &[a[0].clone(), a[1].clone(), site])
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::LocatorStep { input: row, output } => {
                let table = hirsel_core_layout::writer::element::table(
                    &self.module().types,
                    self.input.recipes,
                    hirsel_core_layout::TypeRef(row.0),
                    hirsel_core_layout::TypeRef(output.0),
                )
                .expect("checked sequence step projection");
                let global = self.code.unit.unwrap_program(table);
                let status = self
                    .rt(
                        "hirsel_rt_locator_step",
                        &[
                            a[0].clone(),
                            a[1].clone(),
                            a[2].clone(),
                            (Value::global(global), Type::Ptr),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::SeqIndexElement { input: row, output } => {
                let table = hirsel_core_layout::writer::element::seq_index_table(
                    &self.module().types,
                    self.input.recipes,
                    hirsel_core_layout::TypeRef(row.0),
                    hirsel_core_layout::TypeRef(output.0),
                )
                .expect("checked SeqIndex element projection");
                let global = self.code.unit.unwrap_program(table);
                let status = self
                    .rt(
                        "hirsel_rt_seq_index_element",
                        &[
                            a[0].clone(),
                            a[1].clone(),
                            a[2].clone(),
                            (Value::global(global), Type::Ptr),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::WriterEmitPlain { input } => {
                let sig = &self.module().signatures[signature.index()];
                let hirsel_core_ir::Param::Own(pt) = sig.params[0] else {
                    unreachable!("checked plain writer target");
                };
                let hirsel_core_ir::Pointee::Writer(ref target) =
                    self.module().pointees[pt.index()]
                else {
                    unreachable!("checked plain writer pointee");
                };
                let table = hirsel_core_layout::writer::encode::value_table(
                    &self.module().types,
                    self.input.recipes,
                    target,
                    hirsel_core_layout::TypeRef(input.0),
                )
                .expect("checked plain writer encoding");
                let global = self.code.unit.unwrap_program(table);
                let status = self
                    .rt(
                        "hirsel_rt_writer_emit_plain",
                        &[
                            a[0].clone(),
                            a[2].clone(),
                            a[3].clone(),
                            a[4].clone(),
                            a[5].clone(),
                            (Value::global(global), Type::Ptr),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::WriterCase { row, case } => {
                let plan = hirsel_core_layout::writer::encode::record_plan(
                    &self.module().types,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                )
                .expect("checked compact variant plan")
                .encode();
                let status = self
                    .rt(
                        "hirsel_rt_writer_case",
                        &[a[0].clone(), a[2].clone(), (int(plan), Type::I64), site],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::WriterFieldScalar {
                row,
                case,
                field,
                scalar,
            } => {
                let rec = hirsel_core_layout::writer::encode::record_plan(
                    &self.module().types,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                )
                .expect("checked compact record plan")
                .encode();
                let status = self
                    .rt(
                        "hirsel_rt_writer_field_scalar",
                        &[
                            a[0].clone(),
                            a[2].clone(),
                            a[3].clone(),
                            (int(rec), Type::I64),
                            (int(u64::from(field)), Type::I64),
                            (int(scalar.writer_leaf_code()), Type::I64),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::WriterFieldValue {
                row,
                case,
                field,
                input,
            } => {
                let rec = hirsel_core_layout::writer::encode::record_plan(
                    &self.module().types,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                )
                .expect("checked compact record plan")
                .encode();
                let table = hirsel_core_layout::writer::encode::field_table(
                    &self.module().types,
                    self.input.recipes,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                    field,
                    hirsel_core_layout::TypeRef(input.0),
                )
                .expect("checked compact field value encoding");
                let global = self.code.unit.unwrap_program(table);
                let status = self
                    .rt(
                        "hirsel_rt_writer_field_value",
                        &[
                            a[0].clone(),
                            a[2].clone(),
                            a[3].clone(),
                            (int(rec), Type::I64),
                            (int(u64::from(field)), Type::I64),
                            (Value::global(global), Type::Ptr),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            RtOp::WriterFinishRecord { row, case } => {
                let plan = hirsel_core_layout::writer::encode::record_plan(
                    &self.module().types,
                    hirsel_core_layout::TypeRef(row.0),
                    case,
                )
                .expect("checked compact record plan")
                .encode();
                let status = self
                    .rt(
                        "hirsel_rt_writer_finish_record",
                        &[
                            a[0].clone(),
                            a[2].clone(),
                            a[3].clone(),
                            a[4].clone(),
                            (int(plan), Type::I64),
                            site,
                        ],
                    )
                    .unwrap();
                self.stop_test();
                let failed = self.cmp(Predicate::Ne, &Type::I32, &status, &int(0));
                self.branch_failure(&failed, fail, None);
            }
            _ => unreachable!("dispatched only for writer/locator runtime ops"),
        }
        Ok(())
    }

    pub(super) fn release_plain_node(&mut self, node: ValueId) {
        let n = self.pointer(node);
        let (live, done) = (self.label("live"), self.label("released"));
        let null = self.cmp(Predicate::Eq, &Type::I64, &n, &int(0));
        self.cond(&null, done, live);
        self.block(live);
        let c = self.load_at(&Type::I64, &n, 8);
        let c = self.bin(Binary::Sub, &Type::I64, &c, &int(1));
        self.store_at(&Type::I64, &c, &n, 8);
        let last = self.cmp(Predicate::Eq, &Type::I64, &c, &int(0));
        let free = self.label("free");
        self.cond(&last, free, done);
        self.block(free);
        self.rt("hirsel_rt_free_value", &[(n, Type::I64)]);
        self.br(done);
        self.block(done);
    }
}

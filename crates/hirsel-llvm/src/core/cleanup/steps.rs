//! A resumable inline value performs one cursor step. Its caller owns the
//! drain loop and supplies the first suspension record in its own descriptor.
use super::*;

pub(in crate::core) type InlineSteps = std::collections::BTreeMap<TypeRef, InlineStep>;
pub(in crate::core) struct InlineStep {
    width: u64,
    points: Vec<Option<u64>>,
}

pub(in crate::core) struct Points {
    pub(super) cursors: Vec<Option<u64>>,
    relative: bool,
}
impl Points {
    pub(super) fn block() -> Self {
        Self {
            cursors: Vec::new(),
            relative: false,
        }
    }
}

const FIRST: Local = Local::Named("first_point");
const OWNER: Local = Local::Named("site_owner");
const PARAMS: [Local; 6] = [
    Local::PAYLOAD,
    Local::CURSOR,
    Local::WORKLIST,
    FIRST,
    Local::CALLER_SITE,
    OWNER,
];

fn signature() -> FnSig {
    FnSig {
        extension: Extension::Zero,
        ..FnSig::plain(
            Type::I1,
            [
                Type::Ptr,
                Type::I64,
                Type::Ptr,
                Type::I64,
                Type::I64,
                Type::I64,
            ],
        )
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit(
    module: &Module,
    target: Target,
    recipes: &[hirsel_core_layout::RecipeRow],
    failures: &failure::Failures,
    facts: bool,
    roots: impl Iterator<Item = usize>,
    sink: &mut dyn Sink,
    items: &mut Items,
) -> Result<()> {
    // By-value layout is acyclic. Emit children first so each parent can
    // relocate their cursor ranks without expanding their code.
    let mut pending: Vec<_> = roots.map(|t| (TypeRef(t as u32), false)).collect();
    let empty = Body::default();
    while let Some((t, visited)) = pending.pop() {
        let Some(drop) = &recipes[t.index()].drop else {
            continue;
        };
        if module.types[t.index()].repr == Repr::Resource || items.inline_steps.contains_key(&t) {
            continue;
        }
        if !visited {
            pending.push((t, true));
            for f in drop.fields.iter().flatten() {
                let mut field = &f.ty;
                while let FieldTy::Array(child, _) = field {
                    field = child;
                }
                if let FieldTy::Inline(child) = field {
                    pending.push((*child, false));
                }
            }
            continue;
        }
        let name = format!("core_inline_step_{}", t.0);
        sink.cleanup_plan(
            &name,
            "inline_step",
            &source::cleanup_row_layout(&recipes[t.index()]),
        );
        // A shared subtree must stay shared through release optimization.
        sink.begin_function(
            &name,
            &signature(),
            &PARAMS,
            &FnAttrs {
                inline: Inline::Never,
                ..FnAttrs::private()
            },
        );
        context_reg::load(sink, target);
        let mut e = glue_emitter(
            module,
            recipes,
            failures,
            facts,
            &empty,
            abi::Return::internal_on_target(target, &[]),
            false,
            Local::CALLER_SITE.into(),
            sink,
            items,
        );
        e.caller_site_owner = OWNER.into();
        e.fixed_point = Some(Points {
            cursors: Vec::new(),
            relative: true,
        });
        e.fixed_rank = Some(0);
        let width = e.inline_step_body(t, &Local::PAYLOAD.into(), &Local::CURSOR.into())?;
        e.block(Label::plain("resume"));
        e.ret(&Type::I1, &true.into());
        let points = e.fixed_point.take().unwrap().cursors;
        e.items.inline_steps.insert(t, InlineStep { width, points });
        e.sink.end_function();
    }
    Ok(())
}

impl FunctionEmitter<'_> {
    pub(in crate::core) fn mechanical_count(&self, field: &FieldTy) -> u64 {
        match field {
            FieldTy::Seq(_) if hirsel_core_layout::storage_free(&self.module.types, field) => 0,
            FieldTy::Box(_)
            | FieldTy::Rc(_)
            | FieldTy::Arc(_)
            | FieldTy::Seq(_)
            | FieldTy::Columns(_)
            | FieldTy::Map(_, _)
            | FieldTy::FrozenBytes
            | FieldTy::Shared(_) => 1,
            FieldTy::Inline(t) if self.recipes[t.index()].drop.is_none() => 0,
            FieldTy::Inline(t) if self.module.types[t.index()].repr == Repr::Resource => 1,
            FieldTy::Inline(t) => self.items.inline_steps[t].width,
            FieldTy::Array(e, n) => self.mechanical_count(e) * n,
            FieldTy::Handle(hirsel_core_layout::Handle::Capability) => 0,
            FieldTy::Handle(_) | FieldTy::Code(_) | FieldTy::CodeSlot(_) | FieldTy::OwnFn(_) => 1,
            FieldTy::Scalar(_)
            | FieldTy::Vector(_)
            | FieldTy::Fn(_)
            | FieldTy::Ptr(_)
            | FieldTy::BorrowMut(_)
            | FieldTy::Descriptor(_)
            | FieldTy::RegionRef(_)
            | FieldTy::ScopedFn(_)
            | FieldTy::Dest
            | FieldTy::Writer
            | FieldTy::View(_)
            | FieldTy::Mut(_)
            | FieldTy::SealedBuilder(_)
            | FieldTy::Locator(_)
            | FieldTy::Text
            | FieldTy::FixedSpan(_)
            | FieldTy::SeqSpan(_)
            | FieldTy::IndexedSpan(_)
            | FieldTy::Link(_) => 0,
        }
    }

    // A buffer or runtime-owned cursor has no fixed-frame suspension record.
    // Zero stays zero at every depth. A fixed frame numbers records from one.
    fn first_point(&mut self) -> Value {
        let Some(plan) = &self.fixed_point else {
            return int(0);
        };
        let offset = plan.cursors.len() as u64;
        if !plan.relative {
            return int(offset + 1);
        }
        let first = FIRST.into();
        if offset == 0 {
            return first;
        }
        let numbered = self.cmp(Predicate::Ne, &Type::I64, &first, &int(0));
        let next = self.bin(Binary::Add, &Type::I64, &first, &int(offset));
        self.select(&Type::I64, &numbered, &next, &int(0))
    }

    pub(in crate::core) fn next_point(&mut self) -> Value {
        let point = self.first_point();
        if let Some(plan) = &mut self.fixed_point {
            plan.cursors.push(self.fixed_rank.map(|rank| rank + 1));
        }
        point
    }

    pub(super) fn call_inline_step(&mut self, t: TypeRef, p: &Value, local: &Value) {
        let point = self.first_point();
        if let Some(plan) = &mut self.fixed_point {
            plan.cursors
                .extend(self.items.inline_steps[&t].points.iter().map(|cursor| {
                    self.fixed_rank
                        .zip(*cursor)
                        .map(|(base, cursor)| base + cursor)
                }));
        }
        let completed = self.call(
            &signature(),
            &Value::global(format!("core_inline_step_{}", t.0)),
            &[
                p.clone(),
                local.clone(),
                Local::WORKLIST.into(),
                point,
                self.caller_site.clone(),
                self.caller_site_owner.clone(),
            ],
            &CallAttrs::default(),
        );
        if self.fixed_point.as_ref().is_some_and(|p| p.relative) {
            self.ret(&Type::I1, &completed);
        } else {
            let suspended = Label::new("suspended", self.counter());
            self.cond(&completed, Label::plain("resume"), suspended);
            self.block(suspended);
            self.ret(&Type::I1, &FALSE);
        }
    }

    fn inline_step_body(&mut self, t: TypeRef, p: &Value, local: &Value) -> Result<u64> {
        let i64 = Type::I64;
        let n = self.counter();
        let drop = self.recipes[t.index()].drop.as_ref().unwrap();
        // Step 0 of a row with a finalizer runs it and yields nothing;
        // it may fail, which goes into the worklist's byte (FAIL-10).
        let first = u64::from(drop.finalizer.is_some());
        if first == 1 {
            let now = self.cmp(Predicate::Eq, &i64, local, &int(0));
            let finalize = Label::new("finalize", n);
            let fields = Label::new("fields", n);
            self.cond(&now, finalize, fields);
            self.block(finalize);
            let list = Value::Local(Local::WORKLIST);
            let failed = self.offset(&list, memory_layout::WORKLIST_FAILED as u64);
            self.finalize(t.index(), p, &failed);
            self.br(Label::plain("resume"));
            self.block(fields);
        }
        let tag = self.fixed(TypeId(t.0)).tag;
        let row_label = |row: usize| Label {
            name: "row",
            n: n as u32,
            edge: row as u32,
        };
        if let Some(tag) = tag {
            let tagvalue = self.case_value(&tag, p);
            let arms: Vec<_> = (1..drop.fields.len())
                .map(|row| (row as i128, row_label(row)))
                .collect();
            self.effect(Operation::Switch(
                &Type::I32,
                &tagvalue,
                row_label(0),
                &arms,
            ));
        } else {
            self.br(row_label(0));
        }
        let rank = self.fixed_rank;
        let mut width = first;
        for (row, fields) in drop.fields.iter().enumerate() {
            self.block(row_label(row));
            let mut offset = first;
            for f in fields {
                let at = self.offset(p, f.offset);
                self.fixed_rank = rank.map(|r| r + offset);
                self.mechanical_field(&f.ty, &at, local, offset)?;
                offset += self.mechanical_count(&f.ty);
            }
            width = width.max(offset);
            self.br(Label::plain("resume"));
        }
        self.fixed_rank = rank;
        Ok(width)
    }
}

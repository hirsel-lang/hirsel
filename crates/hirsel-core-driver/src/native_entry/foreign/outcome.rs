use super::*;
use cranelift_codegen::ir::condcodes::IntCC;
use hirsel_code_admission::foreign_header::Outcome;
use hirsel_core_layout::{Row, Tag, TypeRef, case_word, compute, read_case};

fn row(name: &str, body: Body, carried: Carried) -> Row {
    Row::new(Shape {
        presentation: Default::default(),
        name: name.into(),
        repr: Repr::Own,
        carried,
        body,
        finalizer: None,
        clone: None,
        codec: None,
        key_codec: None,
        grant: 0,
        send: true,
        held: None,
    })
}

fn field(ty: FieldTy) -> Field {
    Field {
        name: "0".into(),
        ty,
    }
}

fn case(name: &str, ty: Option<FieldTy>) -> Case {
    Case {
        name: name.into(),
        fields: ty.into_iter().map(field).collect(),
    }
}

fn fixed(rows: &[Row]) -> Result<Vec<Fixed>> {
    compute(rows)
        .map_err(|e| format!("{e:?}"))?
        .iter()
        .map(|recipe| {
            let Layout::Fixed(layout) = &recipe.layout else {
                return Err("a foreign result requires a fixed layout".into());
            };
            Ok(layout.clone())
        })
        .collect()
}

fn handle_rows() -> Vec<Row> {
    vec![
        row(
            "foreign.Ptr",
            Body::Record(vec![field(FieldTy::Scalar(Scalar::U64))]),
            Carried::Value(Ty::Scalar(Scalar::U64)),
        ),
        row(
            "Option[foreign.Ptr]",
            Body::Variant(vec![
                case("None", None),
                case("Some", Some(FieldTy::Inline(TypeRef(0)))),
            ]),
            Carried::Address,
        ),
    ]
}

fn tag_type(tag: Tag) -> ir::Type {
    ir::Type::int((8 * tag.width) as u16).unwrap()
}

fn write_case(f: &mut Code<'_, '_>, dest: Value, layout: &Fixed, case: u32) {
    let tag = layout.tag.unwrap();
    if let Some(word) = case_word(&tag, case) {
        let value = f.b.ins().iconst(tag_type(tag), word as i64);
        f.store(value, dest, tag.offset as i32);
    }
}

fn discriminator(f: &mut Code<'_, '_>, src: Value, layout: &Fixed) -> Value {
    let tag = layout.tag.unwrap();
    let value = f.load(tag_type(tag), src, tag.offset as i32);
    let word = as_word(f, value);
    read_case(&tag, f, word)
}

pub(super) fn option(f: &mut Code<'_, '_>, dest: Value, bits: Value) -> Result<()> {
    let rows = fixed(&handle_rows())?;
    let layout = &rows[1];
    let tag = layout.tag.unwrap();
    let none = f.constant(case_word(&tag, 0).unwrap());
    let some = f.constant(case_word(&tag, 1).unwrap());
    let case = f.b.ins().select(bits, some, none);
    let case = from_word(f, case, tag_type(tag));
    f.store(case, dest, tag.offset as i32);
    f.store(bits, dest, layout.offsets[1][0] as i32);
    Ok(())
}

pub(super) struct OutcomeLayout {
    outer: Fixed,
    error: Fixed,
}

impl OutcomeLayout {
    fn new(reply: Return<'_>, error: Outcome) -> Result<Self> {
        let mut rows = vec![];
        let value = match reply {
            // The Result carries the resource block pointer, never its fields.
            Return::Instance(_) => FieldTy::Scalar(Scalar::U64),
            Return::Bytes => FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U8))),
            Return::Unit => {
                rows.push(row("()", Body::Record(vec![]), Carried::Nothing));
                FieldTy::Inline(TypeRef(0))
            }
            Return::Scalar(s) => FieldTy::Scalar(s),
            Return::New(_) => {
                rows = handle_rows();
                FieldTy::Inline(TypeRef(1))
            }
        };
        let cases = error
            .cases()
            .iter()
            .enumerate()
            .map(|(i, name)| {
                case(
                    name,
                    (i == error.exit()).then_some(FieldTy::Scalar(Scalar::U32)),
                )
            })
            .collect();
        let err = FieldTy::Inline(TypeRef(rows.len() as u32));
        rows.push(row(error.name(), Body::Variant(cases), Carried::Address));
        rows.push(row(
            "Result",
            Body::Variant(vec![case("Ok", Some(value)), case("Error", Some(err))]),
            Carried::Address,
        ));
        let mut layouts = fixed(&rows)?;
        Ok(Self {
            outer: layouts.pop().unwrap(),
            error: layouts.pop().unwrap(),
        })
    }

    pub(super) fn request(f: &mut Code<'_, '_>, reply: Option<Scalar>) -> Result<(Self, Value)> {
        let layout = Self::new(reply.map_or(Return::Unit, Return::Scalar), Outcome::Request)?;
        let dest = f.stack(
            layout.outer.size as u32,
            layout.outer.align.trailing_zeros() as u8,
        );
        Ok((layout, dest))
    }

    pub(super) fn respond(
        &self,
        f: &mut Code<'_, '_>,
        src: Value,
        out: Value,
        reply: Option<Scalar>,
    ) {
        let error = discriminator(f, src, &self.outer);
        let (stop, ok) = f.if_nonzero(error);
        f.b.switch_to_block(stop);
        let request = f.b.ins().iadd_imm_s(src, self.outer.offsets[1][0] as i64);
        let tag = discriminator(f, request, &self.error);
        let (trap, exit) = f.if_nonzero(tag);
        f.b.switch_to_block(trap);
        let word = f.constant(v4::REQUESTED_TRAP.into());
        return_stop(f, out, word);
        f.b.switch_to_block(exit);
        let code = f.load(
            I32,
            request,
            self.error.offsets[usize::from(v4::REQUEST_EXIT)][0] as i32,
        );
        let word = as_word(f, code);
        let word = f.b.ins().ishl_imm_s(word, i64::from(v4::EXIT_SHIFT));
        let word = f.b.ins().bor_imm_s(word, i64::from(v4::REQUESTED_EXIT));
        return_stop(f, out, word);
        f.b.switch_to_block(ok);
        if let Some(scalar) = reply {
            let value = f.load(scalar_type(scalar), src, self.outer.offsets[0][0] as i32);
            let word = as_word(f, value);
            f.store(word, out, 0);
        }
    }
}

fn return_stop(f: &mut Code<'_, '_>, out: Value, word: Value) {
    f.store(word, out, 0);
    let code = f.b.ins().iconst(I8, i64::from(v4::TYPED_BOUNDARY_STOP));
    f.b.ins().return_(&[code]);
}

pub(super) fn deliver(
    f: &mut Code<'_, '_>,
    reply: Return<'_>,
    dest: Value,
    status: Value,
    result: Value,
    [ctx, descriptor, site]: [Value; 3],
) -> Result<()> {
    let OutcomeLayout { outer, error } = OutcomeLayout::new(reply, Outcome::GuestStop)?;
    let (other, ok) = f.if_nonzero(status);
    f.b.switch_to_block(other);
    let typed =
        f.b.ins()
            .icmp_imm_s(IntCC::Equal, status, i64::from(v4::TYPED_BOUNDARY_STOP));
    let (stop, failed) = f.if_nonzero(typed);
    f.b.switch_to_block(failed);
    f.b.ins().return_(&[status]);
    f.b.switch_to_block(stop);
    write_case(f, dest, &outer, 1);
    let at = outer.offsets[1][0];
    let tag = error.tag.unwrap();
    let bits = f.load(I64, result, 0);
    let case = from_word(f, bits, tag_type(tag));
    f.store(case, dest, (at + tag.offset) as i32);
    let code = f.b.ins().ushr_imm_s(bits, i64::from(v4::EXIT_SHIFT));
    let code = f.b.ins().ireduce(I32, code);
    f.store(
        code,
        dest,
        (at + error.offsets[usize::from(v4::REQUESTED_EXIT)][0]) as i32,
    );
    let done = f.b.ins().iconst(I8, i64::from(v4::OK));
    f.b.ins().return_(&[done]);
    f.b.switch_to_block(ok);
    let at = outer.offsets[0][0];
    match reply {
        Return::Instance(_) => {
            let block = f.value_call(
                "hirsel_core_contained_own_v4",
                I64,
                &[ctx, descriptor, result, site],
            )?;
            let (owned, refused) = f.if_nonzero(block);
            f.b.switch_to_block(refused);
            let failure = f.b.ins().iconst(I8, i64::from(v4::RECORDED_CAUSE));
            f.b.ins().return_(&[failure]);
            f.b.switch_to_block(owned);
            f.store(block, dest, at as i32);
        }
        Return::Bytes => {
            for offset in [0, 8, 16] {
                let word = f.load(I64, result, offset);
                f.store(word, dest, at as i32 + offset);
            }
        }
        Return::Unit => {}
        Return::Scalar(s) => {
            let bits = f.load(I64, result, 0);
            let value = from_word(f, bits, scalar_type(s));
            f.store(value, dest, at as i32);
        }
        Return::New(_) => {
            let bits = f.load(I64, result, 0);
            let value = f.b.ins().iadd_imm_s(dest, at as i64);
            option(f, value, bits)?;
        }
    }
    write_case(f, dest, &outer, 0);
    f.b.ins().return_(&[status]);
    Ok(())
}

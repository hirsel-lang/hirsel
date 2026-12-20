use crate::decode::{Debit, DecodeError, DecodeResult};

use hirsel_core_layout::{Body, Field, FieldTy, Layout, RecipeRow, Repr, Row, TypeRef, Width};

#[derive(Clone, Copy, PartialEq)]
enum Visit {
    Inline,
    Done,
}
pub(crate) fn check_frame<'a>(
    shapes: &'a [Row],
    recipes: &[RecipeRow],
    field: &'a FieldTy,
    width: Width,
    scratch: &Debit<'_>,
) -> DecodeResult<()> {
    const INVALID: DecodeError = DecodeError::Malformed("invalid writer element layout");
    enum Step<'a> {
        Field(&'a FieldTy, bool),
        End(TypeRef),
    }
    let mut roots = Vec::new();
    scratch.reserve(&mut roots, 1)?;
    roots.push(field);
    let mut states = Vec::new();
    scratch.reserve(&mut states, shapes.len())?;
    states.resize(shapes.len(), None);
    let mut work = Vec::new();
    while let Some(root) = roots.pop() {
        scratch.reserve(&mut work, 1)?;
        work.push(Step::Field(root, true));
        while let Some(step) = work.pop() {
            scratch.poll()?;
            let (ty, element) = match step {
                Step::End(t) => {
                    states[t.index()] = Some(Visit::Done);
                    continue;
                }
                Step::Field(ty, element) => (ty, element),
            };
            match ty {
                FieldTy::Scalar(_) | FieldTy::Text => {}
                FieldTy::Inline(t) => {
                    let row = shapes.get(t.index()).ok_or(INVALID)?;
                    let packed = row.repr == Repr::Own && element;
                    if !packed && !matches!(row.repr, Repr::Compact(_)) {
                        return Err(INVALID);
                    }
                    match states[t.index()] {
                        Some(Visit::Inline) => return Err(INVALID),
                        Some(Visit::Done) => continue,
                        None => {}
                    }
                    let layout = &recipes.get(t.index()).ok_or(INVALID)?.layout;
                    let valid = match (&row.body, layout, packed) {
                        (Body::Record(fields), Layout::Fixed(_), true) => {
                            !fields.is_empty()
                                && fields.iter().all(|f| match f.ty {
                                    FieldTy::Scalar(_) => true,
                                    FieldTy::Inline(t) => {
                                        shapes.get(t.index()).is_some_and(|r| r.repr == Repr::Own)
                                    }
                                    _ => false,
                                })
                        }
                        (Body::Record(fields), Layout::Compact(_), false) => !fields.is_empty(),
                        (Body::Variant(cases), Layout::Compact(_), false) => !cases.is_empty(),
                        _ => false,
                    };
                    if !valid {
                        return Err(INVALID);
                    }
                    states[t.index()] = Some(Visit::Inline);
                    scratch.reserve(&mut work, 1)?;
                    work.push(Step::End(*t));
                    let mut push = |fields: &'a [Field]| -> DecodeResult<()> {
                        scratch.reserve(&mut work, fields.len())?;
                        work.extend(fields.iter().map(|f| Step::Field(&f.ty, packed)));
                        Ok(())
                    };
                    match &row.body {
                        Body::Record(fields) => push(fields)?,
                        Body::Variant(cases) => cases.iter().try_for_each(|c| push(&c.fields))?,
                    }
                }
                FieldTy::FixedSpan(elem) => {
                    if fixed_extent(recipes, width, elem).is_none_or(|n| n == 0) {
                        return Err(INVALID);
                    }
                    scratch.reserve(&mut work, 1)?;
                    work.push(Step::Field(elem, true));
                }
                FieldTy::SeqSpan(elem) | FieldTy::IndexedSpan(elem) => {
                    scratch.reserve(&mut roots, 1)?;
                    roots.push(elem);
                }
                _ => return Err(INVALID),
            }
        }
    }
    Ok(())
}

fn fixed_extent(recipes: &[RecipeRow], width: Width, ty: &FieldTy) -> Option<u64> {
    match ty {
        FieldTy::Scalar(s) => Some(s.size()),
        FieldTy::Inline(t) => {
            let recipe = recipes.get(t.index())?;
            match &recipe.layout {
                Layout::Fixed(_) => recipe.logical_size,
                Layout::Compact(c) => c.at(width).fixed_extent,
            }
        }
        _ => None,
    }
}

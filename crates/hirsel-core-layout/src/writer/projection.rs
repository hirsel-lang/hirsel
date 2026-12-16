use super::{
    clone::{self, locator_target},
    extent,
};
use crate::{Body, Encoding, FieldTy, Layout, Pos, RecipeRow, Row, TypeRef, Width};

fn push(program: &mut Vec<u8>, word: u64) {
    program.extend(word.to_le_bytes());
}

pub fn table(
    rows: &[Row],
    recipes: &[RecipeRow],
    input: TypeRef,
    output: TypeRef,
    case: u32,
    field: u32,
) -> Option<Vec<u8>> {
    let FieldTy::Inline(parent) = locator_target(rows, input)? else {
        return None;
    };
    let row = rows.get(parent.index())?;
    let fields = match &row.body {
        Body::Record(fields) if case == 0 => fields,
        Body::Variant(cases) => &cases.get(case as usize)?.fields,
        _ => return None,
    };
    let ty = &fields.get(field as usize)?.ty;
    let target = locator_target(rows, output)?;
    let link = match (ty, target) {
        (ty, target) if ty == target => false,
        (FieldTy::Link(t), FieldTy::Inline(target)) if t == target => true,
        (FieldTy::Inline(t), FieldTy::Inline(target)) => {
            let optional = rows.get(t.index())?;
            if !matches!(optional.repr, crate::Repr::Compact(_)) {
                return None;
            }
            let Body::Variant(cases) = &optional.body else {
                return None;
            };
            let [none, some] = cases.as_slice() else {
                return None;
            };
            if !none.fields.is_empty()
                || !matches!(some.fields.as_slice(),[f] if f.ty == FieldTy::Link(*target))
            {
                return None;
            }
            true
        }
        _ => return None,
    };
    let Layout::Compact(layout) = &recipes.get(parent.index())?.layout else {
        return None;
    };
    let mut program = vec![0; 32];
    for width in Width::ALL {
        let start = program.len() as u64;
        let slot = 8 * width.index();
        program[slot..slot + 8].copy_from_slice(&start.to_le_bytes());
        let recipe = layout.at(width);
        let (tag, expected) = match recipe.tag {
            Some(tag) if tag.offset == 0 && tag.encoding == Encoding::Direct => {
                (tag.width, u64::from(case))
            }
            Some(tag)
                if matches!(tag.encoding, Encoding::Niche {dataful, start:0, first, last} if dataful == case && first == last)
                    && tag.offset == 0 =>
            {
                (tag.width, u64::MAX)
            }
            Some(_) => return None,
            None => (0, 0),
        };
        push(&mut program, tag);
        push(&mut program, expected);
        push(&mut program, u64::from(link));
        let positions = recipe.fields.get(case as usize)?;
        let mut current = field as usize;
        let mut predecessors = vec![];
        loop {
            match positions.get(current)?.pos {
                Pos::At(n) => {
                    push(&mut program, n);
                    break;
                }
                Pos::After { field, plus } => {
                    let before = field as usize;
                    if before >= current {
                        return None;
                    }
                    predecessors.push((before, plus));
                    current = before;
                }
            }
        }
        push(&mut program, predecessors.len() as u64);
        for (index, plus) in predecessors.into_iter().rev() {
            let previous = extent::table(recipes, &fields[index].ty)?;
            push(&mut program, plus);
            push(&mut program, previous.len() as u64);
            program.extend(previous);
        }
    }
    let output_plan = program.len() as u64;
    program[24..32].copy_from_slice(&output_plan.to_le_bytes());
    if link {
        program.extend(u64::MAX.to_le_bytes());
    } else {
        program.extend(clone::clone_table(rows, recipes, output)?);
    }
    Some(program)
}

pub fn range(
    program: &[u8],
    width: u64,
    at: u64,
    len: u64,
    read: impl Fn(u64, usize) -> u64,
) -> Option<(u64, u64, u64)> {
    let slot = match width {
        2 => 0,
        4 => 1,
        8 => 2,
        _ => return None,
    };
    let header = program.as_chunks::<8>().0.first_chunk::<4>()?;
    let entry = usize::try_from(u64::from_le_bytes(header[slot])).ok()?;
    let (fields, tail) = program
        .get(entry..)?
        .as_chunks::<8>()
        .0
        .split_first_chunk::<5>()?;
    let [tag, case, link, offset, predecessors] = fields.map(u64::from_le_bytes);
    if at.checked_add(tag)? > len {
        return None;
    }
    if tag != 0 {
        let value = read(at, tag as usize);
        let matches = if case == u64::MAX {
            value != 0
        } else {
            value == case
        };
        if !matches {
            return None;
        }
    }
    let mut pos = at.checked_add(offset)?;
    let mut rest = tail.as_flattened();
    for _ in 0..predecessors {
        let (plus, tail) = rest.split_first_chunk::<8>()?;
        let (bytes, tail) = tail.split_first_chunk::<8>()?;
        let bytes = usize::try_from(u64::from_le_bytes(*bytes)).ok()?;
        let (table, next) = tail.split_at_checked(bytes)?;
        pos =
            extent::skip(table, width, pos, len, &read)?.checked_add(u64::from_le_bytes(*plus))?;
        rest = next;
    }
    let output = usize::try_from(u64::from_le_bytes(header[3])).ok()?;
    let plan = program.get(output..)?;
    if link == 0 {
        return clone::range(plan, width, pos, len, read);
    }
    if pos.checked_add(width)? > len || plan != u64::MAX.to_le_bytes() {
        return None;
    }
    let distance = read(pos, width as usize);
    if distance == 0 {
        return None;
    }
    Some((0, len, pos.checked_sub(distance)?))
}

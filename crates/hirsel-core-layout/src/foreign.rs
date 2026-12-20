use crate::{Body, Carried, Encoding, FieldTy, Repr, Scalar, Shape, Tag, Ty};

pub fn foreign_kind(shape: &Shape) -> Option<&str> {
    let kind = shape
        .name
        .strip_prefix("core@1/foreign/Ptr[")?
        .strip_suffix(']')?;
    (shape.repr == Repr::Own
        && shape.carried == Carried::Value(Ty::Scalar(Scalar::U64))
        && shape.finalizer.is_none()
        && matches!(&shape.body, Body::Record(fields) if matches!(fields.as_slice(),
            [field] if field.ty == FieldTy::Scalar(Scalar::U64))))
    .then_some(kind)
}

pub fn next_foreign_handle(
    mut words: &[u64],
    before: Option<u64>,
    mut load: impl FnMut(u64, u64) -> u64,
) -> u64 {
    let mut best = 0;
    while !words.is_empty() {
        let offset = words[0];
        let length = words[1] as usize * 7;
        let (conditions, remaining) = words[2..].split_at(length);
        let active = conditions.chunks_exact(7).all(|condition| {
            let [offset, width, case, dataful, first, last, start] = condition else {
                unreachable!("chunks_exact divides the condition table into seven-word rows")
            };
            let tag = Tag {
                offset: *offset,
                width: *width,
                encoding: if *dataful == u64::MAX {
                    Encoding::Direct
                } else {
                    Encoding::Niche {
                        dataful: *dataful as u32,
                        first: *first as u32,
                        last: *last as u32,
                        start: *start,
                    }
                },
            };
            u64::from(crate::case_of(&tag, load(*offset, *width))) == *case
        });
        if active {
            let ordinal = load(offset, 8);
            if before.is_none_or(|before| ordinal < before) {
                best = best.max(ordinal);
            }
        }
        words = remaining;
    }
    best
}

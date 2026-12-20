use super::*;

pub(super) fn parse(l: &mut Line<'_>) -> R<RaiseCause> {
    Ok(match l.next()? {
        "unwrap" if l.peek().is_some_and(|t| t.starts_with('a') && t != "at") => {
            RaiseCause::Unwrap(Some(AddressId(l.id('a')?)))
        }
        "unwrap" => RaiseCause::Unwrap(None),
        "bounds" => RaiseCause::Bounds,
        "fail" => RaiseCause::Fail(AddressId(l.id('a')?)),
        "assert" => {
            let op = l.next()?;
            let op =
                CompareOp::from_name(op).ok_or_else(|| format!("unknown comparison `{op}`"))?;
            let text = AddressId(l.id('a')?);
            l.expect(",")?;
            let left = AddressId(l.id('a')?);
            l.expect(",")?;
            RaiseCause::Assert {
                text,
                left,
                right: AddressId(l.id('a')?),
                op,
            }
        }
        "capacity" => {
            let requested = l.value()?;
            l.expect(",")?;
            RaiseCause::Capacity {
                requested,
                available: l.value()?,
            }
        }
        c => return Err(format!("unknown cause `{c}`")),
    })
}

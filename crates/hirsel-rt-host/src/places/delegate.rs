//! Convert the core Places method arguments to the fixed DelegateReq/DelegateReply
//! value codec used on the Hub lifecycle stream. The request is the argument of a
//! numbered `09` issue on the called slot.
use super::{
    Answer, Designation, ENSURE, ENSURE_FROM, INSPECT, INTENT_IN_DOUBT, LIST, PUBLISH, REMOVE,
    RESOLVE_CUT, STAGE_ASSETS, Slot, UNAVAILABLE, UPGRADE, take_field,
};

const DENIED: u8 = 4;
const MALFORMED: u8 = 22;
const TOO_LARGE: u8 = 21;
const MAX: usize = 65536;

fn append_field(out: &mut Vec<u8>, field: &[u8]) -> Result<(), u8> {
    if field.len().saturating_add(4) > MAX.saturating_sub(out.len()) {
        return Err(TOO_LARGE);
    }
    out.extend_from_slice(&(field.len() as u32).to_le_bytes());
    out.extend_from_slice(field);
    Ok(())
}

pub(super) fn in_partition(key: &[u8], partition: &[u8]) -> bool {
    let Some(mut tail) = key.strip_prefix(partition) else {
        return false;
    };
    if tail.is_empty() {
        return false;
    }
    while !tail.is_empty() {
        // A component must fit in this bounded key, so its shortest length
        // takes at most three bytes.
        let mut length = 0usize;
        let mut shift = 0;
        loop {
            let Some((&byte, rest)) = tail.split_first() else {
                return false;
            };
            tail = rest;
            length |= usize::from(byte & 127) << shift;
            if byte < 128 {
                if shift != 0 && byte == 0 {
                    return false;
                }
                break;
            }
            shift += 7;
            if shift > 14 {
                return false;
            }
        }
        let Some(rest) = tail.get(length..) else {
            return false;
        };
        tail = rest;
    }
    true
}

/// A delegated grant's scope: its stamped partition refined by every prefix it was
/// narrowed to, and its one template, if any. Disjoint prefixes or templates leave nothing.
fn scope<'a>(d: &'a Designation, partition: &'a [u8]) -> Result<(&'a [u8], Option<&'a [u8]>), u8> {
    let mut scope = partition;
    for prefix in &d.prefixes {
        if prefix.starts_with(scope) {
            scope = prefix;
        } else if !scope.starts_with(prefix) {
            return Err(DENIED);
        }
    }
    let template = d.template().ok_or(DENIED)?;
    if template.is_some_and(|t| t.len() != 32) {
        return Err(DENIED);
    }
    Ok((scope, template))
}

/// A delegated grant's `0c` tail: `param ‖ 1 ‖ len ‖ scope ‖ t ‖ [len ‖ hash] ‖ 00`, the
/// scope already reduced as for a `09`.
pub(super) fn link_tail(d: &Designation) -> Result<Vec<u8>, u8> {
    let Slot::Called(Some(partition)) = &d.slot else {
        return Err(DENIED);
    };
    let (scope, template) = scope(d, partition)?;
    let mut tail = d.param.to_le_bytes().to_vec();
    tail.extend(1u64.to_le_bytes());
    tail.extend((scope.len() as u64).to_le_bytes());
    tail.extend_from_slice(scope);
    tail.extend(u64::from(template.is_some()).to_le_bytes());
    if let Some(t) = template {
        tail.extend((t.len() as u64).to_le_bytes());
        tail.extend_from_slice(t);
    }
    tail.push(0);
    Ok(tail)
}

pub(super) fn frame(d: &Designation, request: &[u8]) -> Result<Vec<u8>, u8> {
    let Slot::Called(Some(partition)) = &d.slot else {
        return Err(DENIED);
    };
    let Some((&op, mut input)) = request.split_first() else {
        return Err(MALFORMED);
    };
    let (scope, template) = scope(d, partition)?;
    let mut body = Vec::new();
    append_field(&mut body, scope)?;
    body.extend_from_slice(&u32::from(template.is_some()).to_le_bytes());
    if let Some(t) = template {
        append_field(&mut body, t)?;
    }
    if !matches!(op, ENSURE | LIST) {
        body.extend_from_slice(&2u32.to_le_bytes());
        append_field(&mut body, request)?;
        return Ok(body);
    }
    body.extend_from_slice(&u32::from(op == LIST).to_le_bytes());
    if op == ENSURE {
        let key = take_field(&mut input).ok_or(MALFORMED)?;
        let seed = take_field(&mut input).ok_or(MALFORMED)?;
        if !input.is_empty() {
            return Err(MALFORMED);
        }
        if key.len() > MAX {
            return Err(TOO_LARGE);
        }
        append_field(&mut body, key)?;
        append_field(&mut body, seed)?;
    } else {
        let (&flag, rest) = input.split_first().ok_or(MALFORMED)?;
        input = rest;
        body.extend_from_slice(&u32::from(flag).to_le_bytes());
        match flag {
            0 => (),
            1 => append_field(&mut body, take_field(&mut input).ok_or(MALFORMED)?)?,
            _ => return Err(MALFORMED),
        }
        let limit = u64::from_le_bytes(input.try_into().map_err(|_| MALFORMED)?);
        body.extend_from_slice(&u32::try_from(limit).map_err(|_| MALFORMED)?.to_le_bytes());
    }
    if body.len() > MAX {
        return Err(TOO_LARGE);
    }
    Ok(body)
}

fn word(input: &mut &[u8]) -> Option<u32> {
    let (word, more) = input.split_first_chunk::<4>()?;
    *input = more;
    Some(u32::from_le_bytes(*word))
}

fn field<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let n = word(input)? as usize;
    let (field, more) = input.split_at_checked(n)?;
    *input = more;
    Some(field)
}

fn emit(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

fn reach(input: &mut &[u8], out: &mut Vec<u8>) -> Option<()> {
    for _ in 0..2 {
        let text = std::str::from_utf8(field(input)?).ok()?;
        emit(out, text.as_bytes());
    }
    Some(())
}

fn refused(input: &mut &[u8]) -> Option<Answer> {
    let mut payload = Vec::new();
    let tag = match word(input)? {
        0 => {
            let kind = u8::try_from(word(input)?).ok()?;
            let n = match kind {
                0 | 2..=4 | 13 => u64::from(word(input)?),
                1 | 5..=9 | 14 => {
                    let (n, rest) = input.split_first_chunk::<8>()?;
                    *input = rest;
                    u64::from_le_bytes(*n)
                }
                10..=12 => 0,
                _ => return None,
            };
            payload.push(kind);
            payload.extend_from_slice(&n.to_le_bytes());
            1
        }
        1 => 2,
        2 => 3,
        3 => 4,
        4 => 5,
        5 => 6,
        6 => 10,
        7 => 24,
        8 => 21,
        _ => return None,
    };
    Some((tag, payload))
}

// Outer exchange statuses 20..24 overlap the fork protocol's cut and binding refusals.
pub(super) fn transport_status(op: u8, status: u64) -> u64 {
    match (op, status) {
        (ENSURE | LIST, _) | (_, 3..=5 | 10) => status,
        (_, 22) => u64::from(DENIED),
        (_, 23 | 24) if super::guarded_intent(op) => u64::from(INTENT_IN_DOUBT),
        (REMOVE | INSPECT, 23 | 24) => 24,
        (REMOVE | INSPECT, 21) => 21,
        _ => u64::from(UNAVAILABLE),
    }
}

fn word64(input: &mut &[u8]) -> Option<u64> {
    let (n, rest) = input.split_first_chunk::<8>()?;
    *input = rest;
    Some(u64::from_le_bytes(*n))
}

fn text(input: &mut &[u8]) -> Option<()> {
    std::str::from_utf8(take_field(input)?).ok().map(|_| ())
}

fn publication_reply(op: u8, tag: u8, mut body: &[u8]) -> Option<()> {
    match tag {
        0 if op == STAGE_ASSETS => return Some(()),
        0 => {
            if take_field(&mut body)?.len() != 32 {
                return None;
            }
            take_field(&mut body)?;
            for _ in 0..word64(&mut body)? {
                text(&mut body)?;
                let [0 | 1, rest @ ..] = body.get(32..)? else {
                    return None;
                };
                body = rest;
            }
        }
        1 => return super::valid_full(body).then_some(()),
        4 if body.is_empty() => (),
        4 | 7 | 9 => text(&mut body)?,
        8 => {
            for _ in 0..word64(&mut body)? {
                text(&mut body)?;
            }
        }
        5 | 10 => (),
        _ => return None,
    }
    body.is_empty().then_some(())
}

fn managed_answer(op: u8, mut input: &[u8]) -> Option<Answer> {
    if word(&mut input)? != 2 {
        return None;
    }
    let (&tag, payload) = field(&mut input)?.split_first()?;
    if !input.is_empty() {
        return None;
    }
    match op {
        PUBLISH | STAGE_ASSETS => publication_reply(op, tag, payload)?,
        REMOVE | INSPECT | UPGRADE | ENSURE_FROM | RESOLVE_CUT
            if super::valid_management_reply(Some(op), tag, payload) =>
        {
            ()
        }
        _ => return None,
    }
    Some((tag, payload.to_vec()))
}

pub(super) fn answer(op: u8, mut input: &[u8]) -> Option<Answer> {
    if !matches!(op, ENSURE | LIST) {
        return managed_answer(op, input);
    }
    if word(&mut input)? != u32::from(op == LIST) {
        return None;
    }
    let result = match word(&mut input)? {
        0 => {
            let mut out = Vec::new();
            if op == ENSURE {
                let tag = word(&mut input)?;
                if tag > 1 {
                    return None;
                }
                out.push(u8::from(tag == 0));
                reach(&mut input, &mut out)?;
            } else {
                let count = word(&mut input)?;
                out.extend_from_slice(&u64::from(count).to_le_bytes());
                for _ in 0..count {
                    emit(&mut out, field(&mut input)?);
                    reach(&mut input, &mut out)?;
                }
            }
            (0, out)
        }
        1 => refused(&mut input)?,
        _ => return None,
    };
    input.is_empty().then_some(result)
}

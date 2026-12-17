use super::*;
use hirsel_client::protocol::{Frame, Group, Server, StreamId};

pub(super) fn result(
    bytes: &[u8],
    offer: &PermissionOffer,
    request: app::Id,
    result: &Schema,
) -> Result<Value, Error> {
    if bytes == [4] {
        return Err("App permission denied".into());
    }
    // The delivery status is one byte. FrontResult::Answer is a codec variant.
    let body = bytes
        .strip_prefix(&[0])
        .and_then(|reply| reply.strip_prefix(&1u32.to_le_bytes()))
        .ok_or("unknown App delivery outcome")?;
    let Frame::Batch(version, Server::Holder, 0, groups, done, local, queued, None, None) =
        hirsel_client::codec::decode::<Frame>(body).map_err(|_| "invalid App result frame")?
    else {
        return Err("expected App result batch".into());
    };
    if !queued.is_empty() || groups.len() + done.len() + local.len() != 1 {
        return Err("ambiguous App result".into());
    }
    let outcome = match (offer.kind, offer.recovery) {
        (Kind::Compute, None) | (Kind::Transact, Some(Recovery::Unrecovered)) => {
            &local
                .first()
                .filter(|row| row.id == 1)
                .ok_or("expected single local App reply")?
                .outcome
        }
        (Kind::Transact, Some(Recovery::Recovered)) => {
            let stream = hirsel_client::codec::decode::<StreamId>(&request)
                .map_err(|_| "malformed App request")?;
            &done
                .first()
                .filter(|row| row.stream == stream && row.p == 0)
                .ok_or("mismatched App transaction receipt")?
                .outcome
        }
        (Kind::Query, None) => {
            let [Group::Complete(1, value, rows, covers)] = groups.as_slice() else {
                return Err("expected complete App query".into());
            };
            if !rows.is_empty() || !covers.is_empty() {
                return Err("missing App slot declarations".into());
            }
            return Ok(
                json!({"tag":"Cut","version":version,"complete":true,"basis":"live","rows":[],"slots":[],"coverage":[],"retention":null,"value":super::super::decode(result,value)?}),
            );
        }
        _ => return Err("unsupported App operation".into()),
    };
    let frame = Schema::read(hirsel_bundled::FRAME_SCHEMA)?;
    let index = frame
        .definitions()
        .iter()
        .position(|d| d["name"].as_str().map(super::super::short) == Some("Outcome"))
        .ok_or("missing Outcome schema")?;
    let schema = Schema::value(json!([19, index]), frame.definitions().to_vec());
    let bytes = hirsel_client::codec::encode(outcome).map_err(|_| "malformed App outcome")?;
    let outcome = super::super::decode(&schema, &bytes)?;
    super::super::decode_outcome(result, outcome)
}

use super::super::session::{SiteCheck, SiteStatus};

fn hostname(name: &[u8]) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && name.split(|b| *b == b'.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with(b"-")
                && !label.ends_with(b"-")
                && label
                    .iter()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        })
}

pub(super) fn order(ticket: u64, authority: &str, check: &SiteCheck) -> Option<Vec<u8>> {
    if !hostname(authority.as_bytes()) {
        return None;
    }
    let mut order = vec![10];
    order.extend_from_slice(&ticket.to_le_bytes());
    match check {
        SiteCheck::Wire => order.push(0),
        SiteCheck::Browser(issuer, until) if issuer.len() == 32 && *until > 0 => {
            order.push(1);
            order.extend_from_slice(issuer);
            order.extend_from_slice(&until.to_le_bytes());
        }
        SiteCheck::Browser(..) => return None,
        SiteCheck::Withdraw => order.push(2),
    }
    order.extend_from_slice(authority.as_bytes());
    Some(order)
}

pub(super) fn status(body: &[u8]) -> Option<SiteStatus> {
    match body {
        [0] => Some(SiteStatus::Unavailable),
        [1] => Some(SiteStatus::Wire),
        [2, data @ ..] => {
            let (fields, name) = data.split_at_checked(80)?;
            hostname(name).then_some(())?;
            Some(SiteStatus::Served(
                fields[..32].to_vec(),
                u64::from_le_bytes(fields[32..40].try_into().ok()?),
                u64::from_le_bytes(fields[40..48].try_into().ok()?),
                fields[48..80].to_vec(),
                std::str::from_utf8(name).ok()?.to_owned(),
            ))
        }
        _ => None,
    }
}

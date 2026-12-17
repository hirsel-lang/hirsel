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

#[test]
fn site_orders_and_served_evidence_are_exact() {
    let host = "a.test";
    let pin = vec![3; 32];
    let mut wire = vec![10];
    wire.extend(7u64.to_le_bytes());
    let mut expected = wire.clone();
    expected.push(0);
    expected.extend(host.as_bytes());
    assert_eq!(order(7, host, &SiteCheck::Wire), Some(expected.clone()));
    expected[9] = 2;
    assert_eq!(order(7, host, &SiteCheck::Withdraw), Some(expected));
    let mut browser = wire;
    browser.push(1);
    browser.extend(&pin);
    browser.extend(100u64.to_le_bytes());
    browser.extend(host.as_bytes());
    assert_eq!(
        order(7, host, &SiteCheck::Browser(pin.clone(), 100)),
        Some(browser)
    );
    assert!(order(7, "*.test", &SiteCheck::Wire).is_none());
    assert!(order(7, host, &SiteCheck::Browser(vec![0; 31], 100)).is_none());
    let mut notice = vec![2];
    notice.extend(&pin);
    notice.extend(90u64.to_le_bytes());
    notice.extend(4u64.to_le_bytes());
    notice.extend([8; 32]);
    assert!(status(&notice).is_none());
    notice.extend(host.as_bytes());
    assert_eq!(
        status(&notice),
        Some(SiteStatus::Served(pin, 90, 4, vec![8; 32], host.into()))
    );
    notice.push(0);
    assert!(status(&notice).is_none());
    assert!(status(&[1, 0]).is_none());
}

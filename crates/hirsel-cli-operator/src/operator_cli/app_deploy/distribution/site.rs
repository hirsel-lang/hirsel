use super::Failure;
use crate::operator::{SiteEnvironment, SiteReview};
use hirsel_code_admission::app::CheckedPlan;
use hirsel_core_ids::{hex, launch::ClassFront};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PREFIX: &str = "deploy.site.";

pub(in crate::operator_cli) fn reviews(
    plan: &CheckedPlan,
    settings: &mut Vec<String>,
) -> Result<Vec<SiteReview>, Failure> {
    let bad = |why: &str| Failure::input("site", why.to_owned());
    let mut rows = BTreeMap::new();
    for arg in settings.iter().filter_map(|s| s.strip_prefix(PREFIX)) {
        let ((hub, param), value) = arg
            .split_once('=')
            .and_then(|(key, value)| Some((key.rsplit_once('.')?, value)))
            .ok_or_else(|| {
                bad("expected deploy.site.HUB.PARAM=SUFFIX,hosted|dev,ISSUER,UNTIL_MS")
            })?;
        let mut parts = value.split(',');
        let suffix = parts.next().unwrap();
        let environment = match parts.next() {
            Some("hosted") => SiteEnvironment::Hosted,
            Some("dev") => SiteEnvironment::Dev,
            _ => return Err(bad("expected hosted or dev browser trust")),
        };
        let issuer = parts
            .next()
            .and_then(hex::decode_lower_32)
            .ok_or_else(|| bad("expected SHA-256 of the issuing certificate SPKI"))?;
        let until_ms = parts
            .next()
            .and_then(|s| {
                s.parse::<u64>()
                    .ok()
                    .filter(|n| *n != 0 && n.to_string() == s)
            })
            .ok_or_else(|| bad("expected expiry in Unix milliseconds"))?;
        if parts.next().is_some() || suffix.is_empty() || suffix.contains('*') {
            return Err(bad("invalid site review"));
        }
        let Some(front @ ClassFront::BrowserAssets { .. }) =
            plan.approved_class_front(hub, param).map_err(bad)?
        else {
            return Err(bad("site review requires an approved BrowserAssets class"));
        };
        plan.check_class_front(hub, param, &format!("*.{suffix}"), front)
            .map_err(|why| bad(&why))?;
        let row = SiteReview {
            hub: hub.into(),
            param: param.into(),
            suffix: suffix.into(),
            environment,
            issuer: issuer.to_vec(),
            until_ms,
        };
        if rows.insert((hub, param), row).is_some() {
            return Err(bad("duplicate site review"));
        }
    }
    let ordered = rows.into_values().collect();
    settings.retain(|s| !s.starts_with(PREFIX));
    Ok(ordered)
}

pub(in crate::operator_cli) fn report(rows: &[SiteReview]) -> Value {
    Value::Array(rows.iter().map(|s|json!({
        "hub":s.hub,"param":s.param,"suffix":s.suffix,
        "environment":match s.environment {SiteEnvironment::Hosted=>"hosted", SiteEnvironment::Dev=>"dev"},
        "issuer_spki_sha256":hex::encode(&s.issuer),"until_ms":s.until_ms.to_string(),
    })).collect())
}

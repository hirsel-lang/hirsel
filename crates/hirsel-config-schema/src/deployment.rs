//! Desired catalog rows a host registration retains.
use crate::{Config, pkg_v1};
use serde_json::Value;
use std::collections::BTreeMap;

/// Recover the declaring package from the checked desired rows retained by a registration.
/// A standalone row is keyed by package name, a release row by its exact member key.
pub fn member_package(canonical: &[u8], group: &str) -> Result<pkg_v1::Package, String> {
    let (_, rows): (String, BTreeMap<String, Value>) =
        serde_json::from_slice(canonical).map_err(|e| e.to_string())?;
    rows.into_iter()
        .find(|(key, _)| key.rsplit('/').next() == Some(group))
        .and_then(|(_, row)| pkg_v1::Package::from_value(&row["package"]))
        .ok_or_else(|| format!("missing deployment package for {group}"))
}

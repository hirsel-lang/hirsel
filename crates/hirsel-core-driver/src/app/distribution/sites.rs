use super::SiteBindings;
use hirsel_data::quote;

/// The `std.app.SiteValue` list a composition evaluates with these bindings.
pub(in crate::app) fn source(bindings: &SiteBindings) -> String {
    bindings
        .iter()
        .map(|(key, (kind, value))| {
            format!(
                "std.app.SiteValue(slot: std.app.SiteSlot(key: {}, kind: std.app.{}), value: {})",
                quote(key),
                kind.constructor(),
                quote(value)
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

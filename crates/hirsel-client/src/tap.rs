use crate::protocol::{EndReason, Fate, Group, Publication, Row};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TapImage {
    pub value: String,
    pub rows: BTreeMap<String, String>,
}

/// The client projection: what the session has published, by handle, and the intents still
/// pending.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TapProjection {
    pub version: Option<u64>,
    pub images: BTreeMap<u32, TapImage>,
    pub pending: Vec<String>,
    pub ended: Option<String>,
}

impl TapProjection {
    /// Applies one published unit. CLIENT-SPEC section 2: Complete replaces from empty, Delta
    /// edits, Gap and Ended drop.
    pub fn fold(&mut self, unit: &Publication) {
        let fates: &[Fate] = match unit {
            Publication::Room(_) | Publication::Latest(..) => return,
            Publication::Batch(batch) => {
                if batch.version.is_some() {
                    self.version = batch.version;
                }
                for group in &batch.groups {
                    match group {
                        Group::Complete(handle, value, rows, _) => {
                            let image = self.images.entry(*handle).or_default();
                            *image = TapImage {
                                value: hex(value),
                                rows: BTreeMap::new(),
                            };
                            edit(image, rows);
                        }
                        Group::Delta(handle, value, rows, _, _) => {
                            let Some(image) = self.images.get_mut(handle) else {
                                continue;
                            };
                            if let Some(value) = value {
                                image.value = hex(value);
                            }
                            edit(image, rows);
                        }
                    }
                }
                &batch.fates
            }
            Publication::Gap(gap) => {
                for handle in &gap.handles {
                    self.images.remove(handle);
                }
                &gap.fates
            }
            Publication::Ended(end) => {
                if let EndReason::Subscription(handle, _) = &end.reason {
                    self.images.remove(handle);
                } else {
                    self.images.clear();
                    self.ended = Some(label(end.reason.case()));
                }
                &end.fates
            }
        };
        self.pending
            .retain(|intent| !fates.iter().any(|fate| hex(&fate.intent) == *intent));
    }
}

fn edit(image: &mut TapImage, rows: &[Row]) {
    for row in rows {
        let name = format!("{}:{}", row.slot, hex(&row.key));
        match &row.value {
            Some(value) => drop(image.rows.insert(name, hex(value))),
            None => drop(image.rows.remove(&name)),
        }
    }
}

fn label(case: &str) -> String {
    let mut text = case.to_owned();
    text[..1].make_ascii_lowercase();
    text
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

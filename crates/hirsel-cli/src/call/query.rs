use super::session::{EntryRequest, HANDLE, Session, Unit, locally_unknown};
use super::*;
use hirsel_client::image::{Cover, codec_cover};
use hirsel_client::protocol::{Coverage, Group, Row, SlotCover};
use hirsel_sdk::Disclosure;
use std::collections::{BTreeMap, VecDeque};

pub(super) struct Query<'a> {
    session: Session<'a>,
    entry: &'a Entry,
    lines: VecDeque<Value>,
    complete: bool,
    ended: bool,
}

pub(super) fn run(
    request: EntryRequest<'_>,
    argument: &[u8],
    follow: bool,
    mut output: impl Write,
) -> Result<i32, Error> {
    let mut query = Query::start(request, argument)?;
    loop {
        let line = query.next()?;
        writeln!(output, "{line}")?;
        output.flush()?;
        if query.ended {
            return Ok(1);
        }
        if query.complete && !follow {
            return Ok(0);
        }
    }
}

impl<'a> Query<'a> {
    pub fn start(request: EntryRequest<'a>, argument: &[u8]) -> Result<Self, Error> {
        let entry = request.entry;
        let mut session = request.open(None)?;
        session.subscribe(argument)?;
        Ok(Self {
            session,
            entry,
            lines: VecDeque::new(),
            complete: false,
            ended: false,
        })
    }

    pub fn next(&mut self) -> Result<Value, Error> {
        loop {
            if let Some(line) = self.lines.pop_front() {
                return Ok(line);
            }
            match self.session.next()? {
                Unit::Batch(batch) => {
                    let Some(version) = batch.version else {
                        continue;
                    };
                    for group in &batch.groups {
                        let line = match group {
                            Group::Complete(HANDLE, value, rows, covers) => {
                                cut(self.entry, version, Some(value), rows, covers, true)?
                            }
                            Group::Delta(HANDLE, value, rows, events, covers) => {
                                if !self.complete {
                                    return Err(
                                        "query received a delta before its complete image".into()
                                    );
                                }
                                if !events.is_empty() {
                                    return Err("query group carries events".into());
                                }
                                cut(self.entry, version, value.as_ref(), rows, covers, false)?
                            }
                            _ => return Err("Batch names an unexpected subscription".into()),
                        };
                        self.complete = true;
                        self.session.follow();
                        self.lines.push_back(line);
                    }
                }
                Unit::Reset(version, _) => {
                    self.complete = false;
                    self.session.wait_again();
                    return Ok(json!({"tag": "Reset", "version": version}));
                }
                Unit::Latest(_) => {}
                Unit::Over(over) => {
                    if over.refused {
                        return Err(over.reason.into());
                    }
                    self.ended = true;
                    return match &over.outcome {
                        Some(outcome) => self.session.outcome(outcome),
                        None => Ok(locally_unknown(over.reason)),
                    };
                }
            }
        }
    }
}

impl Query<'_> {
    pub fn ended(&self) -> bool {
        self.ended
    }
}

fn cut(
    entry: &Entry,
    version: u64,
    value: Option<&Vec<u8>>,
    rows: &[Row],
    covers: &[SlotCover],
    complete: bool,
) -> Result<Value, Error> {
    let rows = rows
        .iter()
        .map(|row| {
            let slot = entry
                .slots
                .get(usize::from(row.slot))
                .ok_or("unknown row slot")?;
            let key = row
                .key
                .get(4..)
                .ok_or("row key lacks its collection prefix")?;
            let value = match &row.value {
                Some(value) => json!({"tag": "Some", "value": decode(&slot.value, value)?}),
                None if !complete => json!({"tag": "None"}),
                None => return Err("invalid row value in query group".into()),
            };
            Ok(json!({"slot": slot.name, "key": hex::encode(key), "value": value}))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    let mut line = json!({
        "tag": "Cut",
        "version": version,
        "complete": complete,
        "basis": "live",
        "rows": rows,
    });
    line["coverage"] = coverage(entry, covers, complete)?;
    if complete {
        line["slots"] = entry
            .slots
            .iter()
            .map(|slot| {
                json!({
                    "name": slot.name,
                    "kind": slot.kind,
                    "disclosed": slot.disclosure == Disclosure::Disclosed,
                })
            })
            .collect();
        line["retention"] = json!(entry.retention);
    }
    if let Some(value) = value {
        line["value"] = decode(&entry.result, value)?;
    }
    Ok(line)
}

fn coverage(entry: &Entry, covers: &[SlotCover], complete: bool) -> Result<Value, Error> {
    let mut listed = BTreeMap::new();
    for cover in covers {
        let slot = entry
            .slots
            .get(usize::from(cover.slot))
            .ok_or("cover names an unknown slot")?;
        if slot.disclosure != Disclosure::Disclosed && !matches!(cover.cover, Coverage::Opaque) {
            return Err(format!("cover on opaque slot {}", slot.name).into());
        }
        if listed
            .insert(cover.slot, codec_cover(&cover.cover))
            .is_some()
        {
            return Err("query group lists one slot's cover twice".into());
        }
    }
    let line = |index: u16, cover: &Cover| {
        let name = &entry.slots[usize::from(index)].name;
        match cover {
            Cover::Opaque => json!({"slot": name, "tag": "Opaque"}),
            Cover::Covered { spans, tail } => json!({
                "slot": name, "tag": "Covered", "tail": tail,
                "spans": spans.iter().map(|span| json!({
                    "lo": span.lo.as_deref().map(hex::encode),
                    "hi": span.hi.as_deref().map(hex::encode),
                })).collect::<Vec<_>>(),
            }),
        }
    };
    if !complete {
        return Ok(listed
            .iter()
            .map(|(index, cover)| line(*index, cover))
            .collect());
    }
    (0..entry.slots.len())
        .map(|index| {
            let index = u16::try_from(index).map_err(|_| "query declares too many slots")?;
            Ok(line(index, listed.get(&index).unwrap_or(&Cover::Opaque)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_client::protocol::KeySpan;

    fn board(slots: Value) -> Catalog {
        let u64_schema = || Schema::value(json!([6]), vec![]);
        let manifest = json!({
            "version": 2, "launch": {"digest": [], "target": "test", "n_place": "0"},
            "entries": [{
                "kind": "query", "module": ["m"], "name": "board",
                "identity": b"\x03app@1/m/board(take u64)->u64".to_vec(),
                "args": u64_schema(), "result": u64_schema(),
                "args_fp": "1", "result_fp": "2", "slots": slots,
                "retention": {"tag": "pinnable", "max_bytes": "1048576"},
            }],
        });
        Catalog::read(manifest.to_string().as_bytes()).unwrap()
    }

    fn slot(name: &str, kind: &str, disclosure: &str) -> Value {
        let u64_schema = Schema::value(json!([6]), vec![]);
        json!({"name": name, "kind": kind, "disclosure": disclosure,
               "key": u64_schema, "value": u64_schema})
    }

    #[test]
    fn query_cut_reports_declared_slots_coverage_and_live_basis_without_private_state() {
        let catalog = board(json!([
            slot("cards", "table", "disclosed"),
            slot("comments", "log", "opaque"),
        ]));
        let entry = &catalog.entries[0];
        let row = |slot, value: Option<u64>| Row {
            slot,
            key: [0, 0, 0, 0, 7].to_vec(),
            value: value.map(|value| value.to_le_bytes().to_vec()),
        };
        let cover = |slot, lo: &[u8], hi: &[u8]| SlotCover {
            slot,
            cover: Coverage::Covered(
                vec![KeySpan {
                    lo: Some(lo.to_vec()),
                    hi: Some(hi.to_vec()),
                }],
                None,
            ),
        };
        let complete = cut(
            entry,
            9,
            Some(&5u64.to_le_bytes().to_vec()),
            &[row(0, Some(3)), row(1, Some(4))],
            &[cover(0, &[0, 0, 0, 0], &[0, 0, 0, 1])],
            true,
        )
        .unwrap();
        assert_eq!(
            complete,
            json!({
                "tag": "Cut", "version": 9, "complete": true, "basis": "live",
                "rows": [
                    {"slot": "cards", "key": "07", "value": {"tag": "Some", "value": 3}},
                    {"slot": "comments", "key": "07", "value": {"tag": "Some", "value": 4}},
                ],
                "coverage": [
                    {"slot": "cards", "tag": "Covered", "tail": 0,
                     "spans": [{"lo": null, "hi": null}]},
                    {"slot": "comments", "tag": "Opaque"},
                ],
                "slots": [
                    {"name": "cards", "kind": "table", "disclosed": true},
                    {"name": "comments", "kind": "log", "disclosed": false},
                ],
                "retention": {"tag": "pinnable", "max_bytes": "1048576"},
                "value": 5,
            }),
        );
        let delta = cut(
            entry,
            10,
            None,
            &[row(0, None)],
            &[cover(0, &[0, 0, 0, 0, 5], &[0, 0, 0, 0, 9])],
            false,
        )
        .unwrap();
        assert_eq!(
            delta,
            json!({
                "tag": "Cut", "version": 10, "complete": false, "basis": "live",
                "rows": [{"slot": "cards", "key": "07", "value": {"tag": "None"}}],
                "coverage": [{"slot": "cards", "tag": "Covered", "tail": 0,
                              "spans": [{"lo": "05", "hi": "09"}]}],
            }),
        );
        assert!(
            cut(
                entry,
                11,
                None,
                &[],
                &[cover(1, &[0, 0, 0, 0], &[0, 0, 0, 1])],
                false
            )
            .is_err()
        );
    }

    #[test]
    fn query_catalog_refuses_a_slot_without_declared_disclosure() {
        let mut undisclosed = slot("cards", "table", "disclosed");
        undisclosed.as_object_mut().unwrap().remove("disclosure");
        let manifest = json!({
            "version": 2, "launch": {"digest": [], "target": "test", "n_place": "0"},
            "entries": [{
                "kind": "query", "module": ["m"], "name": "board",
                "identity": b"\x03app@1/m/board(take u64)->u64".to_vec(),
                "args": Schema::value(json!([6]), vec![]),
                "result": Schema::value(json!([6]), vec![]),
                "args_fp": "1", "result_fp": "2", "slots": [undisclosed],
                "retention": {"tag": "cached"},
            }],
        });
        assert!(Catalog::read(manifest.to_string().as_bytes()).is_err());
    }
}

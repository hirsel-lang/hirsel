use super::*;

pub(super) fn store(text: impl Into<String>) -> Refusal {
    Refusal::Store(text.into())
}

pub(super) fn gap_between(line: &[&Entry], from: u64, to: u64) -> bool {
    line.iter()
        .any(|e| matches!(e, Entry::Gap(gap) if gap.id > from && gap.id < to))
}

fn images<'a>(line: &[&'a Entry]) -> impl Iterator<Item = &'a Arc<Image>> {
    line.iter().filter_map(|e| match e {
        Entry::Image(image) => Some(image),
        Entry::Gap(_) => None,
    })
}

fn newest_head(line: &[&Entry]) -> Option<u64> {
    images(line).map(|image| image.head).max()
}

fn by_version(line: &[&Entry], v: u64, floor_text: bool) -> Result<Arc<Image>, Refusal> {
    let Some(oldest) = images(line).next() else {
        return Err(store("NoData"));
    };
    let floor = |name: &str| {
        if floor_text {
            store(format!("{name}: oldest pinned version is {}", oldest.head))
        } else {
            store(name)
        }
    };
    if v < oldest.head {
        return Err(floor("BelowFloor"));
    }
    if let Some(image) = images(line).find(|image| image.head == v) {
        return Ok(Arc::clone(image));
    }
    let before = images(line).filter(|i| i.head < v).max_by_key(|i| i.head);
    let after = images(line).filter(|i| i.head > v).min_by_key(|i| i.head);
    let lo = before.map_or(0, |i| i.id);
    let hi = after.map_or(u64::MAX, |i| i.id);
    if line
        .iter()
        .any(|e| matches!(e, Entry::Gap(gap) if gap.id > lo && gap.id < hi))
    {
        return Err(store("Gap"));
    }
    if newest_head(line).is_some_and(|newest| v > newest) {
        return Err(store("Future"));
    }
    Err(floor("VersionAbsent"))
}

fn by_time(line: &[&Entry], ms: u64, floor_text: bool) -> Result<Arc<Image>, Refusal> {
    let Some(oldest) = images(line).next() else {
        return Err(store("NoData"));
    };
    if ms < oldest.wall_ms {
        return Err(if floor_text {
            store(format!("Past: oldest pinned version is {}", oldest.head))
        } else {
            store("Past")
        });
    }
    if line
        .iter()
        .map(|e| e.wall_ms())
        .max()
        .is_some_and(|w| ms > w)
    {
        return Err(store("Future"));
    }
    match line.iter().rev().find(|e| e.wall_ms() <= ms) {
        Some(Entry::Image(image)) => Ok(Arc::clone(image)),
        _ => Err(store("Gap")),
    }
}

pub(super) fn resolve(line: &[&Entry], target: DeskTarget) -> Result<Arc<Image>, Refusal> {
    match target {
        DeskTarget::Version(branch, v) if branch == 0 => by_version(line, v, false),
        DeskTarget::At(branch, ms) if branch == 0 => by_time(line, ms, false),
        DeskTarget::Version(..) | DeskTarget::At(..) => Err(store("NoData")),
        _ => Err(Refusal::Malformed),
    }
}

pub(super) fn resolve_boundary(
    line: &[&Entry],
    boundary: DeskBoundary,
) -> Result<Arc<Image>, Refusal> {
    match boundary {
        DeskBoundary::Latest => match line.last() {
            None => Err(store("NoData")),
            Some(Entry::Image(image)) => Ok(Arc::clone(image)),
            Some(Entry::Gap(_)) => Err(store("Gap")),
        },
        DeskBoundary::Version(0, v) => by_version(line, v, true),
        DeskBoundary::At(0, ms) => by_time(line, ms, true),
        DeskBoundary::Version(..) | DeskBoundary::At(..) => Err(store("NoData")),
    }
}

fn above(key: &[u8], lo: &KeyBound) -> bool {
    match lo {
        KeyBound::Unbounded => true,
        KeyBound::Included(b) => key >= b.as_slice(),
        KeyBound::Excluded(b) => key > b.as_slice(),
    }
}

fn below(key: &[u8], hi: &KeyBound) -> bool {
    match hi {
        KeyBound::Unbounded => true,
        KeyBound::Included(b) => key <= b.as_slice(),
        KeyBound::Excluded(b) => key < b.as_slice(),
    }
}

fn identity(image: &Image) -> Identity {
    Identity {
        store_hi: image.source.store.0,
        store_lo: image.source.store.1,
        head: image.head,
    }
}

pub(super) fn answer(image: &Image, frame: &[u8]) -> DeskReply {
    let Ok(request) = decode::<DeskRequest>(frame) else {
        return DeskReply::Refused(Refusal::Malformed);
    };
    match answer_read(image, request) {
        Ok(reply) => reply,
        Err(refusal) => DeskReply::Refused(refusal),
    }
}

fn source<'a>(image: &'a Image, name: &str) -> Result<&'a Collection, Refusal> {
    image
        .named(name)
        .ok_or_else(|| Refusal::Unknown(name.to_owned()))
}

fn answer_read(image: &Image, request: DeskRequest) -> Result<DeskReply, Refusal> {
    match request {
        DeskRequest::Catalog => Ok(DeskReply::Cataloged(
            identity(image),
            image
                .collections
                .iter()
                .map(|c| c.metadata().ok_or(Refusal::Store("Corrupt".into())))
                .collect::<Result<_, _>>()?,
        )),
        DeskRequest::Get { source: name, keys } => {
            if keys.len() > GET_KEYS_MAX || keys.len() as u64 > ROWS_MAX {
                return Err(Refusal::Limits);
            }
            let collection = source(image, &name)?;
            let mut read = 0u64;
            let mut out = Vec::with_capacity(keys.len());
            for key in &keys {
                let got = collection
                    .rows()
                    .find(|(k, _)| *k == key.as_slice())
                    .map(|(_, v)| v.to_vec());
                if let Some(value) = &got {
                    read = read.saturating_add((key.len() + value.len()) as u64);
                }
                if read > READ_BYTES_MAX {
                    return Err(Refusal::Limits);
                }
                out.push(got);
            }
            Ok(DeskReply::Got(out))
        }
        DeskRequest::Page {
            source: name,
            lo,
            hi,
            limits,
            resume,
        } => {
            let collection = source(image, &name)?;
            if limits.rows == 0 || limits.byte_limit == 0 {
                return Err(Refusal::Limits);
            }
            let low = resume.map_or(lo, KeyBound::Included);
            let rows = limits.rows.min(ROWS_MAX);
            let bytes = limits.byte_limit.min(READ_BYTES_MAX);
            let mut out: Vec<Row> = Vec::new();
            let mut read = 0u64;
            let mut next = None;
            for (key, value) in collection
                .rows()
                .skip_while(|(k, _)| !above(k, &low))
                .take_while(|(k, _)| below(k, &hi))
            {
                let size = (key.len() + value.len()) as u64;
                if !out.is_empty() && (out.len() as u64 >= rows || read + size > bytes) {
                    next = Some(key.to_vec());
                    break;
                }
                read = read.saturating_add(size);
                out.push(Row {
                    key: key.to_vec(),
                    value: value.to_vec(),
                });
            }
            if read > READ_BYTES_MAX {
                return Err(Refusal::Limits);
            }
            Ok(DeskReply::Paged { rows: out, next })
        }
        DeskRequest::Count {
            source: name,
            lo,
            hi,
        } => {
            let collection = source(image, &name)?;
            Ok(DeskReply::Counted(
                collection
                    .rows()
                    .skip_while(|(k, _)| !above(k, &lo))
                    .take_while(|(k, _)| below(k, &hi))
                    .count() as u64,
            ))
        }
        DeskRequest::ChangesPage { source: name, .. } => {
            source(image, &name)?;
            Err(Refusal::Store("Foreign".into()))
        }
        DeskRequest::Stats => Ok(DeskReply::Sized(
            identity(image),
            image
                .collections
                .iter()
                .filter_map(Collection::metadata)
                .map(|c| CollectionStats {
                    name: c.name,
                    form: c.form,
                    state: c.state,
                    revision: c.revision,
                    rows: c.rows,
                    charge: c.charge,
                    tiered: c.tiered,
                })
                .collect(),
            Vec::new(),
        )),
    }
}

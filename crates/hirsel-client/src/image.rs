//! A query's committed image and the scoped reads it answers. Rows and coverage are held in the
//! slot codec's key space; RUNNER-SPEC §3 "Rows" and "Coverage" give their wire form.
use crate::bindings::{
    Bound, Demand, Disclosure, Read, Scope, Slot, SlotDescriptor, SlotKind, access,
};
use crate::codec::{CodecError, Wire, decode, decode_key_prefix, encode_key};
use crate::protocol::{Coverage, Group, Row, RowKeyTable, SlotCover};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Bytes of the collection id that lead every wire row key and cover bound.
const TABLE_PREFIX: usize = 4;

/// A half-open span of codec keys; `None` is the infinity on its side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub lo: Option<Vec<u8>>,
    pub hi: Option<Vec<u8>>,
}

/// What a slot's rows certify. `Covered` with no span and no tail certifies no key, which is not
/// the same claim as `Opaque`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cover {
    Opaque,
    Covered { spans: Vec<Span>, tail: u64 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageError {
    RowKey,
    RowValue,
    DuplicateRow(u16),
    DuplicateCover(u16),
    DeltaBeforeComplete,
    UnknownSlot(u16),
    CoverOnOpaqueSlot(u16),
    TailOnNonLog(u16),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SlotImage {
    rows: BTreeMap<Vec<u8>, Vec<u8>>,
    cover: Cover,
}

static EMPTY: SlotImage = SlotImage {
    rows: BTreeMap::new(),
    cover: Cover::Opaque,
};

/// One subscription's committed image at one version. Each Complete or Delta makes a new value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    version: u64,
    value: Vec<u8>,
    slots: BTreeMap<u16, Arc<SlotImage>>,
}

impl Image {
    pub fn complete(
        version: u64,
        value: Vec<u8>,
        rows: &[Row],
        covers: &[SlotCover],
    ) -> Result<Self, ImageError> {
        let mut image = Self {
            version,
            value,
            slots: BTreeMap::new(),
        };
        for row in rows {
            let value = row.value.clone().ok_or(ImageError::RowValue)?;
            let slot = Arc::make_mut(image.slots.entry(row.slot).or_default());
            if slot.rows.insert(codec_key(&row.key)?, value).is_some() {
                return Err(ImageError::DuplicateRow(row.slot));
            }
        }
        image.replace_covers(covers)?;
        Ok(image)
    }

    /// The image after a Delta: its rows replace or delete, and each cover it lists replaces
    /// that slot's boundary.
    pub fn delta(
        &self,
        version: u64,
        value: Option<Vec<u8>>,
        rows: &[Row],
        covers: &[SlotCover],
    ) -> Result<Self, ImageError> {
        let mut image = self.clone();
        image.version = version;
        if let Some(value) = value {
            image.value = value;
        }
        for row in rows {
            let key = codec_key(&row.key)?;
            let slot = Arc::make_mut(image.slots.entry(row.slot).or_default());
            match &row.value {
                Some(value) => slot.rows.insert(key, value.clone()),
                None => slot.rows.remove(&key),
            };
        }
        image.replace_covers(covers)?;
        Ok(image)
    }

    /// Applies one group of a Batch at `version` to the image the client holds for its sub.
    pub fn apply(previous: Option<&Self>, version: u64, group: &Group) -> Result<Self, ImageError> {
        match (group, previous) {
            (Group::Complete(_, value, rows, covers), _) => {
                Self::complete(version, value.clone(), rows, covers)
            }
            (Group::Delta(_, value, rows, _, covers), Some(previous)) => {
                previous.delta(version, value.clone(), rows, covers)
            }
            (Group::Delta(..), None) => Err(ImageError::DeltaBeforeComplete),
        }
    }

    fn replace_covers(&mut self, covers: &[SlotCover]) -> Result<(), ImageError> {
        for (i, cover) in covers.iter().enumerate() {
            if covers[..i].iter().any(|seen| seen.slot == cover.slot) {
                return Err(ImageError::DuplicateCover(cover.slot));
            }
            Arc::make_mut(self.slots.entry(cover.slot).or_default()).cover =
                codec_cover(&cover.cover);
        }
        Ok(())
    }

    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn value(&self) -> &[u8] {
        &self.value
    }

    pub fn cover(&self, slot: u16) -> &Cover {
        &self.slot(slot).cover
    }

    fn slot(&self, slot: u16) -> &SlotImage {
        self.slots.get(&slot).map_or(&EMPTY, |slot| slot)
    }

    /// Reads of this image under the query's declared slots. A slot the query does not declare,
    /// a cover on an opaque slot and a tail on a slot that is not a log are refused.
    pub fn scope<'a, Arguments>(
        &'a self,
        slots: &[SlotDescriptor],
        arguments: &'a Arguments,
    ) -> Result<ImageScope<'a, Arguments>, ImageError> {
        for (&index, slot) in &self.slots {
            let declared = slots
                .get(usize::from(index))
                .ok_or(ImageError::UnknownSlot(index))?;
            if let Cover::Covered { tail, .. } = slot.cover {
                if declared.disclosure == Disclosure::Opaque {
                    return Err(ImageError::CoverOnOpaqueSlot(index));
                }
                if tail != 0 && declared.kind != SlotKind::Log {
                    return Err(ImageError::TailOnNonLog(index));
                }
            }
        }
        Ok(ImageScope {
            image: self,
            arguments,
        })
    }
}

impl Default for SlotImage {
    fn default() -> Self {
        Self {
            rows: BTreeMap::new(),
            cover: Cover::Opaque,
        }
    }
}

fn codec_key(key: &[u8]) -> Result<Vec<u8>, ImageError> {
    let (_, consumed) = decode_key_prefix::<RowKeyTable>(key).map_err(|_| ImageError::RowKey)?;
    Ok(key[consumed..].to_vec())
}

/// A wire boundary in the codec's key space: each span clipped to the slot's collection, with the
/// collection's id removed. A bounded end inside the collection begins with its id: a low end of
/// at least the id's length, or a high end longer than it (a high end of exactly the id's length
/// is where a collection starts, such as the next id closing a whole-table span). A bound below
/// the collection leaves the span open on that side and one above it leaves it unbounded; a span
/// that ends at or before the collection's first key, or starts after its last, certifies none.
pub fn codec_cover(cover: &Coverage) -> Cover {
    let Coverage::Covered(spans, tail) = cover else {
        return Cover::Opaque;
    };
    let p = TABLE_PREFIX;
    let id = spans
        .iter()
        .find_map(|span| span.lo.as_deref().filter(|lo| lo.len() >= p))
        .or_else(|| {
            spans
                .iter()
                .find_map(|span| span.hi.as_deref().filter(|hi| hi.len() > p))
        })
        .map(|bound| &bound[..p]);
    let side = |bound: &[u8], id: &[u8]| match bound[..bound.len().min(p)].cmp(id) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    };
    let mut clipped = Vec::new();
    for span in spans {
        let low = match (&span.lo, id) {
            (None, _) => -1,
            (Some(_), None) => 1,
            (Some(lo), Some(id)) => side(lo, id),
        };
        let high = match (&span.hi, id) {
            (None, _) => 1,
            (Some(_), None) => -1,
            (Some(hi), Some(id)) if hi.len() == p => {
                if side(hi, id) > 0 {
                    1
                } else {
                    -1
                }
            }
            (Some(hi), Some(id)) => side(hi, id),
        };
        if low > 0 || high < 0 {
            continue;
        }
        let lo = span.lo.as_ref().filter(|_| low == 0);
        let hi = span.hi.as_ref().filter(|_| high == 0);
        clipped.push(Span {
            lo: lo.map(|lo| lo[p..].to_vec()),
            hi: hi.map(|hi| hi[p..].to_vec()),
        });
    }
    Cover::Covered {
        spans: normalize(clipped),
        tail: tail.unwrap_or(0),
    }
}

fn below(a: &[u8], b: Option<&[u8]>) -> bool {
    b.is_none_or(|b| a < b)
}

fn high_reaches(a: Option<&[u8]>, b: Option<&[u8]>) -> bool {
    match (a, b) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => a >= b,
    }
}

/// Disjoint, sorted, non-touching nonempty spans: one form for one certified key set.
fn normalize(mut spans: Vec<Span>) -> Vec<Span> {
    for span in &mut spans {
        span.lo = span.lo.take().filter(|lo| !lo.is_empty());
    }
    spans.retain(|span| below(span.lo.as_deref().unwrap_or(&[]), span.hi.as_deref()));
    spans.sort_by(|a, b| a.lo.cmp(&b.lo));
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last)
                if high_reaches(last.hi.as_deref(), Some(span.lo.as_deref().unwrap_or(&[]))) =>
            {
                if !high_reaches(last.hi.as_deref(), span.hi.as_deref()) {
                    last.hi = span.hi;
                }
            }
            _ => merged.push(span),
        }
    }
    merged
}

fn after(key: &[u8]) -> Vec<u8> {
    let mut cut = key.to_vec();
    cut.push(0);
    cut
}

impl SlotImage {
    fn covered(&self, lo: &[u8], hi: Option<&[u8]>) -> bool {
        if !below(lo, hi) {
            return true;
        }
        match &self.cover {
            Cover::Opaque => false,
            Cover::Covered { spans, .. } => spans.iter().any(|span| {
                span.lo.as_deref().unwrap_or(&[]) <= lo && high_reaches(span.hi.as_deref(), hi)
            }),
        }
    }
}

fn rows<Value: Wire>(rows: impl Iterator<Item = Vec<u8>>) -> Result<Vec<Value>, CodecError> {
    rows.map(|row| decode(&row)).collect()
}

fn low_cut<Key: Wire>(bound: &Bound<Key>) -> Result<Vec<u8>, CodecError> {
    Ok(match bound {
        Bound::Unbounded => Vec::new(),
        Bound::Included(key) => encode_key(key)?,
        Bound::Excluded(key) => after(&encode_key(key)?),
    })
}

fn high_cut<Key: Wire>(bound: &Bound<Key>) -> Result<Option<Vec<u8>>, CodecError> {
    Ok(match bound {
        Bound::Unbounded => None,
        Bound::Included(key) => Some(after(&encode_key(key)?)),
        Bound::Excluded(key) => Some(encode_key(key)?),
    })
}

/// The scoped reads of one image. A row present is known; a missing row is a known absence only
/// inside a covered span, and a log's last rows are known when its tail or an upper span holds them.
pub struct ImageScope<'a, Arguments> {
    image: &'a Image,
    arguments: &'a Arguments,
}

impl<Arguments> ImageScope<'_, Arguments> {
    fn needs<T, K, V, A>(slot: Slot<K, V, A>) -> Result<Read<T>, CodecError> {
        Ok(Read::NeedsData(Demand { slot: slot.index }))
    }
}

impl<Arguments> Scope for ImageScope<'_, Arguments> {
    type Arguments = Arguments;

    fn arguments(&self) -> &Arguments {
        self.arguments
    }

    fn rows<Key: Wire, Value: Wire, Access>(
        &self,
        slot: Slot<Key, Value, Access>,
    ) -> Result<Read<Vec<Value>>, CodecError> {
        let image = self.image.slot(slot.index);
        Ok(Read::Known(rows(image.rows.values().cloned())?))
    }

    fn point<Key: Wire, Value: Wire, Access: access::Ordered>(
        &self,
        slot: Slot<Key, Value, Access>,
        key: &Key,
    ) -> Result<Read<Option<Value>>, CodecError> {
        let image = self.image.slot(slot.index);
        let key = encode_key(key)?;
        if let Some(row) = image.rows.get(&key) {
            return Ok(Read::Known(Some(decode(row)?)));
        }
        if image.covered(&key, Some(&after(&key))) {
            return Ok(Read::Known(None));
        }
        Self::needs(slot)
    }

    fn range<Key: Wire, Value: Wire, Access: access::Ordered>(
        &self,
        slot: Slot<Key, Value, Access>,
        lo: Bound<Key>,
        hi: Bound<Key>,
    ) -> Result<Read<Vec<Value>>, CodecError> {
        let image = self.image.slot(slot.index);
        let mut at = low_cut(&lo)?;
        let end = high_cut(&hi)?;
        let mut out = Vec::new();
        if !below(&at, end.as_deref()) {
            return Ok(Read::Known(out));
        }
        for (key, row) in image.rows.range(at.clone()..) {
            if !below(key, end.as_deref()) {
                break;
            }
            if !image.covered(&at, Some(key)) {
                return Self::needs(slot);
            }
            out.push(decode(row)?);
            at = after(key);
        }
        if !image.covered(&at, end.as_deref()) {
            return Self::needs(slot);
        }
        Ok(Read::Known(out))
    }

    fn tail<Key: Wire, Value: Wire, Access: access::Suffix>(
        &self,
        slot: Slot<Key, Value, Access>,
        n: u64,
    ) -> Result<Read<Vec<Value>>, CodecError> {
        let image = self.image.slot(slot.index);
        let count = usize::try_from(n).unwrap_or(usize::MAX);
        let take = |image: &SlotImage| {
            let skip = image.rows.len().saturating_sub(count);
            rows(image.rows.values().skip(skip).cloned()).map(Read::Known)
        };
        let Cover::Covered { spans, tail } = &image.cover else {
            return if n == 0 {
                take(image)
            } else {
                Self::needs(slot)
            };
        };
        if n == 0 || *tail >= n {
            return take(image);
        }
        let held = spans
            .iter()
            .find(|span| span.hi.is_none())
            .is_some_and(|top| match &top.lo {
                None => true,
                Some(lo) => image.rows.range(lo.clone()..).count() >= count,
            });
        if held { take(image) } else { Self::needs(slot) }
    }

    fn cell<Key: Wire, Value: Wire, Access: access::Unit>(
        &self,
        slot: Slot<Key, Value, Access>,
    ) -> Result<Read<Option<Value>>, CodecError> {
        let image = self.image.slot(slot.index);
        if let Some(row) = image.rows.values().next() {
            return Ok(Read::Known(Some(decode(row)?)));
        }
        match &image.cover {
            Cover::Covered { spans, .. } if !spans.is_empty() => Ok(Read::Known(None)),
            _ => Self::needs(slot),
        }
    }
}

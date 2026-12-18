//! Sealed page runs of serving text (PACK-4 step 6).
//!
//! A Place miss reserves its text and data at the same offset in their bands
//! whenever it can, so its data lies exactly one band above its text. With
//! page-aligned text and data every relocated text byte then depends only on the
//! module and that displacement, never on where the image lands. An edit takes
//! every unchanged 64 KiB interval from its live predecessor's sealed runs and
//! builds only the intervals whose bytes or fixups may differ.

use super::{Overlay, Sealed};
use crate::host;
use crate::{ContentHash, Refusal, TARGET};
use hirsel_core_layout::Arch;
use hirsel_mod::{BLOCK, Module, VerifiedDelta, fixup};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A Linux serving pool maps sealed text.
#[cfg(test)]
pub(crate) const SEALED_TEXT: bool = true;

/// An image maps at most this many runs; more rebuilds the whole text.
const MOST_RUNS: usize = 256;

/// The sealed runs mapped over the text band, by band offset of their image.
pub(crate) type Overlays = BTreeMap<usize, Vec<Overlay>>;

struct Run {
    start: usize,
    len: usize,
    object: Arc<Sealed>,
    offset: usize,
}

/// One image's relocated text as gap-free, ordered sealed runs.
pub(crate) struct SealedText {
    /// `D - T`, which with page-aligned text and data fixes every byte.
    displacement: usize,
    len: usize,
    runs: Vec<Run>,
    /// Whether a fixup's field or form check crosses interval boundary `k`.
    joined: Vec<bool>,
}

/// A serving install's text request. An edit names its live predecessor's text.
pub(crate) struct Request {
    pub(crate) reuse: Option<Reuse>,
}

impl Request {
    /// Reuse nothing of a predecessor `quarantined` names.
    pub(crate) fn unless(self, quarantined: impl Fn(&ContentHash) -> bool) -> Self {
        let reuse = self.reuse.filter(|reuse| !quarantined(&reuse.predecessor));
        Self { reuse }
    }
}

/// The changed blocks of an edit, and the digest and sealed text of the live image
/// it edits.
pub(crate) type Edit<'a> = (&'a VerifiedDelta, Option<(ContentHash, Arc<SealedText>)>);

/// The sealed text request of a Place. `edit` names the changed blocks of an edit
/// and the text of the live image it edits, if any.
pub(crate) fn sealed_request(module: &Module<'_>, edit: Option<Edit<'_>>) -> Option<Request> {
    let reuse = edit.and_then(|(delta, predecessor)| {
        let (predecessor, text) = predecessor?;
        Some(Reuse {
            predecessor,
            text,
            changed: module.changed_text_intervals(delta),
        })
    });
    Some(Request { reuse })
}

pub(crate) struct Reuse {
    pub(crate) predecessor: ContentHash,
    pub(crate) text: Arc<SealedText>,
    /// The intervals whose raw bytes or fixups may differ from the predecessor's.
    pub(crate) changed: Vec<usize>,
}

enum Backing {
    Old(Arc<Sealed>, usize),
    New(usize),
}

fn joined(module: &Module<'_>, intervals: usize) -> Vec<bool> {
    let arch = TARGET.arch();
    let fixups = module.text_intervals();
    let mut joined = vec![false; intervals + 1];
    match arch {
        Arch::X86_64 => {}
        // Aligned 4-byte fields that read nothing else never cross a boundary.
        Arch::Aarch64 => return joined,
    }
    for (k, joined) in joined.iter_mut().enumerate().take(intervals).skip(1) {
        let boundary = (k * BLOCK) as u64;
        let crosses = |fixup: hirsel_mod::Fixup| {
            let footprint = fixup::text_footprint(arch, fixup.site);
            footprint.start < boundary && boundary < footprint.end
        };
        *joined = fixups.last(k - 1).is_some_and(crosses) || fixups.first(k).is_some_and(crosses);
    }
    joined
}

/// Interval windows `[low, high)` that cover `changed` and cut nowhere `joined`.
fn windows(
    changed: &[usize],
    intervals: usize,
    joined: impl Fn(usize) -> bool,
) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for &seed in changed.iter().filter(|&&seed| seed < intervals) {
        let (mut low, mut high) = (seed, seed + 1);
        while low > 0 && joined(low) {
            low -= 1;
        }
        while high < intervals && joined(high) {
            high += 1;
        }
        match out.last_mut() {
            Some(last) if low <= last.1 => last.1 = last.1.max(high),
            _ => out.push((low, high)),
        }
    }
    out
}

impl SealedText {
    pub(crate) fn len(&self) -> usize {
        self.len
    }

    /// Relocate `module`'s text for `t` with its data at `d` into `len` bytes of
    /// sealed runs. Text table indices name a refused fixup, as a full install
    /// would; a clean interval kept its predecessor's checked bytes and fixups.
    pub(crate) fn build(
        module: &Module<'_>,
        request: Request,
        (t, d): (usize, usize),
        len: usize,
    ) -> Result<Self, Refusal> {
        let displacement = d.wrapping_sub(t);
        let intervals = len.div_ceil(BLOCK);
        let joined = joined(module, intervals);
        let reuse = request.reuse.filter(|reuse| {
            let text = &reuse.text;
            (text.displacement, text.len) == (displacement, len) && host::page() <= BLOCK
        });
        let plan = reuse.as_ref().and_then(|reuse| {
            let cut = |k: usize| joined[k] || reuse.text.joined[k];
            let windows = windows(&reuse.changed, intervals, cut);
            plan(&reuse.text, &windows, len)
        });
        let (windows, runs) = plan.unwrap_or_else(|| {
            let windows = vec![(0, intervals)];
            (windows, vec![(0, len, Backing::New(0))])
        });
        let fresh: usize = windows
            .iter()
            .map(|&(low, high)| span(low, high, len))
            .sum();
        let object = match fresh {
            0 => None,
            _ => Some(Arc::new(fill(module, &windows, (t, d), len, fresh)?)),
        };
        let runs = runs
            .into_iter()
            .map(|(start, len, from)| match from {
                Backing::Old(object, offset) => Run {
                    start,
                    len,
                    object,
                    offset,
                },
                Backing::New(offset) => Run {
                    start,
                    len,
                    object: object.clone().expect("a fresh run has an object"),
                    offset,
                },
            })
            .collect();
        Ok(Self {
            displacement,
            len,
            runs,
            joined,
        })
    }

    /// Map every run read-execute at `t`, band offset `at`, and list them in
    /// `overlays`. A failure leaves a prefix mapped, which the caller replaces with
    /// the band's own traps.
    pub(crate) fn map(&self, t: usize, at: usize, overlays: &mut Overlays) -> std::io::Result<()> {
        let runs = self.runs.iter();
        let mapped = runs.map(|run| run.object.map(t + run.start, run.offset, run.len));
        overlays.insert(at, mapped.collect::<std::io::Result<_>>()?);
        Ok(())
    }
}

fn span(low: usize, high: usize, len: usize) -> usize {
    (high * BLOCK).min(len) - low * BLOCK
}

type Plan = (Vec<(usize, usize)>, Vec<(usize, usize, Backing)>);

/// Runs taking every interval outside `windows` from `old`, or `None` when they
/// would retain much more backing than the text or map too many runs.
fn plan(old: &SealedText, windows: &[(usize, usize)], len: usize) -> Option<Plan> {
    let mut runs: Vec<(usize, usize, Backing)> = Vec::new();
    let mut push = |start: usize, length: usize, from: Backing| {
        if let Some((last_start, last_len, Backing::Old(object, offset))) = runs.last_mut()
            && let Backing::Old(next, next_offset) = &from
            && Arc::ptr_eq(object, next)
            && *offset + *last_len == *next_offset
            && *last_start + *last_len == start
        {
            *last_len += length;
            return;
        }
        runs.push((start, length, from));
    };
    let take = |from: usize, to: usize, push: &mut dyn FnMut(usize, usize, Backing)| {
        for run in &old.runs {
            let (low, high) = (run.start.max(from), (run.start + run.len).min(to));
            if low < high {
                let offset = run.offset + (low - run.start);
                push(low, high - low, Backing::Old(run.object.clone(), offset));
            }
        }
    };
    let (mut cursor, mut fresh) = (0, 0);
    for &(low, high) in windows {
        let (start, length) = (low * BLOCK, span(low, high, len));
        take(cursor, start, &mut push);
        push(start, length, Backing::New(fresh));
        fresh += length;
        cursor = start + length;
    }
    take(cursor, len, &mut push);
    let mut retained: Vec<&Arc<Sealed>> = Vec::new();
    for (_, _, from) in &runs {
        if let Backing::Old(object, _) = from
            && !retained.iter().any(|held| Arc::ptr_eq(held, object))
        {
            retained.push(object);
        }
    }
    let held: usize = retained.iter().map(|object| object.len()).sum();
    (runs.len() <= MOST_RUNS && held + fresh <= len + len / 4).then(|| (windows.to_vec(), runs))
}

/// A sealed object holding `windows` back to back, each copied from the raw
/// text, padded with traps and relocated.
fn fill(
    module: &Module<'_>,
    windows: &[(usize, usize)],
    (t, d): (usize, usize),
    len: usize,
    fresh: usize,
) -> Result<Sealed, Refusal> {
    let raw = module.text();
    let fixups = module.text_intervals();
    let data = module.data().len();
    let built = Sealed::build(fresh, |bytes| {
        let mut at = 0;
        for &(low, high) in windows {
            let (origin, length) = (low * BLOCK, span(low, high, len));
            let out = &mut bytes[at..at + length];
            at += length;
            let copied = raw.len().min(origin + length).saturating_sub(origin);
            // Copy each batch while the pages it populated are still hot.
            for (to, from) in out[..copied]
                .chunks_mut(2 << 20)
                .zip(raw[origin..origin + copied].chunks(2 << 20))
            {
                host::populate_writer(to.as_mut_ptr() as usize, to.len());
                to.copy_from_slice(from);
            }
            // A fresh object reads as zeros, the AArch64 trap.
            #[cfg(target_arch = "x86_64")]
            out[copied..].fill(0xcc);
            let window = fixup::TextWindow {
                bytes: out,
                origin,
                logical: raw.len(),
                at: t as u64,
            };
            let indexed = fixups.fixups(low..high);
            fixup::apply_text(TARGET.arch(), window, (d as u64, data), indexed)?;
        }
        Ok(())
    });
    match built {
        Ok(Ok(object)) => Ok(object),
        Ok(Err(index)) => Err(Refusal::Fixup(index)),
        Err(error) if error.kind() == std::io::ErrorKind::Unsupported => Err(Refusal::Unsupported),
        Err(_) => Err(Refusal::Capacity),
    }
}

/// Map the band's own trapped file back over the image at band offset `at`.
/// `false` leaves the sealed runs in place for a later retry.
pub(crate) fn revoke(overlays: &mut Overlays, rx: usize, at: usize, len: usize) -> bool {
    if host::restore(rx, rx + at, len).is_err() {
        return false;
    }
    overlays.remove(&at);
    true
}

#[cfg(test)]
pub(crate) fn same_object(a: &SealedText, b: &SealedText, at: usize) -> bool {
    let find = |text: &SealedText| {
        text.runs
            .iter()
            .find(|run| run.start <= at && at < run.start + run.len)
            .map(|run| (run.object.clone(), run.offset + (at - run.start)))
    };
    match (find(a), find(b)) {
        (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && a.1 == b.1,
        _ => false,
    }
}

//! The empty dedicated-page cache: emptied mappings kept resident for reuse,
//! indexed so a request finds its page without scanning the whole cache.

use super::{DEDICATED_REUSE_MARGIN, DEDICATED_REUSE_WASTE, Page, PagePointer};
use crate::block::own_prefix;
use crate::extent::{Extent, page_bytes};
use crate::heap::SLAB;
use crate::size_class::Class;
use std::cmp::Reverse;
use std::collections::BTreeMap;

// Each lookup orders a shape's pages by stride or used bytes, then newest first.
type Candidate = (usize, Reverse<u64>);
// Extent::allocate aligns every payload to at least SLAB and reserves either
// zero or one slab of ownership headroom. Over-aligned requests still check
// the actual address in `fit`.
type PageIndex = BTreeMap<Candidate, PagePointer>;
type Shapes = [PageIndex; 2];

#[derive(Default)]
pub(super) struct DedicatedCache {
    /// Empty pages with resident backing, keyed by (zero, newest first). A retained page's backing is not touched until it is removed,
    /// so the two indexes below stay exact.
    retained: PageIndex,
    /// Retained pages by backing prefix, then by their original stride.
    by_born: Shapes,
    /// Retained pages by shape and used bytes, newest first among equal sizes.
    by_used: Shapes,
    // A replacement may need the old and new block simultaneously. Keep
    // their disjoint tails reclaimable while the small heads are live.
    tails: Vec<(PagePointer, Extent)>,
    next_retained: u64,
    pub(super) retained_bytes: usize,
    /// Backing that can be resident in live mappings, including reuse slack.
    demand: usize,
    peak_demand: usize,
    /// Backing of the first allocation since demand last reached zero.
    initial: usize,
}

impl DedicatedCache {
    /// Drain retained pages in eviction order when the heap closes.
    pub(super) fn into_pages(self) -> impl Iterator<Item = PagePointer> {
        self.retained.into_values().rev()
    }

    /// When backing grows, return older stock above the live high-water mark
    /// plus a bounded reuse margin so active growth sequences keep warm
    /// extents without unbounded physical retention.
    #[inline(never)]
    pub(super) fn add_live(&mut self, from: usize, to: usize, grew: bool) {
        if self.demand == 0 {
            self.initial = to;
        }
        self.demand = self.demand - from + to;
        self.peak_demand = self.peak_demand.max(self.demand);
        if !grew {
            return;
        }
        let margin = (self.peak_demand / 6)
            .next_multiple_of(page_bytes())
            .min(DEDICATED_REUSE_MARGIN);
        let room = self.peak_demand - self.demand + margin;
        if self.retained_bytes > room {
            self.purge_tails();
        }
        while self.retained_bytes > room {
            #[expect(clippy::unwrap_used, reason = "the loop runs while pages are retained")]
            let oldest = self.remove_oldest().unwrap();
            self.purge(oldest);
        }
        // A lone oversized extent that crowds out the first allocation
        // would be evicted unused on restart. Preserve grown reservations,
        // which can serve their original stride regardless of slack.
        if self.demand == self.peak_demand
            && self.retained.len() == 1
            && room - self.retained_bytes < self.initial
            && let Some((_, &page)) = self.retained.last_key_value()
        {
            let (_, _, used, grown) = Self::retained_key(page);
            if !grown
                && used / DEDICATED_REUSE_WASTE > self.initial
                && let Some(oldest) = self.remove_oldest()
            {
                self.purge(oldest);
            }
        }
    }

    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    pub(super) fn take(&mut self, class: Class) -> Option<PagePointer> {
        let needed = class.stride.checked_next_multiple_of(page_bytes())?;
        // Preserve the reservation for a repeated growth sequence: the newest
        // fitting page born for this stride. Otherwise only extents that have
        // not grown since their last purge can serve a different starting
        // size with slack. A grown extent can also serve its exact resident
        // size while preserving the original starting stride. Among those,
        // take the smallest resident fit, newest among equal sizes.
        let first_shape = usize::from(own_prefix(class.kind) != 0);
        let candidate = fitting_key(
            &self.by_born[first_shape..],
            class.stride,
            class.stride,
            class,
            needed,
            true,
        )
        .or_else(|| {
            // Largest used size whose integer quotient by the waste factor is <= needed.
            let largest = needed
                .saturating_mul(DEDICATED_REUSE_WASTE)
                .saturating_add(DEDICATED_REUSE_WASTE - 1);
            fitting_key(
                &self.by_used[first_shape..],
                needed,
                largest,
                class,
                needed,
                false,
            )
        });
        if let Some((_, seq)) = candidate {
            return Some(self.remove_retained(seq));
        }
        self.take_head(class, needed)
    }

    #[inline(never)]
    fn take_head(&mut self, class: Class, needed: usize) -> Option<PagePointer> {
        if class.growable
            || own_prefix(class.kind) != 0
            || class.align > SLAB
            || self.tails.len() == 2
            || self.retained.len() + self.tails.len() != 2
        {
            return None;
        }
        // A doubling sequence alternates between two claims. Pick the
        // one an even number of doublings away so the other stays free
        // for the next replacement, including the final full-sized one.
        let (&(used, seq), _) = self.by_used[0].iter().find(|&(&(used, _), &page)| {
            let ratio = used / class.stride;
            used / DEDICATED_REUSE_WASTE > needed
                && used.is_multiple_of(class.stride)
                && ratio.is_power_of_two()
                && ratio.trailing_zeros().is_multiple_of(2)
                && !Self::retained_key(page).3
        })?;
        let page = self.remove_retained(seq);
        // SAFETY: the heap owns this empty, unprefixed, ungrown mapping.
        let backing = unsafe { page.as_ref().backing.dedicated() };
        let keep = needed.next_multiple_of(SLAB);
        self.tails.push((page, backing.split_plain(keep)));
        self.retained_bytes += used - keep;
        Some(page)
    }

    pub(super) fn purge_tails(&mut self) {
        for (_, tail) in self.tails.drain(..) {
            self.retained_bytes -= tail.retention_key().1;
        }
    }

    pub(super) fn return_to_pool(&mut self, page: PagePointer) {
        // SAFETY: this heap owns the empty mapping until it reaches the pool.
        let bytes = unsafe {
            let page = page.as_ref();
            page.backing.dedicated().backed((*page.slots.get()).first)
        };
        self.demand -= bytes;
        if let Some(i) = self.tails.iter().position(|(head, _)| *head == page) {
            self.retained_bytes -= self.tails.swap_remove(i).1.retention_key().1;
        }
        self.purge(page);
    }

    /// Move an emptied page's backing from live demand to retained stock.
    #[cfg_attr(hirsel_runtime_size, optimize(size))]
    pub(super) fn retain(&mut self, page: PagePointer) {
        // SAFETY: this heap owns the empty page, its mapping and its key.
        let bytes = unsafe {
            let page = page.as_ref();
            page.backing.dedicated().backed((*page.slots.get()).first)
        };
        self.demand -= bytes;
        self.retained_bytes += bytes;
        // SAFETY: the slot is dead, the header stays boxed and the heap
        // exclusively owns the head and any still-cached tail.
        let backing = unsafe { page.as_ref().backing.dedicated() };
        if let Some(i) = self.tails.iter().position(|(head, _)| *head == page) {
            backing.rejoin(self.tails.swap_remove(i).1);
        } else if self.demand == 0
            && bytes >= 4 * SLAB
            && backing.first_use()
            && backing.prefix() == 0
        {
            // Preserve the hot prefix for smaller refills. Stay below the
            // last quarter, which may contain untouched size-class padding.
            let end = (bytes - bytes / 4) & !(SLAB - 1);
            let payload = unsafe { (*page.as_ref().slots.get()).first };
            super::release::discard(payload.addr().get() + end - SLAB, SLAB);
        }
        let seq = Reverse(self.next_retained);
        self.next_retained += 1;
        self.retained.insert((0, seq), page);
        let (born, shape, used, _) = Self::retained_key(page);
        self.by_born[shape].insert((born, seq), page);
        self.by_used[shape].insert((used, seq), page);
    }

    /// A retained page's index keys: its backing's born stride, its shape,
    /// its used bytes and whether its extent grew.
    fn retained_key(page: PagePointer) -> (usize, usize, usize, bool) {
        // SAFETY: this heap owns the empty page and its mapping.
        let (backing, payload) = unsafe {
            let page = page.as_ref();
            (page.backing.dedicated(), (*page.slots.get()).first)
        };
        let shape = usize::from(backing.headroom(payload) != 0);
        let (born, used, grown) = backing.retention_key();
        (born, shape, used, grown)
    }

    pub(super) fn remove_oldest(&mut self) -> Option<PagePointer> {
        let (&(_, seq), _) = self.retained.last_key_value()?;
        Some(self.remove_retained(seq))
    }

    fn remove_retained(&mut self, seq: Reverse<u64>) -> PagePointer {
        #[expect(clippy::unwrap_used, reason = "callers name a retained page")]
        let page = self.retained.remove(&(0, seq)).unwrap();
        let (born, shape, used, _) = Self::retained_key(page);
        self.by_born[shape].remove(&(born, seq));
        self.by_used[shape].remove(&(used, seq));
        // SAFETY: this heap exclusively owns the removed empty page.
        self.retained_bytes -= unsafe {
            let page = page.as_ref();
            page.backing.dedicated().backed((*page.slots.get()).first)
        };
        page
    }

    pub(super) fn purge(&mut self, page: PagePointer) {
        // SAFETY: the page is empty and detached from the retained index.
        // Destroying it discards its pages and returns its granules to the arena.
        unsafe { Page::destroy(page) };
    }
}

/// Both indexes order by size and newest first. Each shape contributes its
/// first aligned candidate in the requested interval.
#[inline(never)]
#[cfg_attr(hirsel_runtime_size, optimize(size))]
fn fitting_key(
    indexes: &[PageIndex],
    min: usize,
    max: usize,
    class: Class,
    needed: usize,
    allow_grown_slack: bool,
) -> Option<Candidate> {
    let fit = |page: PagePointer| {
        // SAFETY: the heap owns these empty pages and their mappings.
        let (backing, payload) = unsafe {
            let page = page.as_ref();
            (page.backing.dedicated(), (*page.slots.get()).first)
        };
        let extent = backing.extent(payload);
        let (_, used, grown) = backing.retention_key();
        extent >= needed
            && (allow_grown_slack || !grown || used == needed)
            && payload.addr().get() & (class.align - 1) == 0
            && backing.headroom(payload) >= own_prefix(class.kind)
    };
    indexes
        .iter()
        .filter_map(|index| {
            index
                .range((min, Reverse(u64::MAX))..)
                .take_while(|((size, _), _)| *size <= max)
                .find(|(_, page)| fit(**page))
                .map(|(key, _)| *key)
        })
        .min()
}

#[cfg(test)]
#[path = "dedicated_tests.rs"]
mod tests;

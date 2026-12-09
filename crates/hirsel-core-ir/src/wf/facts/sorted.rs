//! Ordered sets and maps held as sorted vectors. The closure probes and copies
//! its facts far more often than it adds one, so a binary search over one
//! contiguous slice and a flat copy per edge state beat a tree's nodes. They
//! iterate in ascending order, as `BTreeSet` and `BTreeMap` do.
//!
//! Each one carries a stamp that every change replaces with a value never
//! handed out before, so two collections with the same stamp hold the same
//! members: one is an unchanged copy of the other. The lemma closure keys its
//! "already closed" mark on the stamps of the facts it reads.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

/// Stamps handed out by one thread before it takes another block.
const BLOCK: u64 = 1 << 32;

/// A stamp no collection has held. Stamp `0` is the empty collection's.
fn fresh() -> u64 {
    static BLOCKS: AtomicU64 = AtomicU64::new(1);
    thread_local!(static LAST: Cell<u64> = const { Cell::new(0) });
    LAST.with(|last| {
        let prev = last.get();
        let next = if prev == 0 || prev % BLOCK == BLOCK - 1 {
            BLOCKS.fetch_add(1, Ordering::Relaxed) * BLOCK
        } else {
            prev + 1
        };
        last.set(next);
        next
    })
}

/// A set of `T` in ascending order.
#[derive(Clone, Debug)]
pub(super) struct Set<T> {
    items: Vec<T>,
    stamp: u64,
}

impl<T> Default for Set<T> {
    fn default() -> Self {
        Set {
            items: Vec::new(),
            stamp: 0,
        }
    }
}

impl<T: PartialEq> PartialEq for Set<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<T: Eq> Eq for Set<T> {}

impl<T: Ord + Copy> Set<T> {
    pub(super) fn insert(&mut self, x: T) -> bool {
        match self.items.binary_search(&x) {
            Ok(_) => false,
            Err(i) => {
                self.items.insert(i, x);
                self.stamp = fresh();
                true
            }
        }
    }

    pub(super) fn contains(&self, x: &T) -> bool {
        self.items.binary_search(x).is_ok()
    }

    pub(super) fn remove(&mut self, x: &T) -> bool {
        match self.items.binary_search(x) {
            Ok(i) => {
                self.items.remove(i);
                self.stamp = fresh();
                true
            }
            Err(_) => false,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, T> {
        self.items.iter()
    }

    pub(super) fn retain(&mut self, keep: impl FnMut(&T) -> bool) {
        let before = self.items.len();
        self.items.retain(keep);
        if self.items.len() != before {
            self.stamp = fresh();
        }
    }

    /// The members `x` with `key(x)` equal to `k`, where `key` orders like `T`
    /// on its leading part.
    pub(super) fn run<K: Ord>(&self, k: &K, key: impl Fn(&T) -> &K) -> &[T] {
        &self.items[self.span(k, key)]
    }

    /// Where `run` with the same arguments lies in `as_slice`.
    pub(super) fn span<K: Ord>(&self, k: &K, key: impl Fn(&T) -> &K) -> std::ops::Range<usize> {
        let start = self.items.partition_point(|x| key(x) < k);
        let len = self.items[start..].partition_point(|x| key(x) == k);
        start..start + len
    }

    pub(super) fn as_slice(&self) -> &[T] {
        &self.items
    }

    /// Insert `x` at `i`, which must be where it sorts and must not hold it.
    pub(super) fn insert_at(&mut self, i: usize, x: T) {
        debug_assert!(i == 0 || self.items[i - 1] < x);
        debug_assert!(i == self.items.len() || x < self.items[i]);
        self.items.insert(i, x);
        self.stamp = fresh();
    }

    pub(super) fn stamp(&self) -> u64 {
        self.stamp
    }
}

impl<'a, T> IntoIterator for &'a Set<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

/// A map from `K` to `V` in ascending key order.
#[derive(Clone, Debug)]
pub(super) struct Map<K, V> {
    entries: Vec<(K, V)>,
    stamp: u64,
}

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Map {
            entries: Vec::new(),
            stamp: 0,
        }
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for Map<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.entries == other.entries
    }
}

impl<K: Eq, V: Eq> Eq for Map<K, V> {}

type Pair<'a, K, V> =
    std::iter::Map<std::slice::Iter<'a, (K, V)>, fn(&'a (K, V)) -> (&'a K, &'a V)>;

impl<K: Ord + Copy, V: PartialEq> Map<K, V> {
    fn find(&self, k: &K) -> Result<usize, usize> {
        self.entries.binary_search_by(|(x, _)| x.cmp(k))
    }

    pub(super) fn get(&self, k: &K) -> Option<&V> {
        self.find(k).ok().map(|i| &self.entries[i].1)
    }

    pub(super) fn contains_key(&self, k: &K) -> bool {
        self.find(k).is_ok()
    }

    pub(super) fn insert(&mut self, k: K, v: V) -> Option<V> {
        match self.find(&k) {
            Ok(i) => {
                if self.entries[i].1 != v {
                    self.stamp = fresh();
                }
                Some(std::mem::replace(&mut self.entries[i].1, v))
            }
            Err(i) => {
                self.entries.insert(i, (k, v));
                self.stamp = fresh();
                None
            }
        }
    }

    pub(super) fn remove(&mut self, k: &K) -> Option<V> {
        let i = self.find(k).ok()?;
        self.stamp = fresh();
        Some(self.entries.remove(i).1)
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&K, &V) -> bool) {
        let before = self.entries.len();
        self.entries.retain(|(k, v)| keep(k, v));
        if self.entries.len() != before {
            self.stamp = fresh();
        }
    }

    pub(super) fn iter(&self) -> Pair<'_, K, V> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub(super) fn stamp(&self) -> u64 {
        self.stamp
    }
}

impl<'a, K: Ord + Copy, V: PartialEq> IntoIterator for &'a Map<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Pair<'a, K, V>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

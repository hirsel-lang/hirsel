use std::collections::BTreeMap;

/// Free runs by start offset; neighbours are always merged.
pub(crate) struct Runs(BTreeMap<usize, usize>);

impl Runs {
    pub(crate) fn new(length: usize) -> Self {
        Self(BTreeMap::from([(0, length)]))
    }

    pub(crate) fn take(&mut self, least: usize, most: usize) -> Option<(usize, usize)> {
        let (&start, &length) = self.0.iter().find(|(_, length)| **length >= least.max(1))?;
        let taken = length.min(most);
        self.0.remove(&start);
        if taken < length {
            self.0.insert(start + taken, length - taken);
        }
        Some((start, taken))
    }

    /// The lowest start at which `self` has `ours` free bytes and `other` has
    /// `theirs`, so both can be taken at the same offset.
    pub(crate) fn common(&self, other: &Runs, ours: usize, theirs: usize) -> Option<usize> {
        // Each band's feasible starts, as ascending inclusive ranges.
        let starts = |runs: &Runs, length: usize| -> Vec<(usize, usize)> {
            let fits = runs.0.iter().filter(move |(_, held)| **held >= length);
            fits.map(|(&start, &held)| (start, start + held - length))
                .collect()
        };
        let (a, b) = (starts(self, ours.max(1)), starts(other, theirs));
        let (mut i, mut j) = (0, 0);
        while i < a.len() && j < b.len() {
            let (low, high) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
            if low <= high {
                return Some(low);
            }
            if a[i].1 < b[j].1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        None
    }

    /// Take exactly `[start, start + length)`, which is free.
    pub(crate) fn take_at(&mut self, start: usize, length: usize) -> (usize, usize) {
        if length == 0 {
            return (start, 0);
        }
        let (&run, &held) = self.0.range(..=start).next_back().expect("a free run");
        assert!(
            start + length <= run + held,
            "taking a range that is not free"
        );
        self.0.remove(&run);
        if run < start {
            self.0.insert(run, start - run);
        }
        if start + length < run + held {
            self.0.insert(start + length, run + held - start - length);
        }
        (start, length)
    }

    pub(crate) fn give(&mut self, mut start: usize, mut length: usize) {
        if length == 0 {
            return;
        }
        if let Some(after) = self.0.remove(&(start + length)) {
            length += after;
        }
        if let Some((&before, &held)) = self.0.range(..start).next_back()
            && before + held == start
        {
            start = before;
            length += held;
        }
        self.0.insert(start, length);
    }
}

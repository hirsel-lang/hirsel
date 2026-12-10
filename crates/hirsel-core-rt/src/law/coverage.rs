use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

pub(super) type Rows = BTreeMap<(u64, String), [u64; 2]>;

pub(super) struct Frame {
    pub(super) depth: usize,
    site: u64,
    label: Option<String>,
    pending_hit: Option<bool>,
    hits: u64,
    cases: u64,
}

impl Frame {
    pub(super) fn new(depth: usize, site: u64) -> Self {
        Self {
            depth,
            site,
            label: None,
            pending_hit: None,
            hits: 0,
            cases: 0,
        }
    }

    pub(super) fn declare(&mut self, label: &str) {
        self.label = Some(label.to_owned());
    }

    pub(super) fn start(&mut self) {
        self.pending_hit = Some(false);
    }

    pub(super) fn hit(&mut self, label: &str) {
        if self.label.as_deref() == Some(label)
            && let Some(hit) = &mut self.pending_hit
        {
            *hit = true;
        }
    }

    pub(super) fn end(&mut self, passed: bool) {
        if let Some(hit) = self.pending_hit.take()
            && passed
        {
            self.cases += 1;
            self.hits += u64::from(hit);
        }
    }

    pub(super) fn finish(self, rows: &mut Rows) {
        if let Some(label) = self.label {
            let [hits, cases] = rows.entry((self.site, label)).or_default();
            *hits += self.hits;
            *cases += self.cases;
        }
    }
}

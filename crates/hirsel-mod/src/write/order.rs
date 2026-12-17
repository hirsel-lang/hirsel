use super::Fixup;

#[derive(Clone, Debug, Default)]
pub(super) struct FixupOrder {
    pub text: Order,
    pub data: Order,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Order(Vec<usize>);

pub(super) struct Rows<'a> {
    rows: &'a [Fixup],
    order: &'a [usize],
}

impl Rows<'_> {
    pub fn len(&self) -> usize {
        self.rows.len()
    }
}

impl std::ops::Index<usize> for Rows<'_> {
    type Output = Fixup;

    #[inline]
    fn index(&self, index: usize) -> &Fixup {
        &self.rows[if self.order.is_empty() {
            index
        } else {
            self.order[index]
        }]
    }
}

impl Order {
    pub fn sorted<'a>(&'a mut self, rows: &'a [Fixup]) -> Rows<'a> {
        if rows.is_sorted_by_key(|row| row.site) {
            self.0.clear();
            return Rows { rows, order: &[] };
        }
        // Every operation preserves a permutation of 0..len. Including
        // the input index in the key gives stable ties even after a reorder.
        if self.0.len() != rows.len() {
            self.0.clear();
            self.0.extend(0..rows.len());
        }
        let key = |&i: &usize| (rows[i].site, i);
        if !self.0.is_sorted_by_key(key) {
            self.0.sort_unstable_by_key(key);
        }
        Rows {
            rows,
            order: &self.0,
        }
    }
}

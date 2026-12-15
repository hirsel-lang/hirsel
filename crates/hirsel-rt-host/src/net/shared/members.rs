//! A shared receive's read members by name.
use super::Member;
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, DefaultHasher},
    ops::Index,
};

#[derive(Default)]
pub(super) struct Members {
    by_name: HashMap<u64, Member, BuildHasherDefault<DefaultHasher>>,
    /// Members a selective receive cannot see.
    unselectable: usize,
}

impl Members {
    pub(super) fn insert(&mut self, name: u64, member: Member) {
        self.unselectable += usize::from(!member.selectable);
        let replaced = self.by_name.insert(name, member);
        debug_assert!(
            replaced.is_none(),
            "a shared receive name was reused while live"
        );
    }

    pub(super) fn remove(&mut self, name: &u64) -> Option<Member> {
        let member = self.by_name.remove(name)?;
        self.unselectable -= usize::from(!member.selectable);
        if self.by_name.capacity() > 64 && self.by_name.len() <= self.by_name.capacity() / 4 {
            if self.by_name.is_empty() {
                self.by_name.shrink_to_fit();
            } else {
                self.by_name.shrink_to(self.by_name.len().max(16));
            }
        }
        Some(member)
    }

    pub(super) fn get(&self, name: &u64) -> Option<&Member> {
        self.by_name.get(name)
    }

    pub(super) fn get_mut(&mut self, name: &u64) -> Option<&mut Member> {
        self.by_name.get_mut(name)
    }

    pub(super) fn contains_key(&self, name: &u64) -> bool {
        self.by_name.contains_key(name)
    }

    pub(super) fn values(&self) -> impl Iterator<Item = &Member> {
        self.by_name.values()
    }

    /// Every member is a credit-controlled socket of this process's poller.
    pub(super) fn all_selectable(&self) -> bool {
        self.unselectable == 0
    }
}

impl Index<&u64> for Members {
    type Output = Member;

    fn index(&self, name: &u64) -> &Member {
        &self.by_name[name]
    }
}

/// Teardown visits members in ascending name order, independent of hashing.
impl IntoIterator for Members {
    type Item = (u64, Member);
    type IntoIter = std::vec::IntoIter<(u64, Member)>;

    fn into_iter(self) -> Self::IntoIter {
        let mut members: Vec<_> = self.by_name.into_iter().collect();
        members.sort_unstable_by_key(|&(name, _)| name);
        members.into_iter()
    }
}

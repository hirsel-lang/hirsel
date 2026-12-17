use super::*;
use crate::operator::ClassLine;
use session::{Reader, Wire, Writer};
use std::collections::BTreeMap;

const APPROVAL_FILE: &str = "class-approval";

/// The class lines the developer approved for each Hub member of a package dev session. Only
/// [`ClassApproval::approve`] changes it; a checked plan or source edit never does.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct ClassApproval {
    members: BTreeMap<String, Vec<ClassLine>>,
}

/// The live groups and journal slots a package dev Catalog is started with.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(super) struct Headroom {
    pub(super) max_places: u64,
    pub(super) journal_slots: u64,
}

impl ClassApproval {
    /// The approval in `state`; none when no developer approved a class there.
    pub(super) fn load(state: &Path) -> io::Result<Self> {
        let bytes = match std::fs::read(state.join(APPROVAL_FILE)) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        let mut r = Reader::new(&bytes);
        let mut members = BTreeMap::new();
        for _ in 0..r.count(8)? {
            let member = r.string()?;
            let lines = (0..r.count(8)?)
                .map(|_| ClassLine::get(&mut r))
                .collect::<io::Result<Vec<_>>>()?;
            if members.insert(member, lines).is_some() {
                return Err(session::malformed("duplicate member in the class approval"));
            }
        }
        if !r.finished() {
            return Err(session::malformed("trailing bytes in the class approval"));
        }
        Ok(Self { members })
    }

    /// The lines the developer approved for `member`.
    pub(super) fn lines(&self, member: &str) -> &[ClassLine] {
        self.members.get(member).map_or(&[], Vec::as_slice)
    }

    /// Record the developer's explicit approval of `lines` for `member`, replacing what it
    /// approved before. An approval whose children cannot fit `memory` bytes beside a
    /// session of `members` members is refused, and nothing is written.
    pub(super) fn approve(
        &mut self,
        state: &Path,
        member: &str,
        lines: Vec<ClassLine>,
        (members, memory): (u64, u64),
    ) -> io::Result<Headroom> {
        let mut next = BTreeMap::clone(&self.members);
        next.insert(member.to_owned(), lines);
        let next = Self { members: next };
        let headroom = next.headroom(members)?;
        let mut charged = 0u64;
        for line in next.members.values().flatten() {
            if let Some(each) = line.memory {
                charged = each
                    .checked_mul(line.children)
                    .and_then(|n| charged.checked_add(n))
                    .ok_or_else(|| too_large(&line.param))?;
            }
        }
        if charged > memory {
            return Err(io::Error::other(format!(
                "the approved class children need {charged} bytes; the host has {memory}"
            )));
        }
        let mut file = tempfile::NamedTempFile::new_in(state)?;
        io::Write::write_all(&mut file, &next.encode())?;
        let (_, staged) = file.into_parts();
        hirsel_durable_publish::durable_publish(&staged, &state.join(APPROVAL_FILE))?;
        staged.keep()?;
        *self = next;
        Ok(headroom)
    }

    fn encode(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.len(self.members.len());
        for (key, lines) in &self.members {
            w.bytes(key.as_bytes());
            w.len(lines.len());
            for line in lines {
                line.put(&mut w);
            }
        }
        w.0
    }

    pub(super) fn digest(&self) -> hirsel_core_ids::ContentHash {
        hirsel_core_ids::ContentHash::of_parts(
            "hirsel.dev-class-approval.v1",
            [self.encode().as_slice()],
        )
    }

    /// Each member and every child its approval admits may be live at once, and each live
    /// group may hold a replacement journal slot while a crashed predecessor's pin remains.
    pub(super) fn headroom(&self, members: u64) -> io::Result<Headroom> {
        let mut max_places = members;
        for line in self.members.values().flatten() {
            max_places = max_places
                .checked_add(line.children)
                .ok_or_else(|| too_large(&line.param))?;
        }
        let journal_slots = max_places
            .checked_mul(2)
            .ok_or_else(|| io::Error::other("too many package dev Places"))?;
        Ok(Headroom {
            max_places,
            journal_slots,
        })
    }

    /// The request that hands `member`'s checked lines for image `assembly` to the Catalog,
    /// beside what its developer approved.
    pub(super) fn request(
        &self,
        id: u64,
        member: &str,
        assembly: &[u8; 32],
        checked: &[(u32, ClassLine)],
    ) -> Event {
        Event::DevClasses(
            id,
            member.to_owned(),
            assembly.to_vec(),
            checked.to_vec(),
            self.lines(member).to_vec(),
        )
    }
}

/// The class lines the developer approved for `member` in the package dev Catalog state
/// `state`.
pub fn dev_class_approval(state: &Path, member: &str) -> io::Result<Vec<ClassLine>> {
    Ok(ClassApproval::load(state)?.lines(member).to_vec())
}

/// Record the developer's explicit approval of `lines` for `member` in `state`, before the
/// Catalog of a session of `members` members starts there; it starts with the headroom the
/// approval covers.
pub fn approve_dev_classes(
    state: &Path,
    members: u64,
    member: &str,
    lines: Vec<ClassLine>,
) -> io::Result<()> {
    let state = private_dir(state.to_path_buf())?;
    let memory = crate::host::host_memory_capacity_bytes();
    ClassApproval::load(&state)?
        .approve(&state, member, lines, (members, memory))
        .map(drop)
}

fn too_large(param: &str) -> io::Error {
    io::Error::other(format!(
        "package dev class `{param}` admits too many children"
    ))
}

#[cfg(test)]
#[path = "dev_approval_laws.rs"]
pub(super) mod laws;

//! Extra authority on one directory designation, independent of ordinary Dir access.

/// Maximum stored target length, excluding the terminal NUL.
pub const LINK_TARGET_MAX: usize = libc::PATH_MAX as usize - 1;

pub fn valid_link_target(target: &[u8]) -> bool {
    !target.is_empty() && target.len() <= LINK_TARGET_MAX && !target.contains(&0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct DirRights(u8);

impl DirRights {
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits < 16 { Some(Self(bits)) } else { None }
    }

    pub const fn bits(self) -> u8 {
        self.0
    }
    pub const fn read_link_data(self) -> bool {
        self.0 & 1 != 0
    }
    pub const fn classify_executable(self) -> bool {
        self.0 & 2 != 0
    }
    pub const fn create_executable(self) -> bool {
        self.0 & 4 != 0
    }
    pub const fn create_link(self) -> bool {
        self.0 & 8 != 0
    }
    pub const fn read_only(self) -> Self {
        Self(self.0 & 3)
    }

    /// An explicit request either gets exactly the requested set or fails.
    pub const fn restrict(self, requested: Self) -> Option<Self> {
        if requested.0 & !self.0 == 0 {
            Some(requested)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        dir_port::{self, DirOp, LiveDirOp},
        host_op as op,
    };

    #[test]
    fn exact_subsets_and_opaque_targets() {
        assert_eq!(DirRights::default().bits(), 0);
        for bits in 0..=u8::MAX {
            let rights = DirRights::from_bits(bits);
            assert_eq!(rights.is_some(), bits < 16);
            let Some(rights) = rights else { continue };
            assert_eq!(rights.bits(), bits);
            assert_eq!(rights.read_link_data(), bits & 1 != 0);
            assert_eq!(rights.classify_executable(), bits & 2 != 0);
            assert_eq!(rights.create_executable(), bits & 4 != 0);
            assert_eq!(rights.create_link(), bits & 8 != 0);
            for (parent, effective) in [(rights, bits), (rights.read_only(), bits & 3)] {
                assert_eq!(parent.bits(), effective);
                for request in 0..16 {
                    let child = DirRights::from_bits(request).unwrap();
                    assert_eq!(
                        parent.restrict(child),
                        (request & !effective == 0).then_some(child)
                    );
                }
            }
        }
        assert!(!valid_link_target(b""));
        assert!(!valid_link_target(b"a\0b"));
        assert!(valid_link_target(b"/../dangling/\xff"));
        assert!(valid_link_target(&vec![0xff; LINK_TARGET_MAX]));
        assert!(!valid_link_target(&vec![0xff; LINK_TARGET_MAX + 1]));
    }

    #[test]
    fn live_directory_rows_are_disjoint_from_recorded_rows() {
        assert_eq!(
            [
                op::OPEN_REGULAR,
                op::CLASSIFY_EXECUTABLE,
                op::READ_LINK,
                op::CREATE_EXECUTABLE,
                op::CREATE_LINK
            ],
            [81, 82, 83, 84, 85]
        );
        for (code, word, success) in [
            (81, 27, 6),
            (82, 28, 11),
            (83, 29, 3),
            (84, 30, 6),
            (85, 31, 0),
        ] {
            assert!(!op::OPERATIONS.contains(&code));
            assert_eq!(op::needs_writable_dir(code, 0), code >= 84);
            assert_eq!(DirOp::from_word(word), None);
            assert_eq!(DirOp::from_host(code), None);
            let row = LiveDirOp::from_host(code).unwrap();
            assert_eq!(LiveDirOp::from_word(word), Some(row));
            assert_eq!(row.word(), word);
            for reply in 0..=13 {
                assert!(!dir_port::answers(word, reply));
                assert_eq!(
                    row.answers(reply),
                    reply == 1 || reply == success || (word == 30 && reply == 12)
                );
            }
        }
        assert!(LiveDirOp::from_host(86).is_none());
        assert!(LiveDirOp::from_word(32).is_none());
        assert!(LiveDirOp::from_word(26).is_none());
    }
}

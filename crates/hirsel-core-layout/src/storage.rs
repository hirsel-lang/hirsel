//! Every size step saturates so overflow fails at the allocator rather than wrapping to a small block.

use crate::map_index::{
    GROUP_WIDTH, HEADER_BYTES, MAX_CAPACITY, NARROW_GROUP_BYTES, WIDE_CAPACITY, WIDE_GROUP_BYTES,
};
use crate::{FieldTy, PhysicalLayout, RecipeRow, Repr, Row, columns};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StorageBytes {
    Seq { stride: u64 },
    Columns { strides: Vec<u64> },
    Map { entry: u64 },
}

impl StorageBytes {
    pub fn of(
        physical: PhysicalLayout,
        shapes: &[Row],
        recipes: &[RecipeRow],
        form: &FieldTy,
    ) -> Option<Self> {
        let stride = |e: &FieldTy| physical.held_size(shapes, recipes, Repr::Own, e).0;
        Some(match form {
            FieldTy::Seq(e) => Self::Seq { stride: stride(e) },
            FieldTy::Columns(row) => Self::Columns {
                strides: columns(shapes, row).into_iter().map(stride).collect(),
            },
            FieldTy::Map(k, v) => Self::Map {
                entry: crate::recipe::map_stride(shapes, recipes, k, v),
            },
            _ => return None,
        })
    }

    pub fn bytes(&self, capacity: u64) -> u64 {
        match self {
            Self::Seq { stride } => capacity.saturating_mul(*stride),
            Self::Columns { strides } => strides.iter().fold(0_u64, |at, stride| {
                let bytes = capacity.saturating_mul(*stride);
                at.saturating_add(bytes.saturating_add(7) & !7)
            }),
            Self::Map { entry } => {
                let width = GROUP_WIDTH as u64;
                let slots = capacity.clamp(width / 2, MAX_CAPACITY) * 2;
                let groups = slots.next_power_of_two() / width;
                let stride = if capacity > WIDE_CAPACITY {
                    WIDE_GROUP_BYTES
                } else {
                    NARROW_GROUP_BYTES
                };
                capacity
                    .saturating_mul(*entry)
                    .saturating_add(HEADER_BYTES)
                    .saturating_add(groups.saturating_mul(stride))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn map_bytes_double_groups_and_widen_indices_at_the_boundary() {
        let map = StorageBytes::Map { entry: 24 };
        for (capacity, groups, stride) in [
            (0, 1, 80),
            (1, 1, 80),
            (8, 1, 80),
            (9, 2, 80),
            ((1_u64 << 32) - 1, 1 << 29, 80),
            (1 << 32, 1 << 29, 80),
            ((1 << 32) + 1, 1 << 30, 144),
        ] {
            assert_eq!(map.bytes(capacity), 24 * capacity + 32 + groups * stride);
        }
        assert_eq!(map.bytes(u64::MAX), u64::MAX);
        assert_eq!(
            StorageBytes::Columns {
                strides: vec![3, 2]
            }
            .bytes(3),
            24
        );
        assert_eq!(
            StorageBytes::Columns {
                strides: vec![8, 1]
            }
            .bytes(u64::MAX),
            u64::MAX
        );
    }
}

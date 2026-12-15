//! The PACK-15 call shape of each hosted root (DRV-4).
//!
//! A hosted root is called as `(context, result place, word_0 .. word_{n-1})`
//! with one 64-bit word per grant slot, in slot order, and returns its run
//! status. Its result place holds a plain `Result[(), E]` whose one-byte tag
//! is 0 for `Ok`. The roots are the hosted key, whose slots are the plan's
//! slots, and each projected export, whose slots are the primary's at its
//! projected ordinals.

use super::codec::{Reader, Writer};
use super::inventory::GrantBindingPlan;
use super::{DriverAbiError, invalid, sorted_unique};
use std::collections::BTreeMap;

/// The most words a hosted root takes.
pub const MAX_ROOT_WORDS: usize = 16;

/// The call shape of one hosted root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RootAbi {
    /// The hosted key, or a projected export's key.
    pub key: String,
    pub result: ResultLayout,
    /// One word per slot of the root, in slot order.
    pub slots: Vec<SlotAbi>,
}

/// The plain `Result[(), E]` place a root writes before returning status 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultLayout {
    pub size: u64,
    /// A power of two.
    pub align: u64,
    /// The logical charge of the place's allocation.
    pub charge: u64,
    /// The byte offset of the one-byte tag: 0 for `Ok(())`, otherwise `Error`.
    pub tag: u64,
}

/// What one slot's word is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotAbi {
    /// The CAP-4 core grant of `GrantKind` tag `kind`: the `index`-th slot of
    /// that kind among the plan's slots.
    Grant { kind: u8, index: u32 },
    /// The provider word designated for the slot.
    Provider,
}

pub(super) fn validate(
    key: &str,
    grants: &GrantBindingPlan,
    roots: &[RootAbi],
) -> Result<(), DriverAbiError> {
    sorted_unique(roots.iter().map(|root| &root.key), "hosted root")?;
    let expected = std::iter::once(key).chain(grants.projections.iter().map(|p| p.key.as_str()));
    let mut expected: Vec<&str> = expected.collect();
    expected.sort_unstable();
    if !roots.iter().map(|root| root.key.as_str()).eq(expected) {
        return Err(invalid(
            "the hosted roots are the hosted key and each projected export",
        ));
    }
    let root = |key: &str| roots.iter().find(|root| root.key == key).expect("listed");
    let primary = &root(key).slots;
    if primary.len() != grants.slots.len() {
        return Err(invalid(format!(
            "hosted root {key} does not have one word per slot"
        )));
    }
    let mut next = BTreeMap::new();
    for slot in primary {
        if let SlotAbi::Grant { kind, index } = *slot {
            let count = next.entry(kind).or_insert(0u32);
            if index != *count {
                return Err(invalid(format!(
                    "core grant {index} of kind {kind} is not the next of its kind"
                )));
            }
            *count += 1;
        }
    }
    for projection in &grants.projections {
        let slots = &root(&projection.key).slots;
        let projected = projection.primary_ordinals.iter();
        if !slots.iter().eq(projected.map(|&o| &primary[o as usize])) {
            return Err(invalid(format!(
                "hosted root {} does not take the primary's words at its projected ordinals",
                projection.key
            )));
        }
    }
    for root in roots {
        let ResultLayout {
            size, align, tag, ..
        } = root.result;
        if root.slots.len() > MAX_ROOT_WORDS {
            return Err(invalid(format!(
                "hosted root {} takes over {MAX_ROOT_WORDS} words",
                root.key
            )));
        }
        if !align.is_power_of_two() || tag >= size || size % align != 0 {
            return Err(invalid(format!(
                "hosted root {} has no result place",
                root.key
            )));
        }
    }
    Ok(())
}

pub(super) fn encode(out: &mut Writer, roots: &[RootAbi]) {
    out.number(roots.len() as u64);
    for root in roots {
        out.text(&root.key);
        let ResultLayout {
            size,
            align,
            charge,
            tag,
        } = root.result;
        for number in [size, align, charge, tag] {
            out.number(number);
        }
        out.number(root.slots.len() as u64);
        for slot in &root.slots {
            match *slot {
                SlotAbi::Grant { kind, index } => {
                    out.flag(true);
                    out.number(kind.into());
                    out.number(index.into());
                }
                SlotAbi::Provider => out.flag(false),
            }
        }
    }
}

pub(super) fn decode(input: &mut Reader<'_>) -> Result<Vec<RootAbi>, DriverAbiError> {
    (0..input.count()?)
        .map(|_| {
            Ok(RootAbi {
                key: input.text()?,
                result: ResultLayout {
                    size: input.number()?,
                    align: input.number()?,
                    charge: input.number()?,
                    tag: input.number()?,
                },
                slots: (0..input.count()?)
                    .map(|_| {
                        Ok(match input.flag()? {
                            true => SlotAbi::Grant {
                                kind: u8::try_from(input.number()?)
                                    .map_err(|_| invalid("core grant kind over 8 bits"))?,
                                index: input.u32()?,
                            },
                            false => SlotAbi::Provider,
                        })
                    })
                    .collect::<Result<_, DriverAbiError>>()?,
            })
        })
        .collect()
}

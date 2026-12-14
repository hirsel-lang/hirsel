//! AArch64 range-extension veneers for B and BL.
//!
//! A B or BL reaches 128 MiB either way. A branch past that goes through a
//! veneer in one island after the last text cell, so placing the island never
//! moves a cell. A veneer writes only IP0 (x16) and leaves the flags alone,
//! which AAPCS64 allows between a routine and the routine it calls. A branch to
//! any other address, such as a label inside its own routine, may rely on x16
//! and is refused instead. The island reaches every site within 128 MiB of it;
//! the link refuses a site farther from both its destination and the island.

use super::*;

/// The signed byte reach of a B or BL immediate.
pub(super) const REACH: i128 = 1 << 27;
/// One veneer: three instructions and a trap that stops any fall-through.
pub(super) const SIZE: u64 = 16;

const ADRP_X16: u32 = 0x9000_0010;
const ADD_X16_X16: u32 = 0x9100_0210;
const BR_X16: u32 = 0xd61f_0200;
const BRK: u32 = 0xd420_0000;

/// The veneer at text offset `at` that jumps to text offset `to`. Text must
/// start on a 4 KiB boundary for the ADRP page difference to hold.
pub(super) fn encode(at: u64, to: u64) -> Result<[u32; 4], String> {
    let adrp = Kind::PageData.patch_aarch64(ADRP_X16, at, to);
    let add = Kind::Low12AddData.patch_aarch64(ADD_X16_X16, at + 4, to);
    match (adrp, add) {
        (Some(adrp), Some(add)) => Ok([adrp, add, BR_X16, BRK]),
        _ => refuse(format_args!("a veneer at {at:#x} cannot reach {to:#x}")),
    }
}

/// Patch the B or BL `word` at text offset `at` to reach `to`, through the
/// veneer `veneer` returns when `to` is out of reach. Every check runs before
/// the caller writes a byte, and each refusal names its own cause.
pub(super) fn branch(
    word: u32,
    at: u64,
    to: i128,
    veneer: impl FnOnce(u64) -> Option<u64>,
) -> Result<u32, String> {
    if at % 4 != 0 {
        return refuse("a misaligned AArch64 instruction");
    }
    if word & 0x7c00_0000 != 0x1400_0000 {
        return refuse(format_args!("a branch relocation on {word:#010x}"));
    }
    if to % 4 != 0 {
        return refuse("a misaligned branch");
    }
    let mut distance = to - i128::from(at);
    if !(-REACH..REACH).contains(&distance) {
        let Some(hop) = u64::try_from(to).ok().and_then(veneer) else {
            return refuse("a branch farther than 128 MiB");
        };
        distance = i128::from(hop) - i128::from(at);
        if !(-REACH..REACH).contains(&distance) {
            return refuse(format_args!(
                "a veneer out of reach of the branch at {at:#x}"
            ));
        }
    }
    Ok(word & 0xfc00_0000 | (distance >> 2) as u32 & 0x03ff_ffff)
}

/// Veneers in an island at text offset `island`, one per destination, in
/// ascending destination order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Veneers {
    pub(super) island: u64,
    pub(super) targets: Vec<u64>,
}

impl Veneers {
    /// Plan the veneers for `(site, destination)` pairs that are out of direct
    /// reach. `entry` says whether a destination starts a routine.
    pub(super) fn plan(
        island: u64,
        mut far: Vec<(u64, u64)>,
        entry: impl Fn(u64) -> bool,
    ) -> Result<Self, String> {
        if island % SIZE != 0 {
            return refuse(format_args!("a veneer island at {island:#x}"));
        }
        if let Some(&(at, to)) = far.iter().find(|&&(_, to)| !entry(to)) {
            return refuse(format_args!(
                "the branch at {at:#x} needs a veneer to {to:#x}, which starts no routine"
            ));
        }
        let mut targets: Vec<u64> = far.iter().map(|&(_, to)| to).collect();
        targets.sort_unstable();
        targets.dedup();
        let veneers = Self { island, targets };
        far.sort_unstable();
        for (at, to) in far {
            let hop = veneers.at(to).expect("a planned destination");
            if !(-REACH..REACH).contains(&(i128::from(hop) - i128::from(at))) {
                return refuse(format_args!(
                    "no veneer island within 128 MiB of the branch at {at:#x}"
                ));
            }
        }
        Ok(veneers)
    }

    pub(super) fn len(&self) -> u64 {
        SIZE * self.targets.len() as u64
    }

    /// The text offset of the veneer to `to`.
    pub(super) fn at(&self, to: u64) -> Option<u64> {
        let index = self.targets.binary_search(&to).ok()?;
        Some(self.island + SIZE * index as u64)
    }

    /// Write every veneer into `text`, which holds the island at `start`.
    pub(super) fn emit(&self, text: &mut [u8], start: usize) -> Result<(), String> {
        for (index, &to) in self.targets.iter().enumerate() {
            let at = self.island + SIZE * index as u64;
            let words = encode(at, to)?;
            let from = start + SIZE as usize * index;
            for (slot, word) in text[from..from + SIZE as usize]
                .chunks_exact_mut(4)
                .zip(words)
            {
                slot.copy_from_slice(&word.to_le_bytes());
            }
        }
        Ok(())
    }
}

/// Find every AArch64 branch in the kept text whose destination lies in text
/// beyond direct reach, and plan its veneer after text of `text_len` bytes.
/// `entries` holds every routine start in ascending order. A branch the
/// relocation pass refuses on its own terms is left to that pass.
pub(super) fn plan_link(
    headers: &HeaderStore<'_>,
    mut resolve: impl FnMut(usize, SymbolIndex, i64) -> Result<Target, String>,
    at: &Placement,
    kept: &[KeptSectionSpec],
    entries: &[u64],
    text_len: u64,
) -> Result<Veneers, String> {
    let mut far = Vec::new();
    for spec in kept.iter().filter(|spec| spec.band == Band::Text) {
        let section = headers.get(spec.part.0).section_at(spec.part.1);
        let start = at.start_of(spec.part).expect("a placed section");
        for relocation in &*section.relocations {
            let reference = relocation::resolve_relocation_with(
                headers,
                &mut resolve,
                Arch::Aarch64,
                spec.part,
                section,
                relocation,
            )?;
            if reference.kind != Use::Branch {
                continue;
            }
            let base = match reference.target {
                Target::Import(row) => at.row_stub(row),
                Target::Place(..) => match at.place(reference.target)? {
                    (Band::Text, offset) => offset,
                    (Band::Data, _) => continue,
                },
                Target::Absolute(_) => continue,
            };
            let site = start + reference.site;
            let to = i128::from(base) + i128::from(reference.addend);
            if site % 4 == 0
                && to % 4 == 0
                && !(-REACH..REACH).contains(&(to - i128::from(site)))
                && (0..i128::from(text_len)).contains(&to)
            {
                far.push((site, to as u64));
            }
        }
    }
    if far.is_empty() {
        return Ok(Veneers::default());
    }
    Veneers::plan(text_len.next_multiple_of(SIZE), far, |to| {
        entries.binary_search(&to).is_ok()
    })
}

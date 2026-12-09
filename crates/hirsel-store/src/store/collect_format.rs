//! A store root's `FORMAT`: the store format version and the capacity the
//! root records, which every opener of the root obeys.
#[cfg(test)]
#[path = "collect_format_tests.rs"]
mod tests;

use super::{DEFAULT_CAPACITY, Owned, Store, owned};
use std::fs;
use std::io;
use std::path::Path;

/// The store format, which the first line of `FORMAT` names:
/// `hirsel store <version>`. A root whose `FORMAT` names an older version
/// is claimable (`Owned::Claimable`): its next open rebuilds it rather than
/// read it. One naming a newer version is refused, so a host running two
/// compilers never has them rebuild each other's store in turn.
pub(super) const FORMAT_VERSION: u64 = 2;
const FORMAT_FAMILY: &[u8] = b"hirsel store ";
/// The second line of `FORMAT` holds the store's capacity in bytes, in
/// decimal: `capacity <bytes>`. The store root owns its capacity, so every
/// process opening it bounds it alike whatever its own configuration says.
const CAPACITY_FIELD: &[u8] = b"capacity ";

/// `FORMAT` recording `capacity`.
fn format_bytes(capacity: u64) -> Vec<u8> {
    let mut bytes = FORMAT_FAMILY.to_vec();
    bytes.extend_from_slice(format!("{FORMAT_VERSION}\n").as_bytes());
    bytes.extend_from_slice(CAPACITY_FIELD);
    bytes.extend_from_slice(format!("{capacity}\n").as_bytes());
    bytes
}

/// A canonical decimal `u64`: no sign, no leading zero, no padding.
fn decimal(digits: &[u8]) -> Option<u64> {
    if digits.is_empty()
        || (digits.len() > 1 && digits[0] == b'0')
        || !digits.iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The store format version `held` names on its first line, and the rest.
pub(super) fn format_version(held: &[u8]) -> Option<(u64, &[u8])> {
    let line = held.strip_prefix(FORMAT_FAMILY)?;
    let end = line.iter().position(|&byte| byte == b'\n')?;
    Some((decimal(&line[..end])?, &line[end + 1..]))
}

/// The capacity `held` records when it is exactly a current `FORMAT`.
pub(super) fn parse_format(held: &[u8]) -> Option<u64> {
    let (FORMAT_VERSION, rest) = format_version(held)? else {
        return None;
    };
    decimal(rest.strip_prefix(CAPACITY_FIELD)?.strip_suffix(b"\n")?)
}

/// How much of `FORMAT` the store reads: one byte past the longest current
/// `FORMAT` suffices to tell an exact match from any longer file.
pub(super) const FORMAT_BOUND: u64 =
    (FORMAT_FAMILY.len() + 20 + 1 + CAPACITY_FIELD.len() + 20 + 1) as u64 + 1;

/// The capacity a store root claimed now records (`claim`): the user
/// configuration's `store_capacity_bytes`, else `DEFAULT_CAPACITY`. Only a
/// claim reads it; every opener of a claimed root obeys the root's own
/// record (`capacity`), whatever its own configuration says.
pub(super) fn configured_capacity() -> io::Result<u64> {
    Ok(hirsel_config_schema::user_config::load()
        .map_err(io::Error::other)?
        .and_then(|c| c.store_capacity_bytes)
        .unwrap_or(DEFAULT_CAPACITY))
}
/// The capacity the store root at `root` records in its `FORMAT`. A root
/// that is not a claimed store (absent, claimable, foreign, or a flat
/// directory no store ever claimed) records none, and bounds at
/// `DEFAULT_CAPACITY`.
pub fn capacity(root: &Path) -> io::Result<u64> {
    Ok(match owned(root)? {
        Owned::Claimed(capacity) => capacity,
        _ => DEFAULT_CAPACITY,
    })
}

impl Store {
    /// Record `capacity` as this content store's capacity, which every
    /// later opener of its root obeys (`capacity`); `hirsel cache gc
    /// --capacity` is how a store is resized. A process that already
    /// opened the store's packs keeps the capacity it read until it reopens.
    pub fn set_capacity(&self, capacity: u64) -> io::Result<()> {
        let root = self.root();
        let directory = fs::File::open(root)?;
        super::super::lock(&directory, libc::LOCK_EX)?;
        if !matches!(owned(root)?, Owned::Claimed(_)) {
            return Err(io::Error::other(format!(
                "{} is not a claimed compiler store",
                root.display()
            )));
        }
        publish_format(self, capacity)
    }
}

/// Publish `FORMAT` recording `capacity` in the root of `store`, whose
/// root directory the caller holds exclusively. Staged in a locked scratch
/// directory, which a later open sweeps if this one is killed: the root
/// never holds a name outside `ENTRIES`. `rename` (`renameat`) replaces a
/// torn `FORMAT` and needs no `linkat` syscall, which confined
/// `check_library` workers lack.
pub(super) fn publish_format(store: &Store, capacity: u64) -> io::Result<()> {
    let scratch = store.scratch()?;
    let staged = scratch.path().join("FORMAT");
    fs::write(&staged, format_bytes(capacity))?;
    #[cfg(test)]
    super::step()?;
    #[expect(
        clippy::disallowed_methods,
        reason = "a cache claim: a lost or torn FORMAT re-claims the store, so a reader trusts nothing it publishes after a crash"
    )]
    fs::rename(&staged, store.root().join("FORMAT"))?;
    Ok(())
}

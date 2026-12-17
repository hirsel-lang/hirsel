pub(super) const ENSURE: u8 = 1;
pub(super) const REMOVE: u8 = 2;
pub(super) const LIST: u8 = 3;
pub(super) const SEED: u8 = 4;
pub(super) const PUBLISH: u8 = 5;
pub(super) const STAGE_ASSETS: u8 = 14;
pub(super) const INSPECT: u8 = 15;
pub(super) const HOSTED: u8 = 21;
pub(super) const INTENT_IN_DOUBT: u8 = 25;
pub(super) const UPGRADE: u8 = 6;
pub(super) const RESOLVE_CUT: u8 = 7;
pub(super) const ENSURE_FROM: u8 = 8;
pub(super) const NARROW_PREFIX: u64 = 0;
pub(super) const NARROW_TEMPLATE: u64 = 2;
pub(super) const NARROW_WITHOUT_FORK: u64 = 3;
pub(super) const NARROW_PARTITION: u64 = 4;
pub(super) const NARROW_OPERATIONS: u64 = 5;

pub(super) const DELEGATED: u64 = (1 << 6) - 1;
pub(super) const FORK: u64 = 1 << 5;
pub(super) const LINK: u64 = 1 << 11;
pub(super) const ALL_OPERATIONS: u64 = (LINK << 1) - 1;

pub(super) fn operation(tag: u8) -> u64 {
    match tag {
        ENSURE => 1,
        LIST | INSPECT => 2,
        REMOVE => 4,
        PUBLISH | STAGE_ASSETS => 8,
        UPGRADE => 16,
        ENSURE_FROM | RESOLVE_CUT => FORK,
        16..=20 => 1 << (tag - 10),
        _ => 0,
    }
}

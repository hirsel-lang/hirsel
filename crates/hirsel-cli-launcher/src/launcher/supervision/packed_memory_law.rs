use super::memory_limit;
use hirsel_guard::DEFAULT_LIMIT;

const GIB: u64 = 1 << 30;

include!("packed_order_law.rs");

/// Keep room for the counted mappings and default heaps at 1,000 Store-backed Places.
#[test]
fn a_pack_host_has_room_for_its_places() {
    let host_bytes = 64 * GIB + GIB / 2;
    assert_eq!(memory_limit(None, 2008, host_bytes), 64 * GIB);
    let limit = memory_limit(None, 1000, host_bytes);
    assert_eq!(limit, 35 * GIB);
    // The 9454 Serving snapshot counted 15,455,052 KiB of writable mappings.
    let mapped_bytes = 15_455_052 << 10;
    let heap_allowance = 1000 * hirsel_config_schema::launch::PLACE_DEFAULT_BYTES;
    assert!(limit >= DEFAULT_LIMIT + mapped_bytes + heap_allowance);
    assert_eq!(memory_limit(None, 64, 0), 6 * GIB, "the default 64 Places");
    assert_eq!(memory_limit(None, 1000, 0), 35 * GIB, "an unknown host");
}

#[test]
fn a_pack_host_keeps_at_least_a_helpers_limit() {
    assert_eq!(memory_limit(None, 0, 64 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, 1, 64 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, 1000, 2 * GIB), DEFAULT_LIMIT);
    assert_eq!(memory_limit(None, u64::MAX, 0) % GIB, 0);
}

#[test]
fn an_operators_limit_holds() {
    assert_eq!(memory_limit(Some(2 * GIB), 1000, 64 * GIB), 2 * GIB);
    assert_eq!(memory_limit(Some(100 * GIB), 1, 64 * GIB), 100 * GIB);
    assert_eq!(memory_limit(Some(3 << 20), 0, 0), 3 << 20);
}

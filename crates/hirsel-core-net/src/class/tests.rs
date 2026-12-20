use super::*;
use std::net::IpAddr;

include!("cases.rs");

/// NET-18 `public_class_table`: every row's first and last address and the
/// public address just outside it, and the named embedded cases. Expected
/// classes and CPython 3.14.0's `is_global` come from `oracle.py`, which checks
/// the table against the IANA special-purpose registries.
#[test]
fn public_class_table() {
    for &(text, expected, _cpython_global) in CASES {
        let (family, bits) = match text.parse().unwrap() {
            IpAddr::V4(ip) => (0, u128::from(u32::from(ip))),
            IpAddr::V6(ip) => (1, u128::from(ip)),
        };
        assert_eq!(
            class_of(family, (bits >> 64) as u64, bits as u64),
            expected,
            "{text}"
        );
    }
}

use super::{Fixture, PUBLIC, StoreId, diff_law, loopback_law};
use serde_json::Value;
use std::fs;

pub(super) fn logged_version(log: &str) -> u64 {
    log.lines()
        .find(|line| line.starts_with("hirsel dev: serving generation"))
        .unwrap()
        .split_once(", activation ")
        .unwrap()
        .1
        .split_once(',')
        .unwrap()
        .0
        .parse()
        .unwrap()
}

pub(super) fn seed_old(fixture: &Fixture) -> (Value, StoreId) {
    let mut old = fixture.dev("old", &[]);
    old.wait_for(PUBLIC);
    let old_ref = fixture.state()[2]["active"].clone();
    let address = diff_law::dev_public_address(&old);
    diff_law::dev_call_entry(fixture, &address, "runner/dev_fixture_seed", &[]);
    let id = fixture.probe(&old, 1, 271828);
    old.stop();
    (old_ref, id)
}

pub(super) fn activate_release_two(
    fixture: &Fixture,
    old_ref: &Value,
    id: StoreId,
) -> (Value, Vec<u8>, u64) {
    fixture.release(2);
    let mut changed = fixture.dev("changed", &[]);
    changed.wait_for(PUBLIC);
    let new_ref = fixture.state()[2]["active"].clone();
    let new_image = fs::read(fixture.executable(&new_ref)).unwrap();
    assert_ne!(old_ref["identity"], new_ref["identity"]);
    let log = changed.log();
    let version = logged_version(&log);
    assert!(version > 1);
    assert!(log.contains(&format!("installed activation {version}\n")));
    assert_eq!(fixture.probe(&changed, version, 271830), id);
    changed.stop();
    (new_ref, new_image, version)
}

pub(super) fn restore_predecessor(
    fixture: &Fixture,
    outside: Fixture,
    old_ref: &Value,
    id: StoreId,
    activation: u64,
) -> u64 {
    let store = fixture.store();
    let mut dev = outside.dev("outside-writer", &["--store", store.to_str().unwrap()]);
    dev.wait_for(PUBLIC);
    let log = dev.log();
    let old_version = logged_version(&log);
    assert!(old_version > activation);
    assert!(log.contains(&format!("installed activation {old_version}\n")));
    let active = &outside.state()[2]["active"];
    assert_eq!(active["identity"], old_ref["identity"]);
    assert_eq!(loopback_law::store_id(&store), id);
    let read = diff_law::dev_call_entry(
        &outside,
        &diff_law::dev_public_address(&dev),
        "runner/dev_fixture_read",
        &[],
    );
    assert_eq!(read["value"].as_u64(), Some(271828));
    dev.stop();
    old_version
}

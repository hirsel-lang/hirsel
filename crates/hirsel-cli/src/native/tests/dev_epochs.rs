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

fn add_value_index(fixture: &Fixture) {
    let source = fixture.law.path("runner/dev_place.hirsel");
    let original = fs::read_to_string(&source).unwrap();
    let query = r#"    let value = option.unwrap(result.unwrap(store.fetch(tx, h.data, 0u64)))
    Ok(Answer(value: value + DEV_FIXTURE_RELEASE, covers: covers()))"#;
    assert_eq!(original.matches(query).count(), 1, "fixture query changed");
    let mut edit = original
        .replace(
            "    data: DevFixtureTable,",
            "    data: DevFixtureTable,\n    by_value: store.Index[u64, u64, u64, ()],",
        )
        .replace(
            "let data = store.declare_table_with(",
            "let mut data = store.declare_table_with(",
        )
        .replace(
            "    let held = store.finish(",
            r#"    let by_value = store.index_one(
        mut declaration, mut data, "by_value", Unique, dev_by_value, std.codec.key_u64(),
    )?
    let held = store.finish("#,
        )
        .replace(
            "        held: held,",
            "        by_value: by_value,\n        held: held,",
        )
        .replace(
            query,
            r#"    let mut rows = result.unwrap(store.lookup(tx, h.by_value, Unbounded, Unbounded))
    for k in 1u64 .. 33u64 {
        assert(result.unwrap(store.next_indexed(mut rows)) == Some((k, 1000u64 + k)))
    }
    let (key, value) = option.unwrap(result.unwrap(store.next_indexed(mut rows)))
    assert(key == 0u64)
    assert(result.unwrap(store.next_indexed(mut rows)) == None)
    Ok(Answer(value: value + 2u64, covers: covers()))"#,
        );
    edit.push_str(
        "\nfn dev_by_value(_key: u64, value: u64) -> Result[u64, Capacity] {\n    Ok(value)\n}\n",
    );
    fs::write(source, edit).unwrap();
}

#[test]
fn package_dev_cold_index_upgrade() {
    let mut fixture = Fixture::dedicated();
    fixture.external_store = Some(fixture.law.path("durable"));
    diff_law::write_dev_diff_fixture(&fixture);
    let (old, id) = seed_old(&fixture);
    let mut writer = fixture.dev("writer", &[]);
    writer.wait_for(PUBLIC);
    let address = diff_law::dev_public_address(&writer);
    for key in 1..=32 {
        diff_law::dev_call_entry(
            &fixture,
            &address,
            "runner/dev_fixture_put_row",
            &["--k", &key.to_string(), "--v", &(1000 + key).to_string()],
        );
    }
    let before = loopback_law::store_head(&fixture.store());
    assert_eq!(before.store, id);
    assert!(before.epoch > 1);
    assert_eq!(old["identity"], serde_json::json!(before.binding));
    writer.stop();

    add_value_index(&fixture);
    fs::remove_file(fixture.law.path("runner/.hirsel-dev/state.json")).unwrap();
    let mut upgrade = fixture.dev("index", &[]);
    upgrade.wait_for(PUBLIC);
    let installed = loopback_law::store_head(&fixture.store());
    assert_eq!(installed.store, id);
    assert!(installed.activation > before.activation);
    assert_ne!(installed.binding, before.binding);
    let state = fixture.state();
    assert!(state[2]["pending"].is_null());
    assert_eq!(
        state[2]["active"]["identity"],
        serde_json::json!(installed.binding)
    );
    assert_eq!(fixture.probe(&upgrade, installed.activation, 271830), id);
    assert!(
        upgrade
            .stop()
            .contains(&format!("installed activation {}\n", installed.activation))
    );

    let mut reopened = fixture.dev("indexed-reopen", &[]);
    reopened.wait_for(PUBLIC);
    let again = loopback_law::store_head(&fixture.store());
    assert_eq!(again.activation, installed.activation);
    assert_eq!(again.binding, installed.binding);
    assert_eq!(fixture.probe(&reopened, installed.activation, 271830), id);
    assert!(!reopened.stop().contains("installed activation"));
}

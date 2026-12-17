use super::*;

pub(super) fn blob(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u32).to_le_bytes());
    out.extend_from_slice(value);
}

pub(super) fn scalar(op: u8) -> Vec<u8> {
    vec![3, 0, 0, 0, 0, op]
}
pub(super) fn entry(module: &str, name: &str) -> Exported {
    exported(
        module,
        name,
        EntryKind::Compute,
        &scalar(6),
        &scalar(6),
        None,
    )
}

pub(super) fn exported(
    module: &str,
    name: &str,
    kind: EntryKind,
    args: &[u8],
    result: &[u8],
    recovery: Option<Recovery>,
) -> Exported {
    let wire = exported_wire(module, name, kind, args, result, recovery);
    Exported::read(&mut Reader::new(&wire)).unwrap()
}

pub(super) fn exported_wire(
    module: &str,
    name: &str,
    kind: EntryKind,
    args: &[u8],
    result: &[u8],
    recovery: Option<Recovery>,
) -> Vec<u8> {
    let mut wire = Vec::new();
    wire.extend_from_slice(&(kind as u32).to_le_bytes());
    blob(
        &mut wire,
        format!("\x03app@1/{module}/{name}(take u64)->u64").as_bytes(),
    );
    blob(&mut wire, args);
    blob(&mut wire, result);
    wire.extend_from_slice(&u32::from(recovery.is_some()).to_le_bytes());
    if let Some(recovery) = recovery {
        wire.extend_from_slice(&(recovery as u32).to_le_bytes());
    }
    wire.extend_from_slice(&8192u64.to_le_bytes());
    wire.extend_from_slice(&u32::from(kind == EntryKind::Query).to_le_bytes());
    if kind == EntryKind::Query {
        wire.extend_from_slice(&0u32.to_le_bytes()); // Reads::Primary
    }
    wire.extend_from_slice(&codec_fingerprint(args).to_le_bytes());
    wire.extend_from_slice(&codec_fingerprint(result).to_le_bytes());
    blob(&mut wire, &[1; 32]);
    wire
}

pub(super) fn slot(
    out: &mut Vec<u8>,
    name: &str,
    kind: u32,
    key: &[u8],
    key_json: &[u8],
    row: &[u8],
    disclosed: bool,
) {
    blob(out, name.as_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    for schema in [key, key_json, row] {
        blob(out, schema);
    }
    out.push(u8::from(disclosed));
}

pub(super) fn query_result(value: u8, count: u32) -> Vec<u8> {
    let mut result = Vec::new();
    blob(&mut result, &scalar(value));
    result.extend_from_slice(&count.to_le_bytes());
    result
}

pub(super) fn room_result(peers: u32, state_max: u32, message_max: u32) -> Vec<u8> {
    let mut result = Vec::new();
    blob(&mut result, &scalar(0));
    blob(&mut result, &0u32.to_le_bytes());
    blob(&mut result, &scalar(3));
    blob(&mut result, &scalar(13));
    for limit in [peers, 0, state_max, message_max] {
        result.extend_from_slice(&limit.to_le_bytes());
    }
    result
}

/// Declares retention, which this Describe layout does not carry.
pub(super) fn retain(entry: &mut Exported, retention: Retention) {
    let (EntryBinding::Query(query)
    | EntryBinding::Room { query, .. }
    | EntryBinding::Event { query, .. }) = &mut entry.binding
    else {
        panic!("only a subscribable entry declares slots");
    };
    query.retention = retention;
}

/// The local board: a disclosed `cards` table, an opaque `comments` table, a pinnable cut and a
/// recovered `move_card`.
pub(super) fn board_entries() -> Vec<Exported> {
    let mut result = query_result(0, 2);
    for name in ["cards", "comments"] {
        slot(
            &mut result,
            name,
            0,
            &[4, 0, 0, 0, 0, 6],
            &scalar(6),
            &scalar(13),
            name == "cards",
        );
    }
    let mut cards = exported(
        "kanban",
        "cards",
        EntryKind::Query,
        &scalar(0),
        &result,
        None,
    );
    retain(&mut cards, Retention::Pinnable { max_bytes: 1048576 });
    let move_card = exported(
        "kanban",
        "move_card",
        EntryKind::Transact,
        &scalar(6),
        &scalar(6),
        Some(Recovery::Recovered),
    );
    vec![cards, move_card]
}

// Keep the browser decoder's golden bytes tied to the same writer and reader as the SDK laws.
fn client_describe() -> Vec<u8> {
    let mut wire = u32::MAX.to_le_bytes().to_vec();
    wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
    blob(&mut wire, &[7; 32]);
    blob(&mut wire, "café".as_bytes());
    wire.extend(u64::MAX.to_le_bytes());
    blob(&mut wire, &[8; 32]);
    wire.extend(4u32.to_le_bytes());

    let mut query = query_result(0, 2);
    slot(
        &mut query,
        "cards",
        0,
        &[4, 0, 0, 0, 0, 6],
        &scalar(6),
        &scalar(13),
        true,
    );
    slot(&mut query, "count", 1, &[], &scalar(0), &scalar(5), false);
    wire.extend(exported_wire(
        "m",
        "view",
        EntryKind::Query,
        &scalar(0),
        &query,
        None,
    ));
    wire.extend(exported_wire(
        "m",
        "move",
        EntryKind::Transact,
        &scalar(6),
        &scalar(6),
        Some(Recovery::Participating),
    ));
    wire.extend(exported_wire(
        "m",
        "chat",
        EntryKind::Room,
        &scalar(0),
        &room_result(4, 8, 64),
        None,
    ));
    let mut event = Vec::new();
    blob(&mut event, b"hirsel.event.v1");
    event.extend(query);
    blob(&mut event, &scalar(13));
    wire.extend(exported_wire(
        "m",
        "news",
        EntryKind::Event,
        &scalar(6),
        &event,
        None,
    ));
    wire.extend([0; 20]); // tables, HTTP, hooks, Hub, sizing
    wire
}

#[test]
fn browser_describe_golden() {
    let wire = client_describe();
    Describe::read(&wire).unwrap();
    assert_eq!(
        hirsel_core_ids::hex::encode(&wire),
        include_str!("../../client/tests/board/describe.hex").trim()
    );
}

pub(super) fn board_description() -> Describe {
    let tx = exported(
        "main",
        "write_note",
        EntryKind::Transact,
        &scalar(13),
        &[3, 0, 0, 0, 0, 17, 5, 13],
        Some(Recovery::Recovered),
    );
    let granted = exported(
        "main",
        "secret_ping",
        EntryKind::Granted,
        &scalar(0),
        &scalar(6),
        None,
    );

    // Query with a typed descending key, an encoded suffix, and a Cell.
    let mut result = query_result(0, 3);
    slot(
        &mut result,
        "ranked",
        0,
        &[4, 0, 0, 0, 0, 18, 2, 0, 0, 0, 5, 21, 13],
        &[3, 0, 0, 0, 0, 18, 2, 0, 0, 0, 5, 13],
        &scalar(13),
        true,
    );
    slot(
        &mut result,
        "scores",
        0,
        &[4, 0, 0, 0, 0, 18, 2, 0, 0, 0, 13, 12],
        &[3, 0, 0, 0, 0, 18, 2, 0, 0, 0, 13, 12],
        &scalar(6),
        false,
    );
    slot(&mut result, "counter", 1, &[], &scalar(0), &scalar(6), true);
    let mut query = exported("main", "board", EntryKind::Query, &scalar(0), &result, None);
    retain(&mut query, Retention::Pinnable { max_bytes: 4096 });

    let mut ev_result = Vec::new();
    blob(&mut ev_result, b"hirsel.event.v1");
    ev_result.extend(query_result(0, 0));
    blob(&mut ev_result, &scalar(13));
    let event = exported(
        "main",
        "updates",
        EntryKind::Event,
        &scalar(0),
        &ev_result,
        None,
    );

    // Second module entry sharing leaf name `board` to test collision-free disambiguation.
    let other_compute = entry("extra", "board");
    let room = exported(
        "main",
        "lounge",
        EntryKind::Room,
        &scalar(0),
        &room_result(4, 16, 64),
        None,
    );

    Describe {
        digest: vec![1, 2, 3],
        target: "x86_64-unknown-linux-gnu".into(),
        n_place: 16_777_216,
        revision: vec![9; 32],
        exported: vec![tx, granted, query, event, other_compute, room],
        tables: vec![],
        bindings: vec![],
        hooks: vec![],
        host_entries: vec![],
        sizing: None,
    }
}

pub(super) fn installed(exports: &[&[u8]]) -> Vec<u8> {
    let mut wire = u32::MAX.to_le_bytes().to_vec();
    wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
    blob(&mut wire, &[7; 32]);
    blob(&mut wire, b"t");
    wire.extend(17u64.to_le_bytes());
    blob(&mut wire, &[42; 32]);
    wire.extend((exports.len() as u32).to_le_bytes());
    for entry in exports {
        wire.extend_from_slice(entry);
    }
    wire.extend([0; 20]);
    wire
}

pub(super) fn compute_with_claim(args_fp: u64, result: u8) -> Vec<u8> {
    let mut row = exported_wire(
        "m",
        "commit",
        EntryKind::Compute,
        &scalar(6),
        &scalar(result),
        None,
    );
    let at = row.len() - (8 + 8 + 4 + 32);
    row[at..at + 8].copy_from_slice(&args_fp.to_le_bytes());
    row[at + 8..at + 16].copy_from_slice(&codec_fingerprint(&scalar(6)).to_le_bytes());
    row
}

pub(super) fn describe_sections(collection: u8, mode: u32, role: u32) -> Vec<u8> {
    let mut wire = vec![255, 255, 255, 255];
    wire.extend(hirsel_core_ids::launch::DESCRIBE_VERSION.to_le_bytes());
    blob(&mut wire, &[]);
    blob(&mut wire, b"t");
    wire.extend(17u64.to_le_bytes());
    blob(&mut wire, &[]);
    wire.extend(0u32.to_le_bytes());
    wire.extend(1u32.to_le_bytes());
    blob(&mut wire, b"items");
    wire.extend(1u32.to_le_bytes());
    wire.extend(0u32.to_le_bytes());
    wire.push(collection);
    wire.extend(1u32.to_le_bytes());
    blob(&mut wire, b"watch");
    wire.extend(0u32.to_le_bytes());
    blob(&mut wire, b"/watch");
    blob(&mut wire, b"entry");
    wire.extend(0u32.to_le_bytes());
    wire.extend(mode.to_le_bytes());
    wire.extend(200u16.to_le_bytes());
    wire.extend(400u16.to_le_bytes());
    for bound in [1024u64, 1024, 1000, 1000] {
        wire.extend(bound.to_le_bytes());
    }
    wire.extend(0u32.to_le_bytes());
    wire.extend(1u32.to_le_bytes());
    wire.extend(role.to_le_bytes());
    blob(&mut wire, b"\x03app@1/main/leave");
    blob(&mut wire, &[1; 32]);
    wire.extend(8192u64.to_le_bytes());
    wire.extend(50u64.to_le_bytes());
    wire.extend(0u32.to_le_bytes()); // host entries
    wire.extend(0u32.to_le_bytes());
    wire
}

pub(super) const PIN: MemberPin<'static> = MemberPin {
    executable: &[7; 32],
    revision: &[42; 32],
    n_place: 17,
};
pub(super) const COMPUTE: ExportContract<'static> = ExportContract {
    identity: b"\x03app@1/m/commit(take u64)->u64",
    kind: EntryKind::Compute,
    recovery: None,
    args_fp: 0x8dbfb7fd6918702c,
    result_fp: 0x8dbfb7fd6918702c,
    reply_max: 8192,
};

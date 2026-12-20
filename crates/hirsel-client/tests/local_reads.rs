use hirsel_client::codec::{CodecError, decode, decode_key_prefix, encode_key};
use hirsel_client::protocol::RowKeyTable;
use serde_json::Value;

hirsel_guard::install!();

const CORPUS: &str = include_str!("../../../tools/sdk-bindings/client/tests/local-reads.json");

fn hex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn corpus_keys_sort_by_table_then_key_and_rows_are_little_endian() {
    let corpus: Value = serde_json::from_str(CORPUS).unwrap();
    let rows = &corpus["steps"][0]["group"]["rows"];
    let mut previous = Vec::new();
    for (row, key, value) in [
        (0, 10u64, 100u64),
        (1, 20, 200),
        (2, 30, 300),
        (3, 40, 400),
        (4, 10, 7),
    ] {
        let row = &rows[row];
        let bytes = hex(row["key"].as_str().unwrap());
        let table = 5 + row["slot"].as_u64().unwrap() as RowKeyTable;
        assert_eq!(decode_key_prefix::<RowKeyTable>(&bytes), Ok((table, 4)));
        assert_eq!(decode_key_prefix::<u64>(&bytes[4..]), Ok((key, 8)));
        assert_eq!(encode_key(&(table, key)).unwrap(), bytes);
        assert!(bytes > previous);
        previous = bytes;
        assert_eq!(
            decode::<u64>(&hex(row["value"].as_str().unwrap())),
            Ok(value)
        );
    }
}

#[test]
fn ordered_bytes_stop_at_the_terminator_and_refuse_invalid_escapes() {
    let bytes = [1, 0, 255, 2, 0, 0, 3];
    assert_eq!(decode_key_prefix::<Vec<u8>>(&bytes), Ok((vec![1, 0, 2], 6)));
    assert_eq!(encode_key(&vec![1u8, 0, 2]).unwrap(), bytes[..6]);
    assert_eq!(
        decode_key_prefix::<Vec<u8>>(&[0, 1]),
        Err(CodecError::InvalidEscape)
    );
    assert_eq!(
        decode_key_prefix::<Vec<u8>>(&bytes[..5]),
        Err(CodecError::Truncated)
    );
}

#[cfg(hirsel_tap)]
#[test]
fn tap_gap_discards_only_affected_images() {
    use hirsel_client::protocol::{Group, Publication, PublishedBatch, PublishedGap};
    use hirsel_client::tap::TapProjection;

    let mut projection = TapProjection::default();
    projection.fold(&Publication::Batch(PublishedBatch {
        version: Some(7),
        groups: vec![
            Group::Complete(1, vec![0xaa], vec![], vec![]),
            Group::Complete(2, vec![0xbb], vec![], vec![]),
        ],
        fates: vec![],
    }));
    assert_eq!(projection.images[&1].value, "aa");
    projection.fold(&Publication::Gap(PublishedGap {
        after: Some(7),
        handles: vec![1],
        fates: vec![],
    }));
    assert!(!projection.images.contains_key(&1));
    assert_eq!(projection.images[&2].value, "bb");
    assert_eq!(projection.version, Some(7));
}

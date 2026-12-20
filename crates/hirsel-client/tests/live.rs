use hirsel_client::codec::{CodecError, decode, encode};
use hirsel_client::protocol::{Frame, LocalDone, Outcome, Server};

hirsel_guard::install!();

// A holder batch with one returned local call, as consumed by the wire fault controller.
const BATCH: &[u8] = &[
    6, 0, 0, 0, // Batch
    7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // Holder
    9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, // groups, stored calls
    1, 0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0xab, 0xcd, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, // queue, credit, round
];

#[test]
fn holder_completion_has_the_expected_wire_layout() {
    let frame = Frame::Batch(
        7,
        Server::Holder,
        9,
        vec![],
        vec![],
        vec![LocalDone {
            id: 42,
            outcome: Outcome::Returned(vec![0xab, 0xcd]),
        }],
        vec![],
        None,
        None,
    );
    assert_eq!(encode(&frame).unwrap(), BATCH);
    assert_eq!(decode::<Frame>(BATCH), Ok(frame));
}

#[test]
fn only_complete_unambiguous_batches_decode() {
    for n in 0..BATCH.len() {
        assert_eq!(
            decode::<Frame>(&BATCH[..n]),
            Err(CodecError::Truncated),
            "{n}"
        );
    }
    let mut bytes = BATCH.to_vec();
    bytes.push(0);
    assert_eq!(decode::<Frame>(&bytes), Err(CodecError::TrailingBytes));
    for tag in [0, 12, 44, 58, 62] {
        let mut bytes = BATCH.to_vec();
        bytes[tag] = 255;
        assert_eq!(
            decode::<Frame>(&bytes),
            Err(CodecError::InvalidTag),
            "{tag}"
        );
    }
}

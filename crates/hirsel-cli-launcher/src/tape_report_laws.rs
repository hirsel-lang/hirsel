use super::verification_json;
use hirsel_tape_format::verify::{
    CausalEdge, FramePos, Gap, GapKind, RegisterWitness::*, VerifyReport, Violation::*,
};
use serde_json::json;

#[test]
fn tape_report_preserves_evidence_and_nested_witnesses() {
    let report = VerifyReport {
        sealed: 3,
        opaque: 1,
        pruned: 0,
        blobs: 4,
        violations: vec![
            BlobDigestMismatch {
                digest: [0; 32],
                actual: [0xab; 32],
                block: u64::MAX,
            },
            BlobCycle {
                cycle: vec![[0xff; 32], [1; 32]],
            },
            CausalCycle {
                edges: vec![CausalEdge {
                    from: FramePos {
                        stream: 7,
                        frame: 2,
                    },
                    to: FramePos {
                        stream: u32::MAX,
                        frame: u64::MAX,
                    },
                    kind: "send",
                }],
            },
            DuplicateRelease {
                kind: "channel",
                home_stream: 5,
                home_ordinal: 6,
                first_unit: "a".into(),
                first_frame: 7,
                second_unit: "b".into(),
                second_frame: 8,
            },
            RegisterViolation(UnmatchedRead {
                reader_unit: "a".into(),
                reader_stream: 1,
                frame: 2,
                home_stream: 3,
                home_reg_ord: 4,
                version: 5,
                digest: Some([0x12; 32]),
            }),
            RegisterViolation(NonMonotonicRead {
                reader_unit: "a".into(),
                reader_stream: 1,
                frame: 2,
                reader_ordinal: 3,
                home_stream: 4,
                home_reg_ord: 5,
                prev_version: 7,
                observed_version: 6,
            }),
            RegisterViolation(InvalidRepeatCount {
                reader_unit: "c".into(),
                reader_stream: 9,
                frame: 10,
                repeat_count: 0,
            }),
            RegisterViolation(DuplicatePublishVersion {
                home_stream: 1,
                home_reg_ord: 2,
                version: 3,
                first_unit: "c".into(),
                first_frame: 4,
                second_unit: "d".into(),
                second_frame: 5,
            }),
            RegisterViolation(StaleReadAfterPublish {
                publish_unit: "b".into(),
                publish_frame: 1,
                publish_version: 7,
                reader_unit: "c".into(),
                read_frame: 3,
                read_version: 2,
                home_stream: 5,
                home_reg_ord: 6,
            }),
        ],
        unproven: vec![UnmatchedTake {
            receiver: "child".into(),
            take_frame: 2,
            conn: 3,
            sender: "source".into(),
            send_seq: 4,
        }],
        gaps: vec![Gap {
            kind: GapKind::Opaque,
            unit: "λ\n\"".into(),
            stream: 8,
            frame: 0,
        }],
    };
    let result = verification_json(&report).unwrap();
    assert_eq!(result["verdict"], "Violated");
    let rows = &result["violations"];
    for (i, v) in report.violations.iter().enumerate() {
        assert_eq!(rows[i]["message"], v.to_string());
    }
    assert_eq!(rows[0]["digest"], format!("sha256:{}", "00".repeat(32)));
    assert_eq!(rows[0]["actual"], format!("sha256:{}", "ab".repeat(32)));
    assert_eq!(rows[0]["block"], u64::MAX);
    assert_eq!(
        rows[1]["cycle"],
        json!([
            format!("sha256:{}", "ff".repeat(32)),
            format!("sha256:{}", "01".repeat(32))
        ])
    );
    assert_eq!(
        rows[2]["edges"],
        json!([{"from":{"stream":7,"frame":2},"to":{"stream":u32::MAX,"frame":u64::MAX},"kind":"send"}])
    );
    assert_eq!(rows[3]["kind"], "DuplicateRelease");
    assert_eq!(rows[3]["resource_kind"], "channel");
    assert_eq!(rows[3]["second_frame"], 8);
    assert_eq!(
        rows[4]["witness"]["digest"],
        format!("sha256:{}", "12".repeat(32))
    );
    assert_eq!(rows[5]["witness"]["prev_version"], 7);
    assert_eq!(rows[5]["witness"]["observed_version"], 6);
    assert_eq!(rows[6]["witness"]["repeat_count"], 0);
    assert_eq!(rows[7]["witness"]["second_unit"], "d");
    assert_eq!(rows[8]["witness"]["register_kind"], "StaleReadAfterPublish");
    assert_eq!(rows[8]["witness"]["read_version"], 2);
    assert_eq!(result["unproven"][0]["send_seq"], 4);
    assert_eq!(
        result["gaps"][0],
        json!({"kind":"Opaque","message":"Opaque λ\n\"","unit":"λ\n\"","stream":8,"frame":0})
    );
}

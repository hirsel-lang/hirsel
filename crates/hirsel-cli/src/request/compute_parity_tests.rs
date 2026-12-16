use super::parity::{
    CauseWire, OutcomeWire, compare_traces, decode_native_trace, encode_native_input,
    extract_compute_section, plan_traces_from_options, validate_traces_plan,
};
use hirsel_cli_args::ComputeParityOption;

#[test]
fn sealed_compute_parity_plan_traces_and_validates_roles() {
    let (traces, roots, state) = plan_traces_from_options(vec![
        ComputeParityOption::ComputeExport("pkg@1/mod/entry".into()),
        ComputeParityOption::ComputeInput("0a1b".into()),
        ComputeParityOption::ComputeState("pkg@1/mod/State".into()),
    ])
    .unwrap();
    assert_eq!(state.as_deref(), Some("pkg@1/mod/State"));
    assert_eq!(roots.len(), 1);
    assert_eq!(traces.len(), 1);
    assert!(traces[0].0);
    assert_eq!(traces[0].2[0].1, vec![0x0a, 0x1b]);

    let labels = validate_traces_plan(
        16,
        vec![(true, false, vec![("pkg@1/mod/entry".into(), 1, 2)])],
    )
    .unwrap();
    assert_eq!(labels, vec![vec!["pkg@1/mod/entry input 1".to_string()]]);

    let err = validate_traces_plan(
        1,
        vec![(true, false, vec![("pkg@1/mod/entry".into(), 1, 2)])],
    )
    .unwrap_err();
    assert!(err.to_string().contains("1-byte wire limit"), "{err}");
}

#[test]
fn sealed_compute_parity_extracts_wasm_section_and_roundtrips_native_wire() {
    let mut wasm = b"\0asm\x01\0\0\0".to_vec();
    wasm.push(0);
    wasm.push(20);
    wasm.push(17);
    wasm.extend_from_slice(b"hirsel.compute.v2");
    wasm.extend_from_slice(b"{}");
    assert_eq!(extract_compute_section(&wasm).unwrap(), b"{}");

    let encoded = encode_native_input(64, 1024, 5000, &[(3, &[0xde, 0xad])]);
    assert_eq!(encoded.len(), 24 + 4 + 8 + 2);

    let mut stdout = Vec::new();
    stdout.extend_from_slice(&0u32.to_le_bytes());
    stdout.extend_from_slice(&2u64.to_le_bytes());
    stdout.extend_from_slice(&[0x01, 0x0a]);
    let native =
        decode_native_trace(&stdout, "", Some(0), true, "exit status: 0".into(), &[1]).unwrap();
    let wasm_out = vec![OutcomeWire {
        tag: 0,
        bytes: vec![0x01, 0xff],
        refusal_kind: 0,
        refusal_at: 0,
        causes: Vec::new(),
        engine_trap: String::new(),
    }];
    let diffs = compare_traces(&native, &wasm_out);
    assert_eq!(
        diffs,
        vec![(0, "result byte 1 differs (native 0a, Wasm32 ff)".into())]
    );

    let stderr = "OutOfTime(steps: 99) at app.hirsel:4:2\n";
    let trapped = decode_native_trace(
        &[],
        stderr,
        Some(101),
        false,
        "exit status: 101".into(),
        &[0, 2],
    )
    .unwrap();
    assert_eq!(trapped.len(), 2);
    assert_eq!(trapped[0].tag, 2);
    assert_eq!(
        trapped[0].causes,
        vec![CauseWire {
            kind: 8,
            site_tag: 1,
            site_str: "app.hirsel:4:2".into(),
            site_raw: 0,
            a: 99,
            b: 0,
        }]
    );
    assert_eq!(trapped[1].tag, 4);
}

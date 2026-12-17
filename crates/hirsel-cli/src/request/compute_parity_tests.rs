use super::parity::{
    CauseWire, DescriptorSites, OutcomeWire, SiteResolver, compare_traces, decode_native_trace,
    encode_native_input, extract_compute_section, host_ir, plan_traces_from_options,
    validate_traces_plan,
};
use hirsel_cli_args::ComputeParityOption;
use hirsel_core_driver::{compute::NativeCompute, host::HOST_TARGET};
use hirsel_core_ids::{ContentHash, DefPath};
use hirsel_core_ir::source::{ItemSource, SourceFile, SourceMap};
use std::{
    os::unix::process::ExitStatusExt,
    process::{ExitStatus, Output},
};

fn host_output(stdout: Vec<u8>) -> Output {
    Output {
        status: ExitStatus::from_raw(0),
        stdout,
        stderr: vec![],
    }
}

fn sites(body: &[u8]) -> SiteResolver {
    let source = "intro\nabc";
    let mut sources = SourceMap::default();
    sources.files.push(SourceFile {
        path: "app.hirsel".into(),
        digest: ContentHash::of_bytes(source.as_bytes()),
        text: source.into(),
    });
    sources.items.insert(
        DefPath::from_full("pkg@1/mod/entry").unwrap(),
        ItemSource {
            file: 0,
            file_offset: 6,
        },
    );
    DescriptorSites::read(body)
        .unwrap()
        .resolve(&sources)
        .unwrap()
}

fn entry_sites() -> SiteResolver {
    sites(br#"{"descriptor":{"definitions":["pkg@1/mod/entry"],"sites":[[0,1]]}}"#)
}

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

    let encoded = encode_native_input(64, false, &[(3, &[0xde, 0xad])]);
    assert_eq!(&encoded[..8], &[64, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&encoded[8..16], &1u64.to_le_bytes());
    assert_eq!(&encoded[48..], &[3, 0, 0, 0, 2, 0, 0, 0, 0xde, 0xad]);

    let mut stdout = Vec::new();
    stdout.extend_from_slice(&0u32.to_le_bytes());
    stdout.extend_from_slice(&2u32.to_le_bytes());
    stdout.extend_from_slice(&[0x01, 0x0a]);
    let native = decode_native_trace(&host_output(stdout), 1, &entry_sites()).unwrap();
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

    assert_eq!(
        compare_traces(&native, &[]),
        vec![(0, "trace length differs (native 1, Wasm32 0)".into())]
    );
}

#[test]
fn sealed_compute_parity_resolves_each_products_portable_site_table() {
    let other =
        sites(br#"{"descriptor":{"definitions":["pkg@1/mod/entry"],"sites":[[0,0],[0,1]]}}"#);
    let output = host_output(
        [2u32, 8, 1, 99, 0, 0, 0, 0, 65]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect(),
    );
    let native = decode_native_trace(&output, 2, &entry_sites()).unwrap();
    assert_eq!(native[0].tag, 2);
    assert_eq!(
        native[0].causes,
        vec![CauseWire {
            kind: 8,
            site_tag: 1,
            site_str: "app.hirsel:2:2".into(),
            site_raw: 0,
            a: 99,
            b: 0,
        }]
    );
    assert_eq!(native[1].tag, 5);
    let mut wasm = native.clone();
    let cause = &mut wasm[0].causes[0];
    (cause.site_tag, cause.site_str, cause.site_raw) = other.resolve(2);
    assert!(compare_traces(&native, &wasm).is_empty());
    wasm[0].causes[0].site_str = other.resolve(1).1;
    let diffs = compare_traces(&native, &wasm);
    assert_eq!(diffs.len(), 1);
    assert!(diffs[0].1.contains("OutOfTime@app.hirsel:2:2"));
    assert!(diffs[0].1.contains("OutOfTime@app.hirsel:2:1"));
}

#[test]
fn sealed_compute_parity_rejects_process_failures_even_with_guest_like_output() {
    for (status, message) in [
        (101 << 8, "OutOfTime(steps: 99) at app.hirsel:4:2\n"),
        (102 << 8, "run stop: Null\n"),
        (libc::SIGSEGV, ""),
    ] {
        for stdout in [vec![], 33u32.to_le_bytes().to_vec()] {
            let output = Output {
                status: ExitStatus::from_raw(status),
                stdout,
                stderr: message.as_bytes().to_vec(),
            };
            let err = decode_native_trace(&output, 1, &entry_sites()).unwrap_err();
            assert!(
                err.to_string().contains(&output.status.to_string()),
                "{err}"
            );
        }
    }
}

#[test]
fn compute_parity_host_object_imports_the_selected_product() {
    let product = NativeCompute {
        archive: vec![],
        header: String::new(),
        descriptor: br#"{"quoted":"\"\\\n"}"#.to_vec(),
        symbol: "hirsel_compute_v2_abcd".into(),
    };
    let object =
        hirsel_llvm_lazy::compile_ir_for_target(&host_ir(&product), false, HOST_TARGET).unwrap();
    let imports = hirsel_llvm_lazy::core::undefined_symbols(&object).unwrap();
    let products: Vec<_> = imports
        .iter()
        .filter_map(|name| std::str::from_utf8(name).ok())
        .map(|name| name.trim_start_matches('_'))
        .filter(|name| name.starts_with("hirsel_"))
        .collect();
    assert_eq!(products, [product.symbol.as_str()]);
}

use super::*;
use hirsel_core_layout::Target;
use serde_json::json;
use sha2::{Digest, Sha256};

#[test]
fn compute_target_selection_keeps_wasm32_arena_layout_across_native_and_wasm32() {
    let dir = tempfile::tempdir().unwrap();
    let root_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let libraries = root_dir.join("core");
    let fixture = root_dir.join("tools/tests/native_compute/fixtures/digest/targets.hirsel");

    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    let mut meter = Meter::new(false);
    let library = CheckRequest::libraries(&libraries, &dir.path().join("image")).unwrap();
    let (checked, image) = driver.produce_image(library, &mut meter).unwrap();
    let image = image.unwrap_or_else(|| panic!("{:?}", checked.diagnostics));

    let app = dir.path().join("app");
    std::fs::create_dir(&app).unwrap();
    std::fs::copy(&fixture, app.join("targets.hirsel")).unwrap();
    let root_package = crate::package("local/app");
    let mut request = CheckRequest::program(&app, &libraries, &dir.path().join("store")).unwrap();
    request
        .inputs
        .packages
        .retain(|p| p.package == root_package);
    request.entry = None;
    request.library = crate::LibraryInput::Image(image);

    let profile = ComputeProfile {
        memory_pages: 4,
        stack_bytes: 16 * 1024,
        cleanup_bytes: 4096,
    };

    let admit = |driver: &mut Driver,
                 root: &DefPath,
                 target: BuildTarget,
                 meter: &mut Meter|
     -> io::Result<(ComputeDescriptor, serde_json::Value, u64)> {
        let mut req = request.clone();
        let roots = std::slice::from_ref(root);
        let adapters =
            driver.compute_frames(&mut req, &root_package, roots, None, &[], target, meter)?;
        let mut units = Units::default();
        let (descriptor, map_key) = driver.compute_selection(
            req,
            &root_package,
            roots,
            None,
            &[],
            None,
            meter,
            target,
            false,
            Some(&mut units),
            Some(&adapters),
        )?;
        let exports: Vec<_> = descriptor
            .exports
            .iter()
            .map(|export| {
                adapters
                    .get(&export.definition)
                    .cloned()
                    .unwrap_or_else(|| Identity::plain(export.definition.clone()))
            })
            .collect();
        let public: Vec<_> = descriptor
            .exports
            .iter()
            .map(|export| Identity::plain(export.definition.clone()))
            .collect();
        let revisions = units.revisions(&public)?;
        let framed = units.join(&exports)?;
        let identities: Vec<_> = exports.iter().map(hirsel_compute::frame_metadata).collect();
        let fingerprints =
            hirsel_compute::descriptor_fingerprints(&units, &identities, &revisions)?;
        let section = hirsel_compute::descriptor_section(
            &descriptor,
            &framed,
            &revisions,
            profile,
            4096,
            fingerprints,
            map_key,
        )?;
        let mut wasm = b"\0asm\x01\0\0\0".to_vec();
        wasm.extend_from_slice(&section);
        let extracted =
            hirsel_core_contained::compile::compute_descriptor(&wasm).map_err(io::Error::other)?;
        let outer: serde_json::Value = serde_json::from_slice(extracted)?;
        let body = outer["descriptor"].clone();
        let digest =
            hirsel_core_ids::hex::encode(&Sha256::digest(serde_json::to_vec(&body).unwrap()));
        assert_eq!(outer["sha256"].as_str(), Some(digest.as_str()));

        let entry_module = units.join(&public)?;
        hirsel_core_ir::wf::module(&entry_module).unwrap();
        let func = entry_module
            .functions
            .iter()
            .enumerate()
            .find_map(|(i, f)| {
                (entry_module.identity(f.instance) == Identity::plain(root.clone()))
                    .then_some(hirsel_core_ir::FuncId(i as u32))
            })
            .unwrap();
        let eval_revs: hirsel_core_eval::Revisions = revisions
            .into_iter()
            .map(|(id, rev)| (id.digest(), rev))
            .collect();
        let report = hirsel_core_eval::run_entry(
            &entry_module,
            func,
            &[],
            u64::MAX,
            hirsel_core_eval::Nans::Canonical,
            None,
            1_000_000,
            &eval_revs,
            false,
            &[],
            None,
            None,
        )
        .0;
        let hirsel_core_eval::Outcome::Returned(values) = report.outcome else {
            panic!("expected returned u64, got {:?}", report.outcome);
        };
        assert_eq!(values.len(), 1);
        Ok((descriptor, body, values[0]))
    };

    let host_root = DefPath::from_full("local/app@1/targets/needs_host").unwrap();
    let free_root = DefPath::from_full("local/app@1/targets/needs_freestanding").unwrap();

    let wasm_err = admit(&mut driver, &host_root, BuildTarget::Wasm32, &mut meter)
        .unwrap_err()
        .to_string();
    assert!(
        wasm_err.contains(&host_root.to_string())
            && wasm_err.contains("target.unsupported: needs host")
            && !wasm_err.contains("needs freestanding"),
        "{wasm_err}"
    );

    let wasm_features = ["sign-ext", "bulk-memory", "nontrapping-fptoint", "simd128"];
    let (descriptor, section, value) =
        admit(&mut driver, &free_root, BuildTarget::Wasm32, &mut meter).unwrap();
    assert_eq!(value, 23);
    assert_eq!(descriptor.target, "wasm32-unknown-unknown");
    assert_eq!(descriptor.layout, "form-wasm32-v1");
    assert_eq!(descriptor.features, wasm_features);
    assert_eq!(section["target"], json!("wasm32-unknown-unknown"));
    assert_eq!(section["layout"], json!("form-wasm32-v1"));
    assert_eq!(section["features"], json!(wasm_features));

    for (native_target, expected_triple) in [
        (Target::X86_64Linux, "x86_64-unknown-linux-gnu"),
        (Target::Aarch64Linux, "aarch64-unknown-linux-gnu"),
    ] {
        let (descriptor, section, value) = admit(
            &mut driver,
            &host_root,
            BuildTarget::Native(native_target),
            &mut meter,
        )
        .unwrap();
        assert_eq!(value, 11);
        assert_eq!(descriptor.target, expected_triple);
        assert_eq!(descriptor.layout, "form-wasm32-v1");
        assert!(descriptor.features.is_empty());
        assert_eq!(section["target"], json!(expected_triple));
        assert_eq!(section["layout"], json!("form-wasm32-v1"));
        assert_eq!(section["features"], json!([]));

        let native_err = admit(
            &mut driver,
            &free_root,
            BuildTarget::Native(native_target),
            &mut meter,
        )
        .unwrap_err()
        .to_string();
        assert!(
            native_err.contains(&free_root.to_string())
                && native_err.contains("target.unsupported: needs freestanding")
                && !native_err.contains("needs host"),
            "{native_target:?}: {native_err}"
        );
    }
}

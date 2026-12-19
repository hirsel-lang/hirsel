hirsel_guard::install!();

use std::path::PathBuf;
use std::process::Command;

fn input_path(name: &str) -> PathBuf {
    let raw = std::env::var_os(name).unwrap_or_else(|| panic!("missing {name}"));
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }
}

#[test]
fn wasm_laws() {
    let driver_laws = input_path("HIRSEL_CONTAINED_DRIVER_TESTS");
    let driver_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../hirsel-driver-tests");
    let cases = [
        "native::tests::contained_modules_are_admitted_before_anything_compiles",
        "native::tests::contained_calls_run_in_the_tasks_own_instance",
        "native::tests::contained_tests_record_and_replay",
        "native::tests::contained_recipes_pin_their_module",
        "native::tests::a_synthetic_guest_keeps_import_state_per_instance_and_is_replaced",
    ];
    let mut passed = true;
    for engine in ["cranelift", "llvm"] {
        let output = Command::new(&driver_laws)
            .current_dir(&driver_dir)
            .args([
                "--exact",
                "--include-ignored",
                "--nocapture",
                "--test-threads=1",
            ])
            .args(cases)
            .env("HIRSEL_CONTAINED_TEST_ENGINE", engine)
            .env(
                "HIRSEL_CONTAINED_RUNTIME",
                input_path("HIRSEL_CONTAINED_RUNTIME"),
            )
            .env(
                "HIRSEL_CONTAINED_RECORD_RUNTIME",
                input_path("HIRSEL_CONTAINED_RECORD_RUNTIME"),
            )
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        println!("{engine} aarch64 contained laws\n{stdout}\n{stderr}");
        passed &= output.status.success()
            && cases
                .iter()
                .all(|case| stdout.contains(&format!("test {case} ... ok")));
    }
    assert!(passed, "aarch64 contained laws failed");
}

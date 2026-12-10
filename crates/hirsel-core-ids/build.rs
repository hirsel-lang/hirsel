use std::{env, fs, path::PathBuf};

fn main() {
    let schema = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../../core/core/launch_grant.hirsel");
    println!("cargo:rerun-if-changed={}", schema.display());
    let source = fs::read_to_string(schema).expect("read the launch-grant schema");
    let (_, variants) = source
        .split_once("pub type GrantKind:")
        .and_then(|(_, declaration)| declaration.split_once('='))
        .expect("GrantKind sum declaration");
    let names = variants.split('|').map(str::trim).collect::<Vec<_>>();
    for name in &names {
        assert!(
            name.starts_with(|c: char| c.is_ascii_uppercase())
                && name.bytes().all(|b| b.is_ascii_alphanumeric()),
            "expected a fieldless GrantKind variant, got {name:?}"
        );
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("grant_kinds.rs");
    fs::write(output, format!("grant_kinds!({});\n", names.join(", "))).unwrap();
}

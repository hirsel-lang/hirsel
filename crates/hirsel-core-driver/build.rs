use std::{env, fs, path::PathBuf};

fn main() {
    let repository = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let toolchain = repository.join("tools/native-toolchain");
    let read = |path: PathBuf| -> serde_json::Value {
        println!("cargo:rerun-if-changed={}", path.display());
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    };
    let registry = read(toolchain.join("system-libraries.json"));
    let lists: serde_json::Map<_, _> = registry["darwin"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, entry)| {
            let list = read(toolchain.join(format!("darwin/{name}.symbols")));
            assert_eq!(list["install_name"], entry["install_name"], "{name}");
            (
                name.clone(),
                serde_json::json!({"stub": format!("{name}.tbd"), "symbols": list["symbols"]}),
            )
        })
        .collect();
    fs::write(
        out.join("darwin-libraries.json"),
        serde_json::to_vec(&lists).unwrap(),
    )
    .unwrap();
}

use std::{env, fmt::Write as _, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../../core/std");
    println!(
        "cargo:rerun-if-changed={}",
        root.join("hirsel.hcfg").display()
    );
    let mut generated = String::from("const STD_SOURCES: &[(&str, &str)] = &[\n");
    for (file, _) in hirsel_config_schema::std_sources(&root).unwrap() {
        let path = root.join(&file);
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(path).unwrap();
        writeln!(generated, "({file:?}, {source:?}),").unwrap();
    }
    generated.push_str("];\n");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("std_sources.rs"), generated).unwrap();
}

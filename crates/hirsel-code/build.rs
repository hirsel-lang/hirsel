use std::{env, fs, path::PathBuf};

fn main() {
    // Loaders need the canonical digest, not a copy of every import name.
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("module-abi"), hirsel_mod::abi().0).unwrap();
}

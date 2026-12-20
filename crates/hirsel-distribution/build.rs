// Cargo uses the archive staged with launcher-grammar.json. Buck selects the
// reader for the link target directly in rust_rules.bzl.
fn main() {
    let dir = env!("CARGO_MANIFEST_DIR");
    println!("cargo:rerun-if-changed=libhirsel_distribution.a");
    println!("cargo:rustc-link-arg={dir}/libhirsel_distribution.a");
}

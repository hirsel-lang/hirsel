pub mod store_process;
pub mod test_root;

pub fn installed(name: &str) -> std::io::Result<std::path::PathBuf> {
    let root = std::env::var_os("HIRSEL_PLACE_TEST_INSTALL")
        .ok_or_else(|| std::io::Error::other("missing test installation"))?;
    Ok(std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(root)
        .join(hirsel_config_schema::install_layout::LIBEXEC)
        .join(name))
}

pub(crate) fn run() -> std::io::Result<i32> {
    let helper = crate::installed_helper(
        &crate::toolchain::require_installation(
            &hirsel_host_tools::compiler_executable()?,
            "lsp",
            "",
        )?,
        "hirsel-lsp",
        "language server",
    )?;
    let mut command = helper.command();
    command.arg(helper.path.with_file_name("std@1").join("src"));
    if hirsel_core_ids::dev_diag::DevDiag::LspStats.is_set() {
        command.arg("--stats");
    }
    let status = command.status()?;
    drop(helper);
    Ok(status.code().unwrap_or(1))
}

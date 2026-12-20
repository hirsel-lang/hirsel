use hirsel_core_net::exec::Request;

#[derive(Clone)]
pub struct ExecBinding {
    pub request: Request,
}

impl ExecBinding {
    pub fn installed(request: Request) -> Result<Self, String> {
        if request.file == "." {
            return Err("InstalledExec `.` names the installation root, not a policy file".into());
        }
        if let Some(why) = hirsel_core_ids::launch::installed_path_problem(&request.file) {
            return Err(format!(
                "InstalledExec `{}` {why}",
                request.file.escape_default()
            ));
        }
        Ok(Self { request })
    }
}

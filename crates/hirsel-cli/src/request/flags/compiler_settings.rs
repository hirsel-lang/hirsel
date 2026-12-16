pub(in crate::request) fn accepts(assignment: &str) -> bool {
    assignment.starts_with("host.registry.check.")
        || assignment.starts_with("host.compiler.workers=")
        || assignment.starts_with("host.compiler.queue=")
}

pub(in crate::request) fn arguments(
    file: Option<&std::path::Path>,
    assignments: Vec<String>,
) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    if file.is_none() && assignments.is_empty() {
        return Ok(Vec::new());
    }
    let memory = hirsel_rt_kernel::host::envelope::HostEnvelope::observe()?
        .memory_limit
        .unwrap_or(isize::MAX as u64);
    let refs = assignments.iter().map(String::as_str).collect::<Vec<_>>();
    hirsel_compiler::GrantSettings::read(file, &refs, memory)
        .map_err(|why| format!("Compiler grant admission: {why}"))?;
    let mut args = Vec::new();
    if let Some(path) = file {
        args.push(format!(
            "--hirsel-compiler-settings={}",
            path.to_str()
                .ok_or("compiler settings path must be UTF-8")?
        ));
    }
    args.extend(
        assignments
            .into_iter()
            .map(|value| format!("--hirsel-compiler-set={value}")),
    );
    Ok(args)
}

pub(crate) fn check_program_arguments(arguments: &[String]) -> Result<(), String> {
    if arguments
        .iter()
        .take_while(|arg| arg.starts_with("--hirsel-"))
        .any(|arg| {
            arg.starts_with("--hirsel-compiler-set=")
                || arg.starts_with("--hirsel-compiler-settings=")
        })
    {
        return Err("Compiler grant settings must come from operator --settings or --set".into());
    }
    Ok(())
}

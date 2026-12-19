use hirsel_core_driver::diagnostics::DiagnosticPaths;
use hirsel_core_syntax::{
    Diagnostic, FormatAction, ParseMode, ResourceRefusal, Symbols, format_sources, format_verified,
    parse_bytes, source_inputs,
};
use hirsel_pkg::package_dir::MANIFEST;
use hirsel_pkg::package_manifest::{Manifest, Package, name};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub fn format(paths: &[(PathBuf, ParseMode)], action: FormatAction) -> io::Result<i32> {
    let diagnostic_paths = DiagnosticPaths::from_env(false)?;
    let mut packages = BTreeMap::new();
    let mut inputs = source_inputs(paths)?;
    for (path, mode) in &mut inputs {
        if *mode == ParseMode::Source {
            *mode = package_source_mode(path, &mut packages)?;
        }
    }
    let report = format_sources(inputs, action)?;
    if report.files.is_empty() {
        let paths: Vec<_> = paths
            .iter()
            .map(|(path, _)| path.display().to_string())
            .collect();
        return Err(io::Error::other(format!(
            "no .hirsel sources in {}",
            paths.join(", ")
        )));
    }
    for path in &report.differing {
        println!("{}", path.display());
    }
    let mut resource = false;
    for refusal in &report.refused {
        let bytes = std::fs::read(&refusal.path)?;
        print_format_refusal(
            &diagnostic_paths,
            &refusal.path,
            Some(&refusal.path),
            &bytes,
            &refusal.diagnostics,
            refusal.resource_refusal.as_ref(),
        );
        resource |= refusal.resource_refusal.is_some();
    }
    Ok(if resource {
        2
    } else {
        i32::from(
            !report.refused.is_empty()
                || action == FormatAction::Check && !report.differing.is_empty(),
        )
    })
}

fn package_source_mode(
    path: &Path,
    packages: &mut BTreeMap<PathBuf, Option<Package>>,
) -> io::Result<ParseMode> {
    let path = std::path::absolute(path)?;
    for dir in path.ancestors().skip(1) {
        let manifest = dir.join(MANIFEST);
        if !packages.contains_key(dir) {
            if !manifest.is_file() {
                continue;
            }
            let bytes = std::fs::read(&manifest)?;
            let package = Manifest::parse(&bytes, &manifest)
                .map_err(io::Error::other)?
                .package;
            packages.insert(dir.to_owned(), package);
        }
        let Some(package) = &packages[dir] else {
            return Ok(ParseMode::Source);
        };
        let relative = path.strip_prefix(dir).map_err(io::Error::other)?;
        let file = relative
            .iter()
            .map(|part| part.to_str())
            .collect::<Option<Vec<_>>>()
            .map(|parts| parts.join("/"));
        let foreign = file
            .and_then(|file| package.sources.get(&file))
            .is_some_and(|module| package.foreign.contains_key(module));
        return Ok(if foreign {
            ParseMode::Foreign
        } else {
            ParseMode::Source
        });
    }
    Ok(ParseMode::Source)
}

pub fn format_stdin(action: FormatAction, mode: ParseMode) -> io::Result<i32> {
    let paths = DiagnosticPaths::from_env(false)?;
    let mut bytes = Vec::new();
    io::stdin().lock().read_to_end(&mut bytes)?;
    let mut symbols = Symbols::default();
    let parsed = parse_bytes(&bytes, mode, &mut symbols);
    let Some(output) = format_verified(&parsed, mode, &mut symbols)? else {
        print_format_refusal(
            &paths,
            Path::new("<stdin>"),
            None,
            &bytes,
            &parsed.diagnostics,
            parsed.resource_refusal.as_ref(),
        );
        return Ok(if parsed.resource_refusal.is_some() {
            2
        } else {
            1
        });
    };
    if action == FormatAction::Check {
        return Ok(i32::from(output.as_bytes() != bytes));
    }
    hirsel_guard::output::stdout()
        .lock()
        .write_all(output.as_bytes())?;
    Ok(0)
}

fn print_format_refusal(
    paths: &DiagnosticPaths,
    label: &Path,
    disk_path: Option<&Path>,
    bytes: &[u8],
    diagnostics: &[Diagnostic],
    resource: Option<&ResourceRefusal>,
) {
    for diagnostic in diagnostics {
        let site = paths.render_span(label, disk_path, bytes, diagnostic.primary);
        eprintln!("{site}: {}: {}", diagnostic.rule, diagnostic.message);
    }
    if let Some(error) = resource {
        let site = paths.render_span(label, disk_path, bytes, error.site());
        eprintln!("{site}: resource: {error}");
    }
}

const SCAFFOLD_GITIGNORE: &str = "program\n.hirsel-debug/\n";

// A gated document: see docs/gated-documents.txt.
const SCAFFOLD_AGENTS_MD: &str = include_str!("scaffold/AGENTS.md");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Scaffold {
    Application,
    Library,
    Place,
}

#[path = "place_starter/mod.rs"]
pub(crate) mod place_starter;

pub(crate) fn new_package(target: &str, template: Scaffold) -> io::Result<()> {
    let (directory, package, version) = match target.split_once('/') {
        Some((host, _)) if host.contains('.') && host != "." && host != ".." => {
            if !name::scoped(target) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "invalid scoped package name `{target}`; expected HOST/NAME or HOST/TENANT/NAME"
                    ),
                ));
            }
            (target.rsplit_once('/').unwrap().1, target, "0.1.0")
        }
        _ => (target, "local/app", "1.0.0"),
    };
    let version = name::Version::parse(version).unwrap();
    let destination = Path::new(directory);
    scaffold(destination, template, package, &version)?;
    hirsel_pkg_registry::package_lock::scaffold(destination)?;
    print_scaffold_summary(directory, template);
    Ok(())
}

pub(crate) fn new_package_minimum() -> io::Result<hirsel_core_ids::hirsel_version::Core> {
    let running = hirsel_pkg::installed::running_version()?;
    Ok(running
        .new_package_minimum()
        .max(hirsel_pkg::package_content::encoding_first_reader()))
}

fn scaffold_manifest(
    name: &str,
    version: &name::Version,
    sources: impl Iterator<Item = &'static str>,
    stdout: bool,
) -> io::Result<String> {
    use std::fmt::Write;
    let minimum = new_package_minimum()?;
    let mut manifest = format!(
        "pkg_v1.Package(\n    name: \"{name}\", version: \"{version}\", min_hirsel: \"{minimum}\", charge: ChargeV1,\n    sources: [\n",
    );
    for file in sources {
        let module = file.strip_suffix(".hirsel").unwrap();
        writeln!(manifest, "        ({file:?}, {module:?}),").unwrap();
    }
    manifest.push_str("    ],\n    dependencies: [(\"std\", Toolchain(package: \"std\", major: 1, authority: []))],\n");
    if stdout {
        manifest.push_str("    program: Some(Program(grants: Some([Stdout]))),\n");
    }
    manifest.push_str("    tests: Some(Tests(sources: [(\"tests.hirsel\", \"tests\")], root_limit: Some(67108864), grants: [], runs: [])),\n)\n");
    Ok(manifest)
}

fn scaffold(
    directory: &Path,
    template: Scaffold,
    name: &str,
    version: &name::Version,
) -> io::Result<()> {
    use std::io::Write;
    let exists = match std::fs::metadata(directory) {
        Ok(meta) if meta.is_dir() => true,
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "{} already exists and is not a directory",
                    directory.display()
                ),
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(error),
    };
    let mount = crate::host::wsl_storage::destination(directory);
    check_place_mount(directory, template, mount)?;
    let place = (template == Scaffold::Place)
        .then(|| place_starter::Starter::new(name, version))
        .transpose()?;
    let mount = if exists {
        mount
    } else {
        std::fs::create_dir_all(directory)?;
        let opened = crate::host::wsl_storage::destination(directory);
        check_place_mount(directory, template, opened)?;
        opened.or(mount)
    };
    if let Some(kind) = mount {
        eprintln!(
            "warning: {} is on a Windows-backed WSL mount ({kind}). Use ~/src on the distro filesystem for Hirsel projects.",
            directory.display()
        );
    }
    let library = template == Scaffold::Library;
    let main = if library {
        "pub fn main() -> Result[(), Exit] {\n    if lib.answer() == 42 {\n        Ok(())\n    } else {\n        Error(Exit(status: 1))\n    }\n}\n"
    } else {
        r#"pub fn main(out: Stdout) -> Result[(), WriteError] waits {
    stdout.write(out, "Hello, Hirsel!\n")
}

pub fn twice(n: u64) -> u64 {
    n + n
}
"#
    };
    let lib = "pub fn answer() -> u64 {\n    42\n}\n";
    let test = if library {
        "@test\nfn test_answer() -> Result[(), ()] {\n    assert(lib.answer() == 42)\n    Ok(())\n}\n"
    } else {
        "@test\nfn test_twice() -> Result[(), ()] {\n    assert(main.twice(21) == 42)\n    Ok(())\n}\n"
    };
    let sources = ["main.hirsel"]
        .into_iter()
        .chain(library.then_some("lib.hirsel"));
    let manifest = scaffold_manifest(name, version, sources, template == Scaffold::Application)?;
    let basic: Vec<(&str, &str)> = [
        (hirsel_pkg::package_dir::MANIFEST, manifest.as_str()),
        ("main.hirsel", main),
        ("tests.hirsel", test),
    ]
    .into_iter()
    .chain(library.then_some(("lib.hirsel", lib)))
    .collect();
    let required = match &place {
        Some(starter) => starter.files(),
        None => basic,
    };
    for name in required
        .iter()
        .map(|(name, _)| *name)
        .chain(place.as_ref().map(|_| place_starter::ISSUER_KEY))
    {
        if directory.join(name).exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!(
                    "refusing to overwrite existing `{name}` in {}",
                    directory.display()
                ),
            ));
        }
    }
    if let Some(starter) = &place {
        std::fs::create_dir_all(directory.join("web/dist"))?;
        starter.write_key(directory)?;
    }
    for (name, source) in required {
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))?
            .write_all(source.as_bytes())?;
    }
    for (name, content) in [
        (
            ".gitignore",
            if template == Scaffold::Place {
                place_starter::GITIGNORE
            } else {
                SCAFFOLD_GITIGNORE
            },
        ),
        ("AGENTS.md", SCAFFOLD_AGENTS_MD),
    ] {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join(name))
        {
            Ok(mut file) => file.write_all(content.as_bytes())?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn check_place_mount(directory: &Path, template: Scaffold, mount: Option<&str>) -> io::Result<()> {
    if template == Scaffold::Place
        && let Some(kind) = mount
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!(
                "Cannot create a Place at {} on a Windows-backed WSL mount ({kind}). Create it under ~/src on the distro filesystem.",
                directory.display()
            ),
        ));
    }
    Ok(())
}

fn print_scaffold_summary(directory: &str, template: Scaffold) {
    println!(
        "Created {} at {directory}",
        match template {
            Scaffold::Library => "library with example main",
            Scaffold::Application => "application",
            Scaffold::Place => "Runner Place",
        }
    );
    println!("\nNext steps:");
    if directory != "." && directory != "./" {
        println!("  cd {directory}");
    }
    if template == Scaffold::Place {
        println!("  hirsel dev");
        println!("  Open the sign-in link printed by dev.");
    } else {
        println!("  hirsel check");
        println!("  hirsel run");
        println!("  hirsel test");
    }
}

pub(crate) fn run_explain(
    topic: Option<&str>,
    shape: Option<&str>,
    list: bool,
    json: bool,
) -> Result<i32, Box<dyn std::error::Error>> {
    use std::process::Stdio;

    #[cfg(test)]
    let (keep, mut command) = {
        let mut path =
            PathBuf::from(std::env::var_os("HIRSEL_EXPLAIN_HELPER").expect("the explain helper"));
        if path.is_dir() {
            path = path.join("explain");
        }
        (None::<std::fs::File>, std::process::Command::new(path))
    };
    #[cfg(not(test))]
    let (keep, mut command) = {
        let helper = crate::installed_helper(
            &crate::toolchain::require_installation(
                &hirsel_host_tools::compiler_executable()?,
                "explain",
                "",
            )?,
            "explain",
            "explain helper",
        )?;
        let command = helper.command();
        (helper.file, command)
    };

    let version = hirsel_pkg::installed::running_version()?;
    let git_ref = if version.is_local() {
        "main".to_owned()
    } else {
        format!("v{version}")
    };
    let flag = |set: bool| if set { "1" } else { "0" };
    command
        .args([
            git_ref.as_str(),
            flag(list),
            flag(json),
            flag(topic.is_some()),
            topic.unwrap_or(""),
            flag(shape.is_some()),
            shape.unwrap_or(""),
        ])
        .stdin(Stdio::null());
    let output = command.output()?;
    drop(keep);
    match output.status.code() {
        Some(code @ (0 | 2)) => {
            if !output.stdout.is_empty() {
                hirsel_guard::output::stdout()
                    .lock()
                    .write_all(&output.stdout)?;
            }
            if !output.stderr.is_empty() {
                io::stderr().write_all(&output.stderr)?;
            }
            Ok(code)
        }
        _ => Err(format!(
            "explain helper failed ({})",
            hirsel_launch::outcome_text(output.status)
        )
        .into()),
    }
}

#[cfg(test)]
#[path = "cli_dx_tests.rs"]
mod cli_dx_tests;

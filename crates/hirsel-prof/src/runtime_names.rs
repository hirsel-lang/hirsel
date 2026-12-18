use std::sync::LazyLock;

// The runtime archive's manifest owns the list. Use its own crate and its
// first-party normal dependencies, including target-specific dependencies.
const RUNTIME_MANIFEST: &str = include_str!("../../hirsel-core-rt/Cargo.toml");
static RUNTIME_CRATES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut section = "";
    let mut crates = Vec::new();
    for line in RUNTIME_MANIFEST.lines().map(str::trim) {
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|line| line.strip_suffix(']'))
        {
            section = header;
            continue;
        }
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        let package = if section == "package" && key == "name" {
            value.trim_matches('"')
        } else if (section == "dependencies"
            || section.starts_with("target.") && section.ends_with(".dependencies"))
            && let Some(path) = value.split_once("path = \"../").map(|(_, path)| path)
            && let Some((name, _)) = path.split_once('"')
        {
            name
        } else {
            continue;
        };
        crates.push(package.replace('-', "_"));
    }
    crates.sort_unstable();
    crates.dedup();
    crates
});

pub(crate) fn is_runtime(raw: &str) -> bool {
    use std::borrow::Cow;

    let name = addr2line::demangle_auto(Cow::Borrowed(raw), None);
    if !name.contains("::") {
        // Unmangled exported ABI entry points live in the runtime.
        return name.starts_with("hirsel_") || crate::image::fiber_boundary(&name);
    }
    // Rust can place a monomorphized runtime instantiation in std or alloc.
    name.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | ':'))
        .any(|path| {
            path.trim_start_matches(':')
                .split_once("::")
                .is_some_and(|(owner, _)| {
                    RUNTIME_CRATES
                        .binary_search_by(|name| name.as_str().cmp(owner))
                        .is_ok()
                })
        })
}

pub(crate) fn is_runtime_source(file: &str) -> bool {
    file.strip_prefix("crates/")
        .or_else(|| file.rsplit_once("/crates/").map(|(_, tail)| tail))
        .and_then(|tail| tail.split_once('/'))
        .is_some_and(|(package, _)| {
            let name = package.replace('-', "_");
            RUNTIME_CRATES.binary_search(&name).is_ok()
        })
}

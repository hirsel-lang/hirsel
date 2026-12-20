use hirsel_config_schema::pkg_v1 as cfg;
pub mod grants;
pub const MANIFEST: &str = "hirsel.hcfg";

pub(crate) fn module_path(module: &str) -> Option<Vec<String>> {
    const KEYWORDS: [&str; 27] = [
        "fn", "let", "mut", "match", "if", "else", "loop", "while", "for", "in", "break",
        "continue", "return", "take", "copy", "view", "type", "resource", "scoped", "region",
        "pub", "opaque", "const", "where", "true", "false", "bytes",
    ];
    let identifier = |name: &str| {
        let mut bytes = name.bytes();
        bytes
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
            && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_')
            && !KEYWORDS.contains(&name)
    };
    let names: Vec<_> = module.split('.').collect();
    names
        .iter()
        .all(|name| identifier(name))
        .then(|| names.into_iter().map(str::to_owned).collect())
}

pub(crate) fn path_rule(path: &str, suffix: &str) -> Result<(), String> {
    if path.len() > 1024 {
        return Err("path over 1024 bytes".into());
    }
    for component in path.split('/') {
        if component.len() > 255 {
            return Err("component over 255 bytes".into());
        }
        let mut bytes = component.bytes();
        let first = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        if !bytes.next().is_some_and(first) || !bytes.all(|b| first(b) || b".-".contains(&b)) {
            return Err(format!("bad component {component:?}"));
        }
    }
    if !path.ends_with(suffix) {
        return Err(format!("does not end in {suffix}"));
    }
    Ok(())
}

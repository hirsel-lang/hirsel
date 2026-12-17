//! Separate source-only remote and native embedded Swift packages.
use crate::Error;
use hirsel_core_layout::AppleRecord;
use std::path::PathBuf;

mod codec;
mod compute;
mod entries;
mod package;
pub(super) mod remote;

pub use compute::{ComputeSlice, publish_compute};
pub use package::{Package, generate};

pub struct Slice {
    pub apple: &'static AppleRecord,
    pub archive: PathBuf,
    pub manifest: Vec<u8>,
    pub digest: [u8; 32],
    pub anchor: String,
}

fn upper_camel(value: &str) -> String {
    value
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| format!("{}{}", part[..1].to_ascii_uppercase(), &part[1..]))
        .collect()
}

/// Injective member spelling of a source name; `h_` names are hex escapes.
fn export_identifier(source: &str) -> String {
    let verbatim = !matches!(
        source,
        "" | "_" | "Self" | "self" | "super" | "Type" | "Protocol"
    ) && !source.as_bytes()[0].is_ascii_digit()
        && source
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_');
    format!("`{}`", crate::stubs::export_ident(source, verbatim))
}

/// The Swift compile-time condition selecting a slice's platform.
fn slice_condition(apple: &AppleRecord) -> String {
    let os = apple.swiftpm_platform;
    let variant = match (apple.family, apple.llvm_environment) {
        ("ios", "simulator") => " && targetEnvironment(simulator)",
        ("ios", _) => " && !targetEnvironment(simulator)",
        _ => "",
    };
    format!("os({os}){variant}")
}

fn identifier(value: &str) -> String {
    let mut name = String::new();
    for (index, c) in value.char_indices() {
        if c.is_ascii_alphabetic() || (index != 0 && c.is_ascii_digit()) {
            name.push(c);
        } else if c == '_' && !value.starts_with("__hirsel") && !value[index..].starts_with("_u") {
            name.push('_');
        } else {
            use std::fmt::Write;
            write!(name, "_u{:x}_", u32::from(c)).unwrap();
        }
    }
    if name.is_empty() || name == "_" {
        name.push_str("hirsel");
    }
    format!("`{name}`")
}

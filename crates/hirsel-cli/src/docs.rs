use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) mod commands;
pub(crate) use commands as cli;
pub(crate) mod library;
pub(crate) mod overlay;
pub(crate) mod produce;
pub(crate) mod store;

#[cfg(test)]
mod tests;

pub const DOCS_CORPUS_SCHEMA: u8 = 1;
pub const ZSTD_LEVEL: i32 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DocKind {
    Guide,
    Spec,
    Rule,
    Config,
    Module,
    Symbol,
}

impl DocKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Guide => "guide",
            Self::Spec => "spec",
            Self::Rule => "rule",
            Self::Config => "config",
            Self::Module => "module",
            Self::Symbol => "symbol",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DocHeading {
    pub anchor: String,
    pub title: String,
    pub level: u8,
    /// 1-based inclusive starting line in the document text.
    pub start_line: usize,
    /// 1-based inclusive ending line of the section headed by this heading.
    pub end_line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct IndexRecord {
    pub id: String,
    pub section: String,
    pub kind: DocKind,
    pub title: String,
    pub summary: String,
    pub source_path: String,
    pub dump_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<DocHeading>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keywords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DocsIndex {
    pub schema: u8,
    pub release: String,
    pub commit: String,
    pub records: Vec<IndexRecord>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) libraries: BTreeMap<String, library::PackageFacts>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DocDocument {
    pub id: String,
    pub title: String,
    pub kind: DocKind,
    pub source_path: String,
    pub dump_path: String,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<DocHeading>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DocsSectionData {
    pub schema: u8,
    pub section: String,
    pub documents: Vec<DocDocument>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) interfaces: BTreeMap<String, serde_json::Value>,
}

fn worker(input: Vec<u8>) -> Vec<u8> {
    type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;
    static PROGRAM: std::sync::LazyLock<Box<Program>> = std::sync::LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.docs-library.v1",
                include_bytes!(concat!("../docs-library.", "ir")),
                include_bytes!(concat!("../docs-library.", "digest")),
            )
            .expect("sealed docs library"),
        )
    });
    PROGRAM(input).expect("docs library projection")
}

fn project<T: serde::de::DeserializeOwned>(input: impl Serialize) -> T {
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    read_fixed(&worker(encode_fixed(&input).expect("docs input"))).expect("docs reply")
}

pub(crate) fn parse_headings(markdown: &str) -> Vec<DocHeading> {
    project((4u8, markdown.lines().collect::<Vec<_>>()))
}

pub(crate) fn extract_anchor_text<'a>(
    markdown: &str,
    headings: &'a [DocHeading],
    anchor: &str,
) -> Option<(&'a DocHeading, String)> {
    let sections = headings
        .iter()
        .map(|h| (&h.anchor, h.start_line, h.end_line))
        .collect::<Vec<_>>();
    let reply: Option<(usize, String)> =
        project((5u8, anchor, sections, markdown.lines().collect::<Vec<_>>()));
    let (index, text) = reply?;
    Some((headings.get(index)?, text))
}

pub(crate) fn summarize_markdown(markdown: &str, fallback: &str) -> String {
    project((6u8, fallback, markdown.lines().collect::<Vec<_>>()))
}

pub(crate) fn extract_keywords(parts: &[&str], limit: usize) -> Vec<String> {
    project((7u8, limit, parts))
}

pub(crate) fn loopback_origin(raw: &str) -> Option<String> {
    project((16u8, raw))
}

pub(crate) fn discovery_status(status: u16, body: &[u8]) -> (u8, String) {
    project((17u8, u64::from(status), body))
}

pub(crate) fn truncate_chars(text: &str, max: usize) -> String {
    project((8u8, max, text))
}

pub(crate) fn valid_dump_path(path: &str) -> bool {
    project((9u8, path))
}

fn allowlisted_guides() -> Vec<(String, String, String, String)> {
    project(10u8)
}

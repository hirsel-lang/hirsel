use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub(crate) mod cli;
pub(crate) mod overlay;
pub(crate) mod produce;
pub(crate) mod store;

#[cfg(test)]
mod tests;

pub const DOCS_CORPUS_SCHEMA: u8 = 1;
pub const ZSTD_LEVEL: i32 = 9;

/// Allowlisted top-level guides and specifications packed into `sections/guides.zst`.
/// Tuple: `(stable_id, title, repo_relative_path, dump_relative_path)`.
pub const ALLOWLISTED_GUIDES: &[(&str, &str, &str, &str)] = &[
    (
        "guide/primer",
        "Hirsel Primer",
        "docs/PRIMER.md",
        "guides/primer.md",
    ),
    (
        "guide/first-day",
        "First Day with Hirsel",
        "docs/FIRST-DAY.md",
        "guides/first-day.md",
    ),
    (
        "guide/cookbook",
        "Hirsel Cookbook",
        "docs/COOKBOOK.md",
        "guides/cookbook.md",
    ),
    ("guide/why", "Why Hirsel", "docs/WHY.md", "guides/why.md"),
    (
        "guide/with-agents",
        "Build With Your Coding Agent",
        "docs/WITH-AGENTS.md",
        "guides/with-agents.md",
    ),
    (
        "guide/places",
        "Hirsel Places",
        "docs/PLACES.md",
        "guides/places.md",
    ),
    (
        "guide/place-store",
        "Place Store",
        "docs/place-store.md",
        "guides/place-store.md",
    ),
    (
        "guide/fleet-and-scaling",
        "Fleet and scaling",
        "docs/fleet-and-scaling.md",
        "guides/fleet-and-scaling.md",
    ),
    (
        "guide/testing-and-simulation",
        "Testing and simulation",
        "docs/testing-and-simulation.md",
        "guides/testing-and-simulation.md",
    ),
    (
        "guide/packages",
        "Packages and registry",
        "docs/packages.md",
        "guides/packages.md",
    ),
    (
        "guide/foreign",
        "Foreign code and ecosystem layers",
        "docs/foreign.md",
        "guides/foreign.md",
    ),
    (
        "guide/status",
        "Pre-1.0 status",
        "docs/STATUS.md",
        "guides/status.md",
    ),
    (
        "guide/deploy",
        "Deploying Hirsel",
        "docs/DEPLOY.md",
        "guides/deploy.md",
    ),
    ("guide/faq", "Hirsel FAQ", "docs/FAQ.md", "guides/faq.md"),
    (
        "guide/building",
        "Building and Running",
        "docs/building.md",
        "guides/building.md",
    ),
    (
        "guide/examples",
        "Examples",
        "docs/examples.md",
        "guides/examples.md",
    ),
    (
        "guide/coverage",
        "Coverage",
        "docs/coverage.md",
        "guides/coverage.md",
    ),
    (
        "guide/debug-bundle",
        "Debug Bundles",
        "docs/debug-bundle.md",
        "guides/debug-bundle.md",
    ),
    (
        "guide/recording",
        "Recordings and Replay",
        "docs/recording.md",
        "guides/recording.md",
    ),
    (
        "guide/launch-settings",
        "Launch Settings",
        "docs/launch-settings.md",
        "guides/launch-settings.md",
    ),
    (
        "guide/operator-settings",
        "Operator Settings",
        "docs/operator-settings.md",
        "guides/operator-settings.md",
    ),
    (
        "guide/index",
        "Documentation Index",
        "docs/index.md",
        "guides/index.md",
    ),
    (
        "guide/readme",
        "Hirsel README",
        "README.md",
        "guides/readme.md",
    ),
    (
        "guide/std-api",
        "Standard Library API",
        "core/std/API.md",
        "guides/std-api.md",
    ),
    (
        "guide/capabilities",
        "Core and standard library capabilities",
        "core/std/CAPABILITIES.md",
        "guides/capabilities.md",
    ),
    (
        "guide/store-spec",
        "Store Specification",
        "core/programs/store/STORE-SPEC.md",
        "guides/store-spec.md",
    ),
    (
        "guide/runner-spec",
        "Runner Specification",
        "core/programs/runner/RUNNER-SPEC.md",
        "guides/runner-spec.md",
    ),
];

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

pub(crate) fn heading_slug(text: &str) -> String {
    let mut slug = String::new();
    let mut pending_dash = false;
    for ch in text.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            pending_dash = false;
            slug.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '-' | '_' | '/' | '.') {
            pending_dash = true;
        }
    }
    slug
}

pub(crate) fn parse_headings(markdown: &str) -> Vec<DocHeading> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut raw: Vec<(u8, String, usize)> = Vec::new();
    let mut fence: Option<char> = None;

    for (idx, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if let Some(ch) = fence {
            if trimmed.starts_with(ch) && trimmed.chars().take_while(|&c| c == ch).count() >= 3 {
                fence = None;
            }
            continue;
        }
        if trimmed.starts_with("```") {
            fence = Some('`');
            continue;
        }
        if trimmed.starts_with("~~~") {
            fence = Some('~');
            continue;
        }
        let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
        if (1..=4).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let title = trimmed[hashes + 1..].trim().trim_end_matches('#').trim();
            if !title.is_empty() {
                raw.push((hashes as u8, title.to_owned(), idx + 1));
            }
        }
    }

    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let total_lines = lines.len().max(1);
    let mut headings = Vec::with_capacity(raw.len());

    for (i, (level, title, start_line)) in raw.iter().enumerate() {
        let base = heading_slug(title);
        if base.is_empty() {
            continue;
        }
        let seen = counts.entry(base.clone()).or_insert(0);
        let anchor = if *seen == 0 {
            base
        } else {
            format!("{base}-{seen}")
        };
        *seen += 1;

        let end_line = raw[i + 1..]
            .iter()
            .find(|(next_level, _, _)| next_level <= level)
            .map_or(total_lines, |(_, _, next_start)| {
                next_start.saturating_sub(1)
            });

        headings.push(DocHeading {
            anchor,
            title: title.clone(),
            level: *level,
            start_line: *start_line,
            end_line: end_line.max(*start_line),
        });
    }

    headings
}

pub(crate) fn extract_anchor_text<'a>(
    markdown: &str,
    headings: &'a [DocHeading],
    anchor: &str,
) -> Option<(&'a DocHeading, String)> {
    let heading = headings.iter().find(|h| h.anchor == anchor)?;
    let lines: Vec<&str> = markdown.lines().collect();
    if lines.is_empty() || heading.start_line == 0 || heading.start_line > lines.len() {
        return None;
    }
    let start = heading.start_line - 1;
    let end = heading.end_line.min(lines.len());
    let mut text = lines[start..end].join("\n");
    text.push('\n');
    Some((heading, text))
}

pub(crate) fn summarize_markdown(markdown: &str, fallback: &str) -> String {
    let mut in_fence = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence
            || trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with('|')
            || trimmed.starts_with("<!--")
        {
            continue;
        }
        return truncate_chars(trimmed, 220);
    }
    truncate_chars(fallback, 220)
}

pub(crate) fn extract_keywords(parts: &[&str], limit: usize) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::new();
    for part in parts {
        for token in part.split(|c: char| !c.is_ascii_alphanumeric() && c != '_' && c != '-') {
            let lower = token.to_ascii_lowercase();
            if lower.len() >= 2 && lower.len() <= 48 && seen.insert(lower.clone()) {
                out.push(lower);
                if out.len() >= limit {
                    return out;
                }
            }
        }
    }
    out
}

pub(crate) fn truncate_chars(text: &str, max: usize) -> String {
    let mut iter = text.chars();
    let taken: String = iter.by_ref().take(max).collect();
    if iter.next().is_some() {
        format!("{taken}...")
    } else {
        taken
    }
}

pub(crate) fn valid_dump_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 200
        && !path.starts_with('/')
        && !path.ends_with('/')
        && !path.contains('\\')
        && path.split('/').all(|segment| {
            !segment.is_empty()
                && segment != "."
                && segment != ".."
                && segment
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'@'))
        })
}

pub(crate) mod library {
    use super::overlay::{DependencyOverlay, DocOrigin, load_overlay};
    use super::{
        BTreeMap, Deserialize, DocKind, DocsIndex, IndexRecord, Serialize, store::DocsError,
    };
    use hirsel_core_driver::reachability::authority::card::{Card, Export};
    use hirsel_pkg::grant::GRANT_NAMES;
    use std::path::Path;

    #[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
    pub(crate) struct PackageFacts {
        pub version: String,
        pub exports: BTreeMap<String, Authority>,
        pub dependencies: Vec<String>,
    }

    #[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
    pub(crate) struct Authority {
        pub verdict: Verdict,
        pub kinds: Vec<String>,
    }

    #[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
    #[repr(u8)]
    #[serde(rename_all = "snake_case")]
    pub(crate) enum Verdict {
        Pure = 0,
        Kinds = 1,
        Conditional = 2,
        Unknown = 3,
    }

    static PURE: Authority = Authority {
        verdict: Verdict::Pure,
        kinds: Vec::new(),
    };
    static UNKNOWN: Authority = Authority::UNKNOWN;

    fn worker(input: Vec<u8>) -> Vec<u8> {
        let ir = include_bytes!(concat!("../../docs-library.", "ir"));
        let digest = include_bytes!(concat!("../../docs-library.", "digest"));
        hirsel_core_eval::validate::run_program("hirsel.docs-library.v1", ir, digest, input)
            .expect("sealed docs-library worker")
    }

    fn put_s(o: &mut Vec<u8>, s: &str) {
        o.extend((s.len() as u64).to_le_bytes());
        o.extend(s.as_bytes());
    }
    fn put_ss(o: &mut Vec<u8>, items: &[impl AsRef<str>]) {
        o.extend((items.len() as u64).to_le_bytes());
        items.iter().for_each(|s| put_s(o, s.as_ref()));
    }
    fn get_u64(b: &[u8], at: &mut usize) -> u64 {
        *at += 8;
        u64::from_le_bytes(b[*at - 8..*at].try_into().expect("u64"))
    }
    fn get_s(b: &[u8], at: &mut usize) -> String {
        let n = get_u64(b, at) as usize;
        *at += n;
        std::str::from_utf8(&b[*at - n..*at]).expect("utf8").into()
    }
    fn auth_of(r: &[u8]) -> Authority {
        use Verdict::*;
        let (verdict, mut at) = ([Pure, Kinds, Conditional, Unknown][usize::from(r[0])], 1);
        let kinds = (0..get_u64(r, &mut at))
            .map(|_| get_s(r, &mut at))
            .collect();
        assert_eq!(at, r.len());
        Authority { verdict, kinds }
    }

    impl Authority {
        pub(crate) const UNKNOWN: Self = Self {
            verdict: Verdict::Unknown,
            kinds: Vec::new(),
        };

        pub(crate) fn from_export(export: &Export) -> Self {
            let mut i = vec![0, u8::from(export.reached.unresolved.is_some())];
            i.extend(u64::from(export.reached.kinds).to_le_bytes());
            i.extend(u64::from(export.carried.takes | export.carried.returns).to_le_bytes());
            put_ss(&mut i, &GRANT_NAMES);
            auth_of(&worker(i))
        }

        pub(crate) fn combine<'a>(authorities: impl Iterator<Item = &'a Self>) -> Self {
            let items: Vec<_> = authorities.collect();
            let mut i = vec![1];
            put_ss(&mut i, &GRANT_NAMES);
            i.extend((items.len() as u64).to_le_bytes());
            for a in items {
                i.push(a.verdict as u8);
                put_ss(&mut i, &a.kinds);
            }
            auth_of(&worker(i))
        }

        pub(crate) fn label(&self) -> String {
            let mut i = vec![2, self.verdict as u8];
            put_ss(&mut i, &self.kinds);
            let (r, mut at) = (worker(i), 0);
            let s = get_s(&r, &mut at);
            assert_eq!(at, r.len());
            s
        }
    }

    impl PackageFacts {
        pub(crate) fn checked(
            version: String,
            card: Option<&Card>,
            dependencies: Vec<String>,
        ) -> Self {
            let exports = card
                .into_iter()
                .flat_map(|c| &c.exports)
                .map(|(n, e)| (n.clone(), Authority::from_export(e)))
                .collect();
            Self {
                version,
                exports,
                dependencies,
            }
        }
    }

    pub(crate) struct LocalLibraries {
        pub index: Option<DocsIndex>,
        pub overlay: DependencyOverlay,
        pub sidecar_error: Option<DocsError>,
    }

    impl LocalLibraries {
        pub(crate) fn load(index: Result<DocsIndex, DocsError>, cwd: &Path) -> Self {
            let (index, sidecar_error) =
                index.map_or_else(|e| (None, Some(e)), |i| (Some(i), None));
            Self {
                index,
                sidecar_error,
                overlay: load_overlay(cwd, None),
            }
        }

        pub(crate) fn modules(&self) -> Vec<LocalModule<'_>> {
            let (mut mods, mut syms) = (Vec::new(), Vec::new());
            let builtin = self
                .index
                .iter()
                .flat_map(|i| &i.records)
                .filter_map(|r| Some((r, r.package.as_deref()?, None)));
            let locked = self.overlay.items.iter().filter_map(|i| match &i.origin {
                DocOrigin::Dependency { alias, package, .. } => {
                    Some((&i.record, package.as_str(), Some(alias.as_str())))
                }
                _ => None,
            });
            for row in builtin.chain(locked) {
                if row.0.kind == DocKind::Module {
                    mods.push(row);
                } else if row.0.kind == DocKind::Symbol {
                    syms.push(row);
                }
            }
            let mut inp = vec![3];
            for (rows, with_title) in [(&mods, true), (&syms, false)] {
                inp.extend((rows.len() as u64).to_le_bytes());
                for (i, (r, id, alias)) in rows.iter().enumerate() {
                    inp.extend((i as u64).to_le_bytes());
                    put_s(&mut inp, &r.id);
                    if with_title {
                        put_s(&mut inp, &r.title);
                    }
                    put_s(&mut inp, id);
                    inp.push(u8::from(alias.is_some()));
                    alias.iter().for_each(|a| put_s(&mut inp, a));
                }
            }
            let (r, mut at) = (worker(inp), 0);
            let out = (0..get_u64(&r, &mut at))
                .map(|_| {
                    let (record, identity, alias) = mods[get_u64(&r, &mut at) as usize];
                    let name = &record.title[get_u64(&r, &mut at) as usize..];
                    let use_hint = get_s(&r, &mut at);
                    let origin = if r[at] == 1 { "locked" } else { "builtin" };
                    at += 1;
                    let symbols = (0..get_u64(&r, &mut at))
                        .map(|_| syms[get_u64(&r, &mut at) as usize].0)
                        .collect();
                    let package = self.index.as_ref().and_then(|i| i.libraries.get(identity));
                    LocalModule {
                        record,
                        identity,
                        alias,
                        name,
                        package,
                        symbols,
                        use_hint,
                        origin,
                    }
                })
                .collect();
            assert_eq!(at, r.len());
            out
        }
    }

    pub(crate) struct LocalModule<'a> {
        pub record: &'a IndexRecord,
        pub identity: &'a str,
        pub alias: Option<&'a str>,
        pub name: &'a str,
        pub package: Option<&'a PackageFacts>,
        pub symbols: Vec<&'a IndexRecord>,
        use_hint: String,
        origin: &'static str,
    }

    impl LocalModule<'_> {
        pub(crate) fn authority(&self) -> Authority {
            self.package.map_or(Authority::UNKNOWN, |_| {
                Authority::combine(self.symbols.iter().map(|s| self.symbol_authority(s)))
            })
        }
        pub(crate) fn symbol_authority(&self, symbol: &IndexRecord) -> &Authority {
            self.package.map_or(&UNKNOWN, |p| {
                symbol
                    .title
                    .strip_prefix(self.identity)
                    .and_then(|t| t.strip_prefix('/'))
                    .and_then(|n| p.exports.get(n))
                    .unwrap_or(&PURE)
            })
        }
        pub(crate) fn use_hint(&self) -> String {
            self.use_hint.clone()
        }
        pub(crate) fn origin(&self) -> &'static str {
            self.origin
        }
    }
}

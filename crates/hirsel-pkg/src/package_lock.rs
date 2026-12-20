use crate::origin::Origin;
use crate::package_content::{Id, Root};
use crate::package_manifest::name::Version;
use hirsel_config_schema::{Config, Limits, pkg_v1 as cfg};

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::Path;

pub const NAME: &str = "hirsel.lock";
pub const FROZEN_FLAG: &str = "--frozen";

pub const LEGACY_TOML_REFUSAL: &str =
    "hirsel.lock uses the retired TOML format. Delete hirsel.lock and run `hirsel lock`.";

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum LockSource {
    Via(Id),
    Registry(Origin),
    Store,
    Archive(String),
    Url(String),
    Git {
        url: String,
        rev: String,
        dir: Option<String>,
    },
}

impl fmt::Display for LockSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Via(id) => write!(f, "via:{id}"),
            Self::Registry(origin) => write!(f, "registry:{origin}"),
            Self::Store => f.write_str("store"),
            Self::Archive(path) => write!(f, "archive:{path}"),
            Self::Url(url) => write!(f, "url:{url}"),
            Self::Git { url, rev, dir } => match dir {
                Some(dir) => write!(f, "git:{url}#{rev}/{dir}"),
                None => write!(f, "git:{url}#{rev}"),
            },
        }
    }
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TestedOverride {
    pub edge: Id,
    pub root: Root,
}

impl fmt::Display for TestedOverride {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.edge, self.root)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RowKind {
    Toolchain,
    Member {
        version: Version,
        dir: String,
        exact_root: Option<Root>,
    },
    Published {
        version: Version,
        root: Root,
        source: LockSource,
        tested: Vec<TestedOverride>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Row {
    pub kind: RowKind,
    pub edges: BTreeSet<Id>,
}

impl Row {
    pub fn root(&self) -> Option<Root> {
        match self.kind {
            RowKind::Toolchain => None,
            RowKind::Member { exact_root, .. } => exact_root,
            RowKind::Published { root, .. } => Some(root),
        }
    }

    pub fn source_display(&self) -> String {
        match &self.kind {
            RowKind::Toolchain => "toolchain".into(),
            RowKind::Member { dir, .. } => format!("member:{dir}"),
            RowKind::Published { source, .. } => source.to_string(),
        }
    }
}

pub type Rows = BTreeMap<Id, Row>;

pub fn is_legacy_toml(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return false;
    };
    let mut saw_toml_comment = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            saw_toml_comment = true;
            continue;
        }
        if trimmed == "[[package]]" || trimmed == "[packages]" {
            return true;
        }
        if let Some(rest) = trimmed.strip_prefix("version")
            && let Some(rhs) = rest.trim_start().strip_prefix('=')
            && !rhs.trim().is_empty()
            && rhs.trim().bytes().all(|b| b.is_ascii_digit())
        {
            return true;
        }
        return saw_toml_comment && trimmed.contains(" = ");
    }
    false
}

fn parse_id(text: &str) -> Result<Id, String> {
    let (name, major) = text
        .split_once('@')
        .ok_or_else(|| format!("invalid package identity {text:?}"))?;
    let major = major
        .parse()
        .map_err(|_| format!("invalid major version in {text:?}"))?;
    Ok(Id {
        name: name.to_owned(),
        major,
    })
}

fn parse_version(id: &Id, text: &str) -> Result<Version, String> {
    Version::parse(text).ok_or_else(|| format!("{id}: invalid version {text:?}"))
}

fn parse_root(id: &Id, text: &str) -> Result<Root, String> {
    Root::parse(text).ok_or_else(|| format!("{id}: invalid root {text:?}"))
}

fn parse_source(id: &Id, source: cfg::LockSource) -> Result<LockSource, String> {
    match source {
        cfg::LockSource::Via(binder) => Ok(LockSource::Via(parse_id(&binder)?)),
        cfg::LockSource::Registry(origin) => Ok(LockSource::Registry(
            Origin::parse(&origin).map_err(|e| format!("{id}: invalid registry origin: {e}"))?,
        )),
        cfg::LockSource::Store => Ok(LockSource::Store),
        cfg::LockSource::Archive(path) => Ok(LockSource::Archive(path)),
        cfg::LockSource::Url(url) => Ok(LockSource::Url(url)),
        cfg::LockSource::Git { url, rev, dir } => Ok(LockSource::Git { url, rev, dir }),
    }
}

pub fn parse_rows(bytes: &[u8]) -> Result<Rows, String> {
    if is_legacy_toml(bytes) {
        return Err(LEGACY_TOML_REFUSAL.to_owned());
    }
    let lock = cfg::Lock::read(bytes, Limits::default())
        .map_err(|report| report.render(Some(Path::new(NAME)), bytes))?;
    let mut rows = BTreeMap::new();
    for (id_text, row) in lock.packages {
        let id = parse_id(&id_text)?;
        let edges = row
            .edges
            .iter()
            .map(|edge| parse_id(edge))
            .collect::<Result<_, _>>()?;
        let kind = match row.kind {
            cfg::LockRowKind::Toolchain => RowKind::Toolchain,
            cfg::LockRowKind::Member {
                version,
                dir,
                exact_root,
            } => RowKind::Member {
                version: parse_version(&id, &version)?,
                dir,
                exact_root: exact_root
                    .as_deref()
                    .map(|root| parse_root(&id, root))
                    .transpose()?,
            },
            cfg::LockRowKind::Published {
                version,
                root,
                source,
                tested,
            } => {
                let mut tested = tested
                    .unwrap_or_default()
                    .into_iter()
                    .map(|item| {
                        Ok(TestedOverride {
                            edge: parse_id(&item.edge)?,
                            root: parse_root(&id, &item.root)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                tested.sort_unstable_by(|a, b| a.edge.cmp(&b.edge));
                RowKind::Published {
                    version: parse_version(&id, &version)?,
                    root: parse_root(&id, &root)?,
                    source: parse_source(&id, source)?,
                    tested,
                }
            }
        };
        rows.insert(id, Row { kind, edges });
    }
    Ok(rows)
}

pub fn pinned_roots(bytes: &[u8]) -> Result<Vec<(Id, Root, String)>, String> {
    Ok(parse_rows(bytes)?
        .into_iter()
        .filter_map(|(id, row)| {
            let source = row.source_display();
            Some((id, row.root()?, source))
        })
        .collect())
}

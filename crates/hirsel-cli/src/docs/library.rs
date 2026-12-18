use super::overlay::{DependencyOverlay, DocOrigin, load_overlay};
use super::{
    BTreeMap, Deserialize, DocKind, DocsIndex, IndexRecord, Serialize, store::DocsError, worker,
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
    let mut at = 1;
    let kinds = (0..get_u64(r, &mut at))
        .map(|_| get_s(r, &mut at))
        .collect();
    assert_eq!(at, r.len());
    Authority::from_parts(r[0], kinds)
}

impl Authority {
    pub(crate) const UNKNOWN: Self = Self {
        verdict: Verdict::Unknown,
        kinds: Vec::new(),
    };

    pub(crate) fn from_parts(verdict: u8, kinds: Vec<String>) -> Self {
        use Verdict::*;
        let verdict = [Pure, Kinds, Conditional, Unknown][usize::from(verdict)];
        Self { verdict, kinds }
    }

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
    pub(crate) fn checked(version: String, card: Option<&Card>, dependencies: Vec<String>) -> Self {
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
        let (index, sidecar_error) = index.map_or_else(|e| (None, Some(e)), |i| (Some(i), None));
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

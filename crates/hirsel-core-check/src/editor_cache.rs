#[derive(Clone)]
pub struct Callable {
    pub parameters: Vec<(String, Option<DefPath>)>,
    pub result: Option<DefPath>,
}

pub mod completion;

use crate::{ContentHash, ModuleInput, Resolution, parse_cache::ParseCache};
use hirsel_core_front::ShadowedArm;
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{NameIndex, SourceId};
use hirsel_core_syntax::{Item, Span};
use std::collections::BTreeMap;
use std::sync::Arc;

pub type FieldTypes = BTreeMap<(DefPath, String), (Arc<str>, Option<DefPath>)>;

type EditorType = (Span, String, Option<DefPath>);

pub(crate) type BodyFacts = (Vec<EditorType>, Vec<ShadowedArm>);

#[derive(Clone, Debug, PartialEq)]
struct Retained {
    types: Arc<[EditorType]>,
    shadowed: Arc<[ShadowedArm]>,
}

const PARSE_BUDGET: usize = 32 << 20;
const TYPE_BUDGET: usize = 16 << 20;

pub struct Cache {
    pub parse: ParseCache,
    bodies: BTreeMap<(DefPath, ContentHash), Retained>,
    body_bytes: usize,
}

#[cfg(any(test, feature = "test-fixtures"))]
impl Cache {
    pub fn body_state(&self) -> impl PartialEq + std::fmt::Debug + use<> {
        (
            self.body_bytes,
            self.bodies
                .iter()
                .map(|(key, value)| (key.clone(), value.clone()))
                .collect::<BTreeMap<_, _>>(),
        )
    }
}

impl Cache {
    pub fn parse_cache(&self) -> &ParseCache {
        &self.parse
    }
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            parse: ParseCache::new(PARSE_BUDGET),
            bodies: BTreeMap::new(),
            body_bytes: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize)]
pub struct Stats {
    pub parse_hits: usize,
    pub parse_misses: usize,
    pub parsed_bytes: usize,
    pub body_hits: usize,
    pub body_checks: usize,
    pub retained_bytes: usize,
}

#[derive(Default)]
pub struct Check {
    stats: Stats,
    pub resolutions: Vec<Vec<Arc<Resolution>>>,
    pub types: BTreeMap<(SourceId, u32), Arc<[EditorType]>>,
    pub shadowed: BTreeMap<(SourceId, u32), Arc<[ShadowedArm]>>,
    pub callables: BTreeMap<DefPath, Callable>,
    pub declared_types: BTreeMap<DefPath, Arc<str>>,
    pub field_types: FieldTypes,
    pub rename_base: Option<Arc<NameIndex>>,
}

impl Check {
    pub(crate) fn declarations(&mut self, program: &hirsel_core_front::Program<'_>) {
        use hirsel_core_front::{ERROR, TyKind, canonical};
        let shown = |ty| Arc::<str>::from(canonical(&program.decls, &program.types, ty));
        let nominal = |ty| match program.types.kind(ty) {
            TyKind::Adt(decl, _) => Some(program.decls[decl.index()].path.clone()),
            _ => None,
        };
        for function in program.fns.iter().filter(|f| f.callable != ERROR) {
            self.callables.insert(
                function.path.clone(),
                Callable {
                    parameters: function
                        .params
                        .iter()
                        .map(|param| {
                            (
                                program.index.symbols.text(param.name).to_owned(),
                                nominal(param.ty),
                            )
                        })
                        .collect(),
                    result: nominal(function.result),
                },
            );
            self.declared_types
                .insert(function.path.clone(), shown(function.callable));
        }
        for constant in program.constants.iter().filter(|c| c.ty != ERROR) {
            self.declared_types
                .insert(constant.path.clone(), shown(constant.ty));
        }
        for decl in program.decls.iter() {
            for field in decl.fields(None).iter().filter(|f| f.ty != ERROR) {
                let nominal = nominal(field.ty);
                let name = field.name.clone();
                self.field_types
                    .insert((decl.path.clone(), name), (shown(field.ty), nominal));
            }
        }
    }

    pub(crate) fn resolutions(&mut self, resolutions: Vec<Vec<Arc<Resolution>>>) {
        self.resolutions = resolutions;
    }

    pub(crate) fn body(
        &mut self,
        cache: &Cache,
        path: &DefPath,
        key: ContentHash,
        module: &ModuleInput,
        ordinal: u32,
        item: Item<'_>,
    ) -> bool {
        let Some(retained) = cache.bodies.get(&(path.clone(), key)) else {
            return false;
        };
        // The compiler body key includes these exact significant bytes. An
        // item can move between revisions, so rebind through its current
        // occurrence and ensure every retained byte range fits that item.
        let length = item.range.end - item.file_offset;
        if retained.types.iter().any(|row| row.0.end > length)
            || retained
                .shadowed
                .iter()
                .any(|arm| arm.earlier.end.max(arm.later.end) > length)
        {
            return false;
        }
        self.bind(module, ordinal, retained.clone());
        self.stats.body_hits += 1;
        true
    }

    fn bind(&mut self, module: &ModuleInput, ordinal: u32, retained: Retained) {
        let at = (module.source, ordinal);
        if retained.shadowed.is_empty() {
            self.shadowed.remove(&at);
        } else {
            self.shadowed.insert(at, retained.shadowed);
        }
        self.types.insert(at, retained.types);
    }

    pub(crate) fn checked(
        &mut self,
        cache: &mut Cache,
        path: &DefPath,
        key: ContentHash,
        module: &ModuleInput,
        ordinal: u32,
        (types, shadowed): BodyFacts,
        reusable: bool,
    ) {
        self.stats.body_checks += 1;
        let retained = Retained {
            types: types.into(),
            shadowed: shadowed.into(),
        };
        let bytes = body_charge(path, &retained);
        if reusable && bytes <= TYPE_BUDGET {
            let key = (path.clone(), key);
            // An equal key may hold different capacities, so release the
            // retained pair's own charge and retain the key that was priced.
            if let Some((old_key, old)) = cache.bodies.remove_entry(&key) {
                cache.body_bytes -= body_charge(&old_key.0, &old);
            }
            if cache.body_bytes + bytes > TYPE_BUDGET {
                cache.bodies.clear();
                cache.body_bytes = 0;
            }
            cache.bodies.insert(key, retained.clone());
            cache.body_bytes += bytes;
        }
        self.bind(module, ordinal, retained);
    }

    pub fn stats(&self, cache: &Cache) -> Stats {
        Stats {
            retained_bytes: cache.body_bytes + cache.parse.retained_bytes(),
            ..self.stats
        }
    }

    pub(crate) fn parsed(&mut self, parsed: bool, bytes: usize) {
        if parsed {
            self.stats.parse_misses += 1;
            self.stats.parsed_bytes += bytes;
        } else {
            self.stats.parse_hits += 1;
        }
    }
}

fn body_charge(path: &DefPath, retained: &Retained) -> usize {
    let rows = &*retained.types;
    std::mem::size_of_val(rows)
        + rows
            .iter()
            .map(|row| row.1.capacity() + row.2.as_ref().map_or(0, path_bytes))
            .sum::<usize>()
        + std::mem::size_of_val(&*retained.shadowed)
        + std::mem::size_of::<(DefPath, ContentHash, Retained)>()
        + path_bytes(path)
}

fn path_bytes(path: &DefPath) -> usize {
    path.0.modules.len() * std::mem::size_of::<String>()
        + path.0.modules.iter().map(String::capacity).sum::<usize>()
        + path.0.name.capacity()
        + path.0.package.name.capacity()
        + path.0.package.version.capacity()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_core_ids::{ItemPath, PackageId};
    use hirsel_core_resolve::ModuleId;
    use hirsel_core_syntax::SyntaxFile;

    const KEY: ContentHash = ContentHash([7; 32]);

    fn path(name: &str, spare: usize) -> DefPath {
        let mut owned = String::with_capacity(name.len() + spare);
        owned.push_str(name);
        ItemPath {
            package: PackageId::v1("app"),
            modules: vec!["scratch".into()],
            name: owned,
        }
        .into()
    }

    fn rows(text: usize) -> Vec<EditorType> {
        vec![(Span { start: 0, end: 0 }, "x".repeat(text), None)]
    }

    fn put(cache: &mut Cache, path: &DefPath, text: usize) {
        let module = ModuleInput {
            id: ModuleId(0),
            source: SourceId(0),
            syntax: Arc::new(SyntaxFile::default()),
        };
        Check::default().checked(cache, path, KEY, &module, 0, (rows(text), vec![]), true);
    }

    fn alone(path: &DefPath, text: usize) -> usize {
        let mut cache = Cache::default();
        put(&mut cache, path, text);
        cache.body_bytes
    }

    #[track_caller]
    fn holds(cache: &Cache, live: &[&str]) {
        let names: Vec<_> = cache.bodies.keys().map(|k| k.0.0.name.as_str()).collect();
        assert_eq!(names, live);
        let solo: usize = cache
            .bodies
            .iter()
            .map(|((path, _), retained)| alone(path, retained.types[0].1.len()))
            .sum();
        assert_eq!(cache.body_bytes, solo, "charge drifted from live entries");
    }

    #[test]
    fn body_charge_equals_live_entries_across_every_replacement() {
        let mut cache = Cache::default();
        put(&mut cache, &path("a", 0), 64);
        let first = cache.body_bytes;
        holds(&cache, &["a"]);
        put(&mut cache, &path("a", 0), 64);
        assert_eq!(cache.body_bytes, first, "equal replacement recharged");
        put(&mut cache, &path("a", 4096), 64);
        holds(&cache, &["a"]);
        put(&mut cache, &path("a", 0), 64);
        assert_eq!(cache.body_bytes, first, "capacity of a replaced key leaked");
        put(&mut cache, &path("a", 0), 1000);
        assert_eq!(cache.body_bytes, first + 936);
        put(&mut cache, &path("a", 0), 10);
        assert_eq!(cache.body_bytes, first - 54);
        holds(&cache, &["a"]);

        let a = alone(&path("a", 0), 64);
        let hot = TYPE_BUDGET - a - alone(&path("hot", 0), 0);
        let near_cap = |cache: &mut Cache| {
            *cache = Cache::default();
            put(cache, &path("hot", 0), hot);
            put(cache, &path("a", 0), 64);
            assert_eq!(cache.body_bytes, TYPE_BUDGET);
            holds(cache, &["a", "hot"]);
        };

        near_cap(&mut cache);
        for _ in 0..8 {
            put(&mut cache, &path("a", 0), 64);
            holds(&cache, &["a", "hot"]);
        }
        put(&mut cache, &path("a", 0), 0);
        assert_eq!(cache.body_bytes, TYPE_BUDGET - 64);
        put(&mut cache, &path("a", 0), 64);
        assert_eq!(cache.body_bytes, TYPE_BUDGET);
        holds(&cache, &["a", "hot"]);
        put(&mut cache, &path("a", 0), 65);
        holds(&cache, &["a"]);

        near_cap(&mut cache);
        put(&mut cache, &path("b", 0), 1);
        holds(&cache, &["b"]);

        near_cap(&mut cache);
        put(&mut cache, &path("b", 0), TYPE_BUDGET);
        holds(&cache, &["a", "hot"]);
        put(&mut cache, &path("a", 0), TYPE_BUDGET);
        holds(&cache, &["a", "hot"]);
        assert_eq!(cache.body_bytes, TYPE_BUDGET);
    }
}

use crate::ContentHash;
use hirsel_core_syntax::{
    Derive, Diagnostic, ParseMode, ParseOutput, ResourceRefusal, Symbol, Symbols, SyntaxFile,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
};

pub struct ParseCache {
    parsed: BTreeMap<ContentHash, Revision>,
    clock: u64,
    bytes: usize,
    budget: usize,
}

struct Revision {
    parsed: LocalParse,
    used: u64,
    bytes: usize,
}

pub(crate) struct Bound {
    pub syntax: Arc<SyntaxFile>,
    pub diagnostics: Vec<Diagnostic>,
    pub resource_refusal: Option<ResourceRefusal>,
}

impl From<ParseOutput> for Bound {
    fn from(output: ParseOutput) -> Self {
        Self {
            syntax: Arc::new(output.syntax),
            diagnostics: output.diagnostics,
            resource_refusal: output.resource_refusal,
        }
    }
}

/// Nodes refer to tokens by file-local index. Only the token symbols need
/// relocation. Keep the last binding so unchanged snapshots can share the tree.
pub(crate) struct LocalParse {
    syntax: Arc<SyntaxFile>,
    names: Box<[Box<str>]>,
    bindings: Box<[Symbol]>,
}

pub(crate) fn key(
    hash: ContentHash,
    mode: ParseMode,
    derive: Option<&Derive>,
) -> io::Result<ContentHash> {
    let style = derive.map(|d| (&d.codec, &d.package, &d.path));
    hirsel_core_ids::encoding::key("hirsel.parse-cache.v2", &(hash, mode, style))
}

struct Pending {
    output: ParseOutput,
    base: usize,
    names: Box<[Box<str>]>,
}

impl Pending {
    fn parse(bytes: &[u8], mode: ParseMode, derive: Option<&Derive>) -> Self {
        let mut local = Symbols::default();
        let base = local.len();
        let output = hirsel_core_resolve::parse_module(bytes, mode, &mut local, derive);
        let names = (base..local.len())
            .map(|i| Box::<str>::from(local.text(Symbol(i as u32))))
            .collect();
        Self {
            output,
            base,
            names,
        }
    }

    fn bind(mut self, symbols: &mut Symbols, retain: bool) -> (Bound, Option<LocalParse>) {
        let clean =
            retain && self.output.diagnostics.is_empty() && self.output.resource_refusal.is_none();
        let bindings: Box<[_]> = self.names.iter().map(|name| symbols.intern(name)).collect();
        let file = &mut self.output.syntax;
        for token in &mut file.tree.tokens {
            if let Some(slot) = (token.symbol.0 as usize).checked_sub(self.base) {
                token.symbol = bindings[slot];
            }
        }
        if retain {
            // Do not charge builder growth slack to every retained revision.
            file.items.shrink_to_fit();
            file.generated_origins.shrink_to_fit();
            file.tree.tokens.shrink_to_fit();
            file.tree.nodes.shrink_to_fit();
            file.tree.edges.shrink_to_fit();
        }
        let bound = Bound::from(self.output);
        let parsed = clean.then(|| LocalParse {
            syntax: Arc::clone(&bound.syntax),
            names: self.names,
            bindings,
        });
        (bound, parsed)
    }
}

impl LocalParse {
    fn attach(&self, symbols: &mut Symbols) -> Bound {
        let mut moved = rustc_hash::FxHashMap::default();
        for (name, &prior) in self.names.iter().zip(&self.bindings) {
            let id = symbols.intern(name);
            if prior != id {
                moved.insert(prior, id);
            }
        }
        let mut syntax = Arc::clone(&self.syntax);
        Self::move_tokens(&mut syntax, &moved);
        Self::bound(syntax)
    }

    fn attach_cached(&mut self, symbols: &mut Symbols) -> Bound {
        // File-local spellings are distinct and exclude fixed symbols.
        let mut moved = rustc_hash::FxHashMap::default();
        for (name, prior) in self.names.iter().zip(&mut self.bindings) {
            let id = symbols.intern(name);
            if *prior != id {
                moved.insert(*prior, id);
                *prior = id;
            }
        }
        Self::move_tokens(&mut self.syntax, &moved);
        Self::bound(Arc::clone(&self.syntax))
    }

    fn move_tokens(syntax: &mut Arc<SyntaxFile>, moved: &rustc_hash::FxHashMap<Symbol, Symbol>) {
        if !moved.is_empty() {
            for token in &mut Arc::make_mut(syntax).tree.tokens {
                if let Some(&id) = moved.get(&token.symbol) {
                    token.symbol = id;
                }
            }
        }
    }

    fn bound(syntax: Arc<SyntaxFile>) -> Bound {
        Bound {
            syntax,
            diagnostics: vec![],
            resource_refusal: None,
        }
    }

    fn bytes(&self) -> usize {
        fn allocation<T>(vec: &Vec<T>) -> usize {
            vec.capacity() * size_of::<T>()
        }
        let syntax = &self.syntax;
        // Include the shared allocation, the spelling table and space for
        // the ordered index (even a sparsely occupied B-tree node).
        size_of::<SyntaxFile>()
            + 2 * size_of::<usize>()
            + 3 * size_of::<(ContentHash, Revision)>()
            + syntax.source.capacity()
            + allocation(&syntax.items)
            + allocation(&syntax.generated_origins)
            + allocation(&syntax.tree.tokens)
            + allocation(&syntax.tree.nodes)
            + allocation(&syntax.tree.edges)
            + std::mem::size_of_val(&*self.bindings)
            + std::mem::size_of_val(&*self.names)
            + self.names.iter().map(|s| s.len()).sum::<usize>()
    }
}

impl ParseCache {
    pub fn new(budget: usize) -> Self {
        Self {
            parsed: BTreeMap::new(),
            clock: 0,
            bytes: 0,
            budget,
        }
    }

    fn retain_live(&mut self, live: &BTreeSet<ContentHash>) {
        self.parsed.retain(|key, rev| {
            if live.contains(key) {
                return true;
            }
            self.bytes -= rev.bytes;
            false
        });
    }

    pub fn retained_bytes(&self) -> usize {
        self.bytes
    }

    #[cfg(any(test, feature = "test-fixtures"))]
    pub fn state(&self) -> impl PartialEq + std::fmt::Debug + use<> {
        let entries = self
            .parsed
            .iter()
            .map(|(key, revision)| {
                (
                    *key,
                    revision.used,
                    revision.bytes,
                    Arc::as_ptr(&revision.parsed.syntax),
                    revision.parsed.bindings.clone(),
                )
            })
            .collect::<Vec<_>>();
        (self.clock, self.bytes, entries)
    }

    fn bind(
        &mut self,
        key: ContentHash,
        symbols: &mut Symbols,
        pending: impl FnOnce() -> Pending,
    ) -> (Bound, bool) {
        self.clock += 1;
        if let Some(revision) = self.parsed.get_mut(&key) {
            revision.used = self.clock;
            return (revision.parsed.attach_cached(symbols), false);
        }
        let (bound, parsed) = pending().bind(symbols, true);
        if let Some(parsed) = parsed {
            let bytes = parsed.bytes();
            if bytes <= self.budget {
                while self.bytes > self.budget - bytes {
                    let oldest = *self.parsed.iter().min_by_key(|(_, r)| r.used).unwrap().0;
                    self.bytes -= self.parsed.remove(&oldest).unwrap().bytes;
                }
                self.bytes += bytes;
                self.parsed.insert(
                    key,
                    Revision {
                        parsed,
                        bytes,
                        used: self.clock,
                    },
                );
            }
        }
        (bound, true)
    }
}

pub(super) enum SourcesCache<'a> {
    Uncached,
    Session(&'a mut ParseCache),
    Peek(&'a ParseCache),
    Dev(&'a mut ParseCache),
    Resident,
}

impl SourcesCache<'_> {
    fn contains(&self, key: &ContentHash) -> bool {
        match self {
            Self::Uncached => false,
            Self::Session(cache) | Self::Dev(cache) => cache.parsed.contains_key(key),
            Self::Peek(cache) => cache.parsed.contains_key(key),
            Self::Resident => crate::working_sets::parsed_file(key).is_some(),
        }
    }
}

struct Source<'a> {
    bytes: &'a [u8],
    mode: ParseMode,
    derive: Option<Derive>,
    key: Option<ContentHash>,
}

impl Source<'_> {
    fn parse(&self) -> Pending {
        Pending::parse(self.bytes, self.mode, self.derive.as_ref())
    }

    fn bind(
        self,
        symbols: &mut Symbols,
        cache: &mut SourcesCache<'_>,
        pending: Option<Pending>,
    ) -> (Bound, bool) {
        match cache {
            SourcesCache::Uncached => {
                let bound = match pending {
                    Some(pending) => pending.bind(symbols, false).0,
                    None => hirsel_core_resolve::parse_module(
                        self.bytes,
                        self.mode,
                        symbols,
                        self.derive.as_ref(),
                    )
                    .into(),
                };
                (bound, true)
            }
            SourcesCache::Session(cache) | SourcesCache::Dev(cache) => {
                cache.bind(self.key.unwrap(), symbols, || {
                    pending.unwrap_or_else(|| self.parse())
                })
            }
            SourcesCache::Peek(cache) => {
                if let Some(hit) = cache.parsed.get(&self.key.unwrap()) {
                    return (hit.parsed.attach(symbols), false);
                }
                (
                    pending
                        .unwrap_or_else(|| self.parse())
                        .bind(symbols, false)
                        .0,
                    true,
                )
            }
            SourcesCache::Resident => {
                let key = self.key.unwrap();
                if let Some(hit) = crate::working_sets::parsed_file(&key) {
                    let mut hit = hit.lock().unwrap();
                    let bound = if crate::working_sets::probing() {
                        hit.attach(symbols)
                    } else {
                        hit.attach_cached(symbols)
                    };
                    return (bound, false);
                }
                let (bound, parsed) = pending.unwrap_or_else(|| self.parse()).bind(symbols, true);
                if let Some(parsed) = parsed {
                    crate::working_sets::remember_parsed(key, parsed);
                }
                (bound, true)
            }
        }
    }
}

pub(super) fn finish<const MEASURE: bool>(
    meter: &mut crate::Meter,
    trace_work: bool,
    files: usize,
    parsed_files: &[(usize, usize)],
    modules: &[Arc<SyntaxFile>],
) {
    meter.finish("parse");
    if trace_work {
        let parsed_bytes = parsed_files.iter().map(|&(_, bytes)| bytes).sum();
        crate::meter::trace::parse_work(
            parsed_bytes,
            parsed_files.len(),
            files - parsed_files.len(),
        );
    }
    if MEASURE {
        for &(file, bytes) in parsed_files {
            meter.result.source_bytes += bytes as u64;
            meter.result.tokens += modules[file]
                .tree
                .tokens
                .iter()
                .filter(|token| {
                    !token.kind.is_trivia() && token.kind != hirsel_core_syntax::TokenKind::Eof
                })
                .count() as u64;
        }
        meter.finish("front/input counts");
    }
}

/// Parse misses with file-local symbols, then attach every file in source
/// order. The ordered attachment owns cache aging, eviction and symbol IDs.
pub(super) fn parse_sources(
    sources: &[crate::checked::CapturedSource],
    symbols: &mut Symbols,
    mut cache: SourcesCache<'_>,
    has_std: bool,
    threads: usize,
) -> io::Result<(Vec<(Bound, bool)>, Vec<ContentHash>)> {
    fn source(
        (path, mode, bytes, hash, ..): &crate::checked::CapturedSource,
        has_std: bool,
        keyed: bool,
    ) -> io::Result<Source<'_>> {
        let derive = hirsel_core_resolve::codec_derive(&path.package, &path.modules, has_std);
        let key = keyed
            .then(|| key(*hash, *mode, derive.as_ref()))
            .transpose()?;
        Ok(Source {
            bytes,
            mode: *mode,
            derive,
            key,
        })
    }
    let keyed = !matches!(cache, SourcesCache::Uncached);
    let mut keys = Vec::new();
    let mut outputs = Vec::with_capacity(sources.len());
    let inputs = sources
        .iter()
        .map(|input| source(input, has_std, keyed))
        .collect::<io::Result<Vec<_>>>()?;
    if let SourcesCache::Dev(cache) = &mut cache {
        // An edited file can occur before all the unchanged ones. Reclaim
        // its old entry before its replacement can evict an unread hit.
        cache.retain_live(&inputs.iter().filter_map(|input| input.key).collect());
    }
    if threads <= 1 || sources.len() <= 1 {
        for input in inputs {
            keys.extend(input.key);
            outputs.push(input.bind(symbols, &mut cache, None));
        }
        return Ok((outputs, keys));
    }
    let mut seen = BTreeSet::new();
    let tasks = inputs
        .iter()
        .enumerate()
        .filter(|(_, input)| {
            input
                .key
                .is_none_or(|key| seen.insert(key) && !cache.contains(&key))
        })
        .collect();
    let parent = hirsel_core_ids::ice::Parent::capture();
    let pending = hirsel_guard::in_order_on(
        hirsel_guard::Pool {
            threads,
            stack: hirsel_guard::JOB_STACK,
        },
        tasks,
        |(file, input)| {
            let _ice = parent.enter();
            Ok::<_, io::Error>((file, input.parse()))
        },
    )?;
    let mut pending = pending.into_iter().peekable();
    for (file, input) in inputs.into_iter().enumerate() {
        let local = pending
            .next_if(|(at, _)| *at == file)
            .map(|(_, local)| local);
        keys.extend(input.key);
        outputs.push(input.bind(symbols, &mut cache, local));
    }
    Ok((outputs, keys))
}

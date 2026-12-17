//! How a release std side is kept in its store: its record, its parts'
//! bitcode and objects by part key, and its lent bodies by content. A
//! prebuilt side's objects share bounded Zstandard frames within a module.
//! Each prebuilt record and each module's lent bodies have their own frames.
use super::*;
use crate::native::object_product::{LinkRange, Spool};
use hirsel_core_ids::encoding::read_fixed_prefix;

/// The level a release std's frames are written at. Reads cost about the
/// same at every level; higher ones shrink a prebuilt std by a few percent
/// for minutes more to publish it.
const LEVEL: i32 = 9;

/// Refuse an oversized object, loan or prebuilt record at publication.
/// On read, check the frame size before reserving any space.
const FRAME_CONTENT_LIMIT: usize = 512 << 20;

fn compress(bytes: &[u8]) -> io::Result<Vec<u8>> {
    if bytes.len() > FRAME_CONTENT_LIMIT {
        return Err(io::Error::other(format!(
            "a release std frame of {} bytes is over the limit of {FRAME_CONTENT_LIMIT}",
            bytes.len()
        )));
    }
    hirsel_zstd::encode(bytes, LEVEL)
}

fn decompress(frame: &[u8]) -> io::Result<Vec<u8>> {
    Ok(hirsel_zstd::decode_bounded(frame, FRAME_CONTENT_LIMIT)?)
}

pub(super) fn put_lent(store: &Store, lent: &[u8]) -> io::Result<Bare> {
    store.put_blob(&lent_frame(lent)?)
}

pub(super) fn lent_frame(lent: &[u8]) -> io::Result<Vec<u8>> {
    compress(lent)
}

/// Keep a run's uncompressed objects off the heap until the caller has
/// selected the shared definitions and can group the survivors.
pub(super) struct StagedObject {
    bytes: LinkRange,
    adjacency: Adjacency,
}

impl StagedObject {
    pub(super) fn new(
        spool: &Spool,
        object: &NativeObject,
        adjacency: Adjacency,
    ) -> io::Result<Self> {
        let bytes = encode(object)?;
        let bytes = spool.put(&bytes, crate::store::checksum(&bytes))?;
        Ok(Self { bytes, adjacency })
    }
}

/// Keep like definitions adjacent across variants for compression. Only
/// their storage is shared. Each part keeps its own bytes, debug rows,
/// adjacency and position in its generator's record.
pub(super) fn put_objects(
    store: &Store,
    mut objects: Vec<(&mut StdPart, StagedObject)>,
) -> io::Result<()> {
    const BLOCK: usize = 512 << 10;
    objects.sort_by(|a, b| a.0.def.name.cmp(&b.0.def.name));
    let mut objects = objects.into_iter().peekable();
    let mut block = Vec::new();
    let mut pending = Vec::new();
    while objects.peek().is_some() {
        block.clear();
        while let Some((part, object)) =
            objects.next_if(|(_, obj)| block.is_empty() || block.len() + obj.bytes.len() <= BLOCK)
        {
            let start = block.len();
            block.resize(start + object.bytes.len(), 0);
            object.bytes.read_into(&mut block[start..])?;
            pending.push((part, start..block.len(), object.adjacency));
        }
        // An individual object larger than BLOCK still has the frame cap.
        let frame = compress(&block)?;
        let bare = store.put_blob(&frame)?;
        for (part, range, adjacency) in pending.drain(..) {
            part.object = Some(PartObject {
                frame: bare,
                length: frame.len() as u64,
                start: range.start as u32,
                size: range.len() as u32,
                check: crate::store::checksum(&block[range]),
                adjacency,
            });
        }
    }
    Ok(())
}

fn invalid_object(what: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("installed release std object {what}"),
    )
}

impl PartObject {
    pub(super) fn block(&self, store: &Store) -> io::Result<Vec<u8>> {
        let frame = store
            .get_blob(self.frame)?
            .ok_or_else(|| invalid_object("is missing"))?;
        if frame.len() as u64 != self.length {
            return Err(invalid_object("has another length than its record"));
        }
        decompress(&frame)
    }

    pub(super) fn read(&self, block: &[u8]) -> io::Result<(Bare, NativeObject)> {
        let bytes = block
            .get(self.start as usize..)
            .and_then(|tail| tail.get(..self.size as usize))
            .filter(|bytes| crate::store::checksum(bytes) == self.check)
            .ok_or_else(|| invalid_object("differs from its recorded range"))?;
        let native: NativeObject =
            decode(bytes).ok_or_else(|| invalid_object("is not an object"))?;
        let bare = Bare {
            address: ContentHash::of_bytes(bytes),
            check: crate::store::checksum(&native.bytes),
        };
        Ok((bare, native))
    }
}

/// Keep the schema readable before allocating for an installed record.
/// A reached side stays in the local cache's ordinary record encoding.
pub(super) fn prebuilt_record(record: &StdRecord) -> io::Result<Vec<u8>> {
    let mut bytes = encode(&record.schema)?;
    bytes.extend(compress(&encode(record)?)?);
    Ok(bytes)
}

/// The record under `key`, or none when the store holds none. A record
/// present but undecodable, of another schema or unsound is refused.
pub(super) fn load_record(
    store: &Store,
    key: ContentHash,
    kin: ContentHash,
    prebuilt: bool,
) -> io::Result<Option<StdRecord>> {
    let Some(bytes) = store.get(key)? else {
        return Ok(None);
    };
    let invalid = |what: &str| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("release std record {key} {what}"),
        )
    };
    let (schema, payload) = read_fixed_prefix::<u32>(&bytes).map_err(|_| invalid("is empty"))?;
    if schema != STD_SCHEMA {
        return Err(invalid(&format!("has schema {schema}, not {STD_SCHEMA}")));
    }
    let expanded;
    let bytes = if prebuilt {
        expanded = decompress(payload)?;
        &expanded[..]
    } else {
        &bytes[..]
    };
    let record = decode::<StdRecord>(bytes).ok_or_else(|| invalid("does not decode"))?;
    if record.schema != schema || record.prebuilt != prebuilt {
        return Err(invalid("does not match its header or side"));
    }
    if let Some(fault) = unsound(&record) {
        return Err(invalid(fault));
    }
    if side_key(
        kin,
        record.prebuilt,
        record.prepared,
        &record.requested,
        &record.units,
        &record_files(&record),
    )? != key
    {
        return Err(invalid("is not the side its key names"));
    }
    Ok(Some(record))
}

fn unsound(record: &StdRecord) -> Option<&'static str> {
    let units = record.units.len();
    let parts = record.parts.len();
    let files = record.points.len();
    let sorted = |a: &Identity, b: &Identity| a < b;
    if record.parts.is_empty() || record.modules.is_empty() {
        return Some("has no part");
    }
    if record.prepared.is_some() && !record.prebuilt {
        return Some("binds a prepared library but was lowered for one program");
    }
    if !record
        .units
        .windows(2)
        .all(|w| sorted(&w[0].identity, &w[1].identity))
        || !record
            .roots
            .windows(2)
            .all(|w| sorted(&w[0].identity, &w[1].identity))
    {
        return Some("is not in canonical order");
    }
    let in_units = |&at: &u32| (at as usize) < units;
    if !record.units.iter().all(|unit| {
        unit.edges.iter().all(in_units)
            && unit.edges.windows(2).all(|w| w[0] < w[1])
            && unit.files.iter().all(|&f| (f as usize) < files)
            && (record.prepared.is_none() || unit.member.is_some())
    }) {
        return Some("has a member row outside the record");
    }
    if !record.roots.iter().all(|root| {
        record
            .units
            .binary_search_by(|unit| unit.identity.cmp(&root.identity))
            .is_ok()
    }) {
        return Some("has a root that is no member");
    }
    if !record
        .modules
        .iter()
        .all(|m| m.members.iter().all(in_units))
    {
        return Some("has a lent dependency outside the record");
    }
    let edge_in_range = |edge: &Edge| match *edge {
        Edge::Inlined(at) => (at as usize) < units,
        Edge::Module => true,
        Edge::Private(at) | Edge::Shared(at) | Edge::Imported(at) => (at as usize) < parts,
    };
    if !record.parts.iter().all(|part| {
        part.def.module < record.modules.len()
            && part.unit.as_ref().is_none_or(in_units)
            && part.edges.iter().all(edge_in_range)
            && part.edges.windows(2).all(|w| w[0] < w[1])
            && part.object.is_some() == record.prebuilt
    }) {
        return Some("has a part row outside the record");
    }
    None
}

/// Whether the side under `key` still holds what a link of it may read:
/// its lent bodies and every part's bitcode, from which a part whose object
/// is missing is generated. A side missing any is a miss and is lowered
/// again, so a cache that lost a file never fails a build. A prebuilt side
/// ships in its image, where nothing collects it, and is taken whole. A blob
/// present but damaged is still a stop when it is read.
pub(super) fn whole(store: &Store, record: &StdRecord) -> io::Result<bool> {
    if record.prebuilt {
        return Ok(true);
    }
    for module in &record.modules {
        if !store.has_blob(module.lent.address)? {
            return Ok(false);
        }
    }
    for part in &record.parts {
        if !store.has_keyed_blob(code_name(part.key)?)? {
            return Ok(false);
        }
    }
    Ok(true)
}

pub(super) fn code_name(part: ContentHash) -> io::Result<ContentHash> {
    hirsel_core_ids::encoding::key("hirsel.core-std-code.v2", &part)
}

/// Where `std-product` publishes its image's prebuilt release std, inside
/// the image's store.
pub const PREBUILT: &str = "release-std";

pub(super) struct Generator<'a> {
    pub(super) codegen: hirsel_core_ids::CodegenProfile,
    pub(super) compiler: hirsel_core_ids::CompilerIdentity,
    pub(super) target: &'a str,
    pub(super) observe_charge: bool,
    pub(super) recording: bool,
    pub(super) profiling: bool,
    pub(super) track_pack_owners: bool,
    pub(super) pack_module: bool,
    /// A capture build's std (`docs/capture-build.md`): its bodies hold
    /// capture frames, so no other build's side serves it.
    pub(super) capture: bool,
}

impl<'a> Generator<'a> {
    pub(super) fn of(options: &'a NativeOptions) -> Self {
        Self {
            codegen: options.codegen,
            compiler: options.compiler,
            target: &options.target,
            observe_charge: options.logical_charge_report.is_some(),
            recording: options.recording,
            profiling: options.profiling,
            track_pack_owners: options.output_kind != hirsel_core_layout::OutputKind::Executable,
            pack_module: options.output_kind == hirsel_core_layout::OutputKind::Module,
            capture: options.capture,
        }
    }

    /// The toolchain and variant a side's code is a function of besides its
    /// units: every side of one kin is lowered by the same generator. The
    /// runtime a program links is not one: the side's code reads none of it.
    pub(super) fn kin(&self, llvm: ContentHash) -> io::Result<ContentHash> {
        let compiler = self.compiler.0;
        let mut kin = hirsel_core_ids::encoding::key(
            "hirsel.core-std-kin.v2",
            &(
                STD_SCHEMA,
                compiler,
                llvm,
                self.target,
                self.codegen,
                self.observe_charge,
                self.recording,
                self.profiling,
                self.track_pack_owners,
                !hirsel_llvm_lazy::core::facts_enabled(),
            ),
        )?;
        if self.pack_module {
            kin = hirsel_core_ids::encoding::key(
                "hirsel.core-std-kin.v2",
                &(kin, hirsel_mod::abi()),
            )?;
        }
        if self.capture {
            return hirsel_core_ids::encoding::key(
                "hirsel.core-std-kin.v2",
                &(kin, hirsel_core_ir::capture::KEY_TAG),
            );
        }
        Ok(kin)
    }
}

/// Where an image's store names its record for `kin`, and for a packed
/// record, the registered prepared library it binds.
pub(super) fn prebuilt_name(
    kin: ContentHash,
    prepared: Option<ContentHash>,
) -> io::Result<ContentHash> {
    hirsel_core_ids::encoding::key("hirsel.core-std-prebuilt.v2", &(kin, prepared))
}

pub(super) fn side_key(
    kin: ContentHash,
    prebuilt: bool,
    prepared: Option<ContentHash>,
    roots: &[Identity],
    units: &[StdUnit],
    files: &[(&str, ContentHash)],
) -> io::Result<ContentHash> {
    hirsel_core_ids::encoding::key(
        "hirsel.core-std-side.v6",
        &(kin, prebuilt, prepared, roots, units, files),
    )
}

pub(super) fn record_files(record: &StdRecord) -> Vec<(&str, ContentHash)> {
    (record.points.iter())
        .map(|(file, (digest, _))| (file.as_str(), *digest))
        .collect()
}

impl StdSide {
    pub(crate) fn lent_key(&self) -> Option<ContentHash> {
        match self.lent.as_slice() {
            [] => None,
            [(_, one)] => Some(one.address),
            frames => Some(ContentHash::of_parts(
                "hirsel.std-lending-modules.v1",
                frames.iter().map(|(_, blob)| blob.address.0.as_slice()),
            )),
        }
    }

    /// The inliner reads the original bitcode. The store verifies the frame
    /// against the same record that supplies its content address to cache keys.
    pub(crate) fn lent_bytes(&self) -> Result<Vec<u8>, NativeStop> {
        let mut modules = Vec::with_capacity(self.lent.len());
        for &(source, blob) in &self.lent {
            let frame = self.parts[source]
                .store
                .as_ref()
                .expect("a std side with lent bodies has a store")
                .get_blob(blob)?
                .ok_or_else(|| {
                    NativeStop::Entry("the release std's lent bodies are missing".into())
                })?;
            modules.push(decompress(&frame)?);
        }
        crate::meter::trace::count("installed std lent reads", modules.len() as u64);
        if modules.len() <= 1 {
            return Ok(modules.pop().unwrap_or_default());
        }
        hirsel_llvm_lazy::join_lent(&modules).map_err(|message| NativeStop::Emit {
            definition: self
                .parts
                .iter()
                .find_map(|parts| parts.instance.as_ref())
                .expect("a nonempty std side")
                .definition
                .clone(),
            message,
        })
    }
}

pub(super) fn named_rows<'a>(
    names: impl Iterator<Item = &'a std::sync::Arc<str>>,
    rows: &[SourceRow],
) -> Result<Vec<SourceRow>, NativeStop> {
    let mut files = BTreeSet::new();
    for name in names {
        if !files.contains(&**name) {
            files.insert(std::sync::Arc::clone(name));
        }
    }
    files
        .into_iter()
        .map(|path| {
            let digest = crate::source_delta::file_digest(rows, &path).ok_or_else(|| {
                NativeStop::Entry(format!("no source row for an annex site's file {path}"))
            })?;
            Ok(SourceRow { path, digest })
        })
        .collect()
}

#[cfg(test)]
mod frame_laws {
    use super::*;

    #[test]
    fn variants_share_a_frame_but_keep_their_own_object_and_debug_rows() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::cas_artifact(dir.path()).unwrap();
        let part = || StdPart {
            key: ContentHash::default(),
            def: Part {
                name: "same".into(),
                strong: true,
                module: 0,
            },
            unit: None,
            edges: Vec::new(),
            object: None,
        };
        let mut packed = part();
        let mut executable = part();
        let make = |byte: u8, debug| NativeObject {
            bytes: vec![byte; 64],
            debug,
            coverage: None,
        };
        let a = make(1, None);
        let b = make(2, Some(Default::default()));
        let spool = Spool::new(&store);
        let input = |obj: &NativeObject| {
            let adjacency = Adjacency {
                defined: Vec::new(),
                referenced: vec![obj.bytes.clone()],
            };
            StagedObject::new(&spool, obj, adjacency).unwrap()
        };
        put_objects(
            &store,
            vec![(&mut packed, input(&a)), (&mut executable, input(&b))],
        )
        .unwrap();
        store.commit().unwrap();
        let packed = packed.object.unwrap();
        let mut executable = executable.object.unwrap();
        assert_eq!(packed.frame, executable.frame);
        let block = packed.block(&store).unwrap();
        let (first, original) = packed.read(&block).unwrap();
        let (second, other) = executable.read(&block).unwrap();
        assert_ne!(first.address, second.address);
        assert_eq!(original, a);
        assert_eq!(other, b);
        assert_eq!(executable.adjacency.referenced, [b.bytes]);
        executable.start = packed.start;
        executable.size = packed.size;
        assert_eq!(
            executable.read(&block).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        executable.start = u32::MAX;
        assert_eq!(
            executable.read(&block).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn a_prebuilt_frame_recording_past_the_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::cas(dir.path()).unwrap();
        let forged = hirsel_zstd::forged_frame(1 << 40);
        let adjacency = Adjacency {
            defined: Vec::new(),
            referenced: Vec::new(),
        };
        let object = PartObject {
            frame: store.put_blob(&forged).unwrap(),
            length: forged.len() as u64,
            start: 0,
            size: 1,
            check: 0,
            adjacency,
        };
        let refused = object.block(&store).unwrap_err();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        assert!(refused.to_string().contains("over the limit"), "{refused}");
    }

    #[test]
    fn a_prebuilt_record_recording_past_the_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::cas_artifact(dir.path()).unwrap();
        let key = ContentHash::of_bytes(b"side");
        let mut bytes = encode(&STD_SCHEMA).unwrap();
        bytes.extend(hirsel_zstd::forged_frame(1 << 40));
        store.put_keyed(key, &bytes).unwrap();
        let refused = load_record(&store, key, ContentHash::default(), true)
            .err()
            .unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        assert!(refused.to_string().contains("over the limit"), "{refused}");
    }

    #[test]
    fn an_installed_record_of_the_previous_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::cas(dir.path()).unwrap();
        let kin = ContentHash::of_bytes(b"kin");
        let key = ContentHash::of_bytes(b"side");
        let record = StdRecord {
            schema: STD_SCHEMA - 1,
            prebuilt: true,
            prepared: None,
            requested: Vec::new(),
            roots: Vec::new(),
            units: Vec::new(),
            points: BTreeMap::new(),
            modules: Vec::new(),
            parts: Vec::new(),
            shared: BTreeSet::new(),
        };
        store.put_keyed(key, &encode(&record).unwrap()).unwrap();
        store
            .put_keyed(prebuilt_name(kin, None).unwrap(), &encode(&key).unwrap())
            .unwrap();
        let refused = installed_record(&store, kin, None).err().unwrap();
        assert_eq!(refused.kind(), io::ErrorKind::InvalidData);
        let expected = format!("has schema {}, not {STD_SCHEMA}", STD_SCHEMA - 1);
        assert!(refused.to_string().contains(&expected), "{refused}");
    }
}

#[cfg(feature = "native-test-fixtures")]
pub fn without_lent(std: StdSide) -> StdSide {
    StdSide {
        lent: Default::default(),
        ..std
    }
}

pub(crate) fn build_side(
    options: &NativeOptions,
    expected: ContentHash,
    frames: &[ContentHash],
) -> io::Result<StdSide> {
    let kin = Generator::of(options).kin(crate::tool_inputs::llvm_library()?)?;
    if frames.is_empty() && expected == side_key(kin, false, None, &[], &[], &[])? {
        return Ok(StdSide::empty(expected));
    }
    let missing = || io::Error::other("remote build requires the same installed release std");
    let installation =
        crate::installation::Installed::discover(&hirsel_host_tools::compiler_executable()?)?
            .ok_or_else(missing)?;
    let image = installation
        .product(options.compiler, "std")?
        .ok_or_else(missing)?;
    let store = Store::cas_artifact(&image.store_root().join(PREBUILT))?;
    let (key, record) = installed_record(&store, kin, None)?.ok_or_else(missing)?;
    if expected != key {
        return Err(missing());
    }
    let mut wanted = frames.iter().peekable();
    let lent = (record.modules.iter())
        .map(|module| wanted.next_if_eq(&&module.lent.address).is_some())
        .collect();
    if wanted.next().is_some() {
        return Err(missing());
    }
    let chosen = Selection {
        lent,
        ..Selection::whole(&record)
    };
    side(vec![(store, key, record, chosen)], key, 0).map_err(io::Error::other)
}

pub(super) struct Selection {
    pub(super) parts: Vec<bool>,
    pub(super) roots: Vec<bool>,
    pub(super) lent: Vec<bool>,
    pub(super) files: Vec<bool>,
    pub(super) blocked: Vec<(Identity, String)>,
}

impl Selection {
    pub(super) fn whole(record: &StdRecord) -> Self {
        Self {
            parts: vec![true; record.parts.len()],
            roots: vec![true; record.roots.len()],
            lent: vec![true; record.modules.len()],
            files: vec![true; record.points.len()],
            blocked: Vec::new(),
        }
    }

    pub(super) fn key(&self, record: &StdRecord) -> Vec<ContentHash> {
        let mut rows: Vec<ContentHash> = (record.parts.iter().zip(&self.parts))
            .filter(|(_, kept)| **kept)
            .map(|(part, _)| part.key)
            .collect();
        rows.extend(
            (record.modules.iter().zip(&self.lent))
                .filter(|(_, kept)| **kept)
                .map(|(module, _)| module.lent.address),
        );
        rows.extend(
            (record.roots.iter().zip(&self.roots))
                .filter(|(_, kept)| **kept)
                .map(|(root, _)| root.code),
        );
        rows
    }
}

#[derive(Deserialize)]
struct SealedRecordSelection {
    parts: Vec<bool>,
    roots: Vec<bool>,
    lent: Vec<bool>,
    files: Vec<bool>,
    blocked: Vec<(u64, String)>,
}

pub(super) fn select_record(
    record: &StdRecord,
    owner: &dyn Fn(&Identity, ContentHash) -> io::Result<Option<ContentHash>>,
    file: &dyn Fn(&str) -> Option<ContentHash>,
    entered: &[Identity],
) -> io::Result<Selection> {
    let files: Vec<Option<(String, String, String)>> = record_files(record)
        .into_iter()
        .map(|(path, expected)| {
            file(path)
                .filter(|actual| *actual != expected)
                .map(|actual| (path.to_owned(), expected.to_string(), actual.to_string()))
        })
        .collect();
    let any_file_changed = files.iter().any(Option::is_some);
    let mut units = Vec::with_capacity(record.units.len());
    let mut any_changed = false;
    let mut any_entered = false;
    for unit in &record.units {
        let admitted = owner(&unit.identity, unit.owner)?;
        let present = admitted.is_some();
        let is_entered = entered.binary_search(&unit.identity).is_ok();
        let mismatch = admitted
            .filter(|actual| *actual != unit.owner)
            .map(|actual| (unit.owner.to_string(), actual.to_string()));
        if present && mismatch.is_some() {
            any_changed = true;
        } else if present
            && any_file_changed
            && unit.files.iter().any(|&f| files[f as usize].is_some())
        {
            any_changed = true;
        } else if is_entered {
            any_entered = true;
        }
        units.push((present, is_entered, mismatch));
    }
    let root_symbols: Vec<String> = record.roots.iter().map(|r| r.identity.symbol()).collect();
    let roots: Vec<u32> = record
        .roots
        .iter()
        .map(|root| {
            record
                .units
                .binary_search_by(|u| u.identity.cmp(&root.identity))
                .expect("a sound record's root is a member") as u32
        })
        .collect();
    let modules: Vec<(bool, Vec<u32>)> = record
        .modules
        .iter()
        .map(|m| {
            let export_roots: Vec<u32> = root_symbols
                .iter()
                .enumerate()
                .filter(|(_, sym)| m.exports.contains(*sym))
                .map(|(i, _)| i as u32)
                .collect();
            (m.lends, export_roots)
        })
        .collect();
    let part_count = record.parts.len() as u64;
    let mode: u8 = if any_changed {
        2
    } else if any_entered {
        1
    } else {
        0
    };
    let build_names = || -> (Vec<u32>, Vec<u8>) {
        let total = record.units.len() + record.parts.len() + record.modules.len();
        let mut offsets = Vec::with_capacity(total + 1);
        let mut bytes = Vec::new();
        offsets.push(0u32);
        for unit in &record.units {
            if unit.identity.closures.is_empty() && unit.identity.dictionaries.is_empty() {
                bytes.extend_from_slice(unit.identity.definition.to_string().as_bytes());
            } else {
                bytes.extend_from_slice(
                    format!("{}[{}]", unit.identity.definition, unit.identity.symbol()).as_bytes(),
                );
            }
            offsets.push(bytes.len() as u32);
        }
        for p in &record.parts {
            bytes.extend_from_slice(p.def.name.as_bytes());
            offsets.push(bytes.len() as u32);
        }
        for m in &record.modules {
            bytes.extend_from_slice(m.namespace.as_bytes());
            offsets.push(bytes.len() as u32);
        }
        (offsets, bytes)
    };
    let mut encoded = hirsel_core_ids::encoding::encode_fixed(&(files, units))
        .expect("encode std_record_select header");
    if any_file_changed {
        let unit_files: Vec<Vec<u32>> = record.units.iter().map(|u| u.files.clone()).collect();
        encoded.extend(
            hirsel_core_ids::encoding::encode_fixed(&unit_files)
                .expect("encode std_record_select unit files"),
        );
    }
    encoded.extend(
        hirsel_core_ids::encoding::encode_fixed(&(roots, modules, part_count, mode))
            .expect("encode std_record_select meta"),
    );
    if mode == 1 {
        let unit_count = record.units.len() as u32;
        let part_units: Vec<u32> = record
            .parts
            .iter()
            .map(|p| p.unit.unwrap_or(u32::MAX))
            .collect();
        let mut linked_edges: Vec<(u32, u32)> = Vec::new();
        for (p_idx, p) in record.parts.iter().enumerate() {
            let p_u32 = p_idx as u32;
            for &edge in &p.edges {
                match edge {
                    Edge::Inlined(at) => linked_edges.push((at, p_u32)),
                    Edge::Module => {}
                    Edge::Private(q) | Edge::Shared(q) | Edge::Imported(q) => {
                        linked_edges.push((unit_count + q, p_u32));
                    }
                }
            }
        }
        let module_members: Vec<Vec<u32>> = record
            .modules
            .iter()
            .map(|m| {
                if m.lends {
                    m.members.clone()
                } else {
                    Vec::new()
                }
            })
            .collect();
        let names = build_names();
        encoded.extend(
            hirsel_core_ids::encoding::encode_fixed(&(
                part_units,
                linked_edges,
                module_members,
                names,
            ))
            .expect("encode std_record_select entered graph"),
        );
    } else if mode == 2 {
        let mut unit_edges: Vec<(u32, u32)> = Vec::new();
        for (at, unit) in record.units.iter().enumerate() {
            for &callee in &unit.edges {
                unit_edges.push((at as u32, callee));
            }
        }
        let part_modules: Vec<u32> = record.parts.iter().map(|p| p.def.module as u32).collect();
        let part_units: Vec<u32> = record
            .parts
            .iter()
            .map(|p| p.unit.unwrap_or(u32::MAX))
            .collect();
        let mut part_edges: Vec<(u32, u8, u32)> = Vec::new();
        for (p_idx, p) in record.parts.iter().enumerate() {
            let p_u32 = p_idx as u32;
            for &edge in &p.edges {
                let (kind, target) = match edge {
                    Edge::Inlined(at) => (0u8, at),
                    Edge::Module => (1u8, 0u32),
                    Edge::Private(q) | Edge::Shared(q) | Edge::Imported(q) => (2u8, q),
                };
                part_edges.push((p_u32, kind, target));
            }
        }
        let module_members: Vec<Vec<u32>> =
            record.modules.iter().map(|m| m.members.clone()).collect();
        let names = build_names();
        encoded.extend(
            hirsel_core_ids::encoding::encode_fixed(&(
                unit_edges,
                part_modules,
                part_units,
                part_edges,
                module_members,
                names,
            ))
            .expect("encode std_record_select full graph"),
        );
    }
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.std-record-select.v1",
        include_bytes!(concat!("../../std-record-select.", "ir")),
        include_bytes!(concat!("../../std-record-select.", "digest")),
        encoded,
    )
    .expect("sealed std_record_select program");
    let chosen =
        hirsel_core_ids::encoding::read_fixed::<Result<SealedRecordSelection, String>>(&reply)
            .expect("decode std_record_select reply")
            .expect("valid std_record_select request");
    Ok(Selection {
        parts: chosen.parts,
        roots: chosen.roots,
        lent: chosen.lent,
        files: chosen.files,
        blocked: chosen
            .blocked
            .into_iter()
            .map(|(r, witness)| (record.roots[r as usize].identity.clone(), witness))
            .collect(),
    })
}

#[cfg(test)]
mod select_record_tests {
    use super::*;

    #[test]
    fn sealed_std_record_select_filters_roots_parts_lent_and_witnesses() {
        let id = |name: &str| Identity::plain(DefPath::core(name));
        let digest = |tag: &str| ContentHash::of_bytes(tag.as_bytes());
        let mut ids = vec![id("cb_a"), id("cb_b"), id("client_a"), id("client_b")];
        ids.sort();
        let at = |name: &str| ids.iter().position(|i| *i == id(name)).unwrap() as u32;
        let units = ids
            .iter()
            .map(|identity| {
                let name = identity.definition.0.name.as_str();
                StdUnit {
                    identity: identity.clone(),
                    owner: digest(name),
                    member: Some(digest(&format!("m {name}"))),
                    files: if name == "cb_b" { vec![0] } else { Vec::new() },
                    edges: match name {
                        "client_a" => vec![at("cb_a")],
                        "client_b" => vec![at("cb_b")],
                        _ => Vec::new(),
                    },
                }
            })
            .collect();
        let record = StdRecord {
            schema: STD_SCHEMA,
            prebuilt: true,
            prepared: Some(digest("prepared")),
            requested: Vec::new(),
            roots: ["client_a", "client_b"]
                .map(|name| StdRoot {
                    identity: id(name),
                    code: digest(&format!("code {name}")),
                    summary: Summary { launches: true },
                })
                .into(),
            units,
            points: BTreeMap::from([("b.hirsel".to_owned(), (digest("b"), Vec::new()))]),
            modules: vec![
                StdModule {
                    namespace: "$ma$std".into(),
                    exports: BTreeSet::from([id("client_a").symbol()]),
                    lends: true,
                    lent: Bare::of(b"a"),
                    members: vec![at("cb_a"), at("client_a")],
                },
                StdModule {
                    namespace: "$mb$std".into(),
                    exports: BTreeSet::from([id("client_b").symbol()]),
                    lends: true,
                    lent: Bare::of(b"b"),
                    members: vec![at("cb_b"), at("client_b")],
                },
            ],
            parts: vec![
                StdPart {
                    key: digest("pa"),
                    def: Part {
                        name: id("client_a").symbol(),
                        strong: true,
                        module: 0,
                    },
                    unit: Some(at("client_a")),
                    edges: vec![Edge::Inlined(at("client_a"))],
                    object: None,
                },
                StdPart {
                    key: digest("pb"),
                    def: Part {
                        name: id("client_b").symbol(),
                        strong: true,
                        module: 1,
                    },
                    unit: Some(at("client_b")),
                    edges: vec![Edge::Inlined(at("client_b"))],
                    object: None,
                },
            ],
            shared: BTreeSet::new(),
        };
        let owner = |identity: &Identity, _: ContentHash| {
            let name = identity.definition.0.name.as_str();
            let tag = if name == "cb_a" { "cb_a changed" } else { name };
            Ok(Some(digest(tag)))
        };
        let file = |path: &str| (path == "b.hirsel").then(|| digest("b edited"));
        let chosen = select_record(&record, &owner, &file, &[]).unwrap();
        assert_eq!(chosen.roots, [false, false]);
        assert_eq!(chosen.parts, [false, false]);
        assert_eq!(chosen.lent, [false, false]);
        assert_eq!(chosen.files, [false]);
        assert_eq!(chosen.blocked.len(), 2);
        assert!(chosen.blocked[0].1.contains("kind=owner"));
        assert!(chosen.blocked[1].1.contains("kind=site file=b.hirsel"));
    }
}

//! How a release std side is kept in its store: its record, its parts'
//! bitcode and objects by part key, and its lent bodies by content. A
//! prebuilt side's objects, which its record names by content, and every
//! side's lent bodies are each one Zstandard frame that records its content
//! size.
use super::*;
use hirsel_core_ids::encoding::read_fixed_prefix;

/// The level a release std's frames are written at. Reads cost about the
/// same at every level; higher ones shrink a prebuilt std by a few percent
/// for minutes more to publish it.
const LEVEL: i32 = 9;

/// The most bytes one release std frame holds: a frame recording more is
/// refused before anything is reserved for it, and a side whose lent bodies
/// or object would be more is refused when it is published.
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

pub(super) fn object_frame(object: &NativeObject) -> io::Result<Vec<u8>> {
    compress(&encode(object)?)
}

pub(super) fn put_prebuilt_object(
    store: &Store,
    frame: &[u8],
    adjacency: Adjacency,
) -> io::Result<PartObject> {
    Ok(PartObject {
        frame: store.put_blob(frame)?,
        length: frame.len() as u64,
        adjacency,
    })
}

/// An installed part's object, read and checked against its record: a frame
/// missing, of another length or not an object is refused.
pub(super) fn read_prebuilt_object(store: &Store, object: &PartObject) -> io::Result<NativeObject> {
    let invalid = |what: &str| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("installed release std object {what}"),
        )
    };
    let frame = store
        .get_blob(object.frame)?
        .ok_or_else(|| invalid("is missing"))?;
    if frame.len() as u64 != object.length {
        return Err(invalid("has another length than its record"));
    }
    decode(&decompress(&frame)?).ok_or_else(|| invalid("is not an object"))
}

/// The record under `key`, or none when the store holds none. A record
/// present but undecodable, of another schema or unsound is refused.
pub(super) fn load_record(
    store: &Store,
    key: ContentHash,
    kin: ContentHash,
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
    let (schema, _) = read_fixed_prefix::<u32>(&bytes).map_err(|_| invalid("is empty"))?;
    if schema != STD_SCHEMA {
        return Err(invalid(&format!("has schema {schema}, not {STD_SCHEMA}")));
    }
    let record = decode::<StdRecord>(&bytes).ok_or_else(|| invalid("does not decode"))?;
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
    fn a_prebuilt_frame_recording_past_the_limit_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::cas(dir.path()).unwrap();
        let forged = hirsel_zstd::forged_frame(1 << 40);
        let adjacency = Adjacency {
            defined: Vec::new(),
            referenced: Vec::new(),
        };
        let object = put_prebuilt_object(&store, &forged, adjacency).unwrap();
        let refused = read_prebuilt_object(&store, &object).err().unwrap();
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
    let chosen = selection::Selection {
        lent,
        ..selection::Selection::whole(&record)
    };
    side(vec![(store, key, record, chosen)], key, 0).map_err(io::Error::other)
}

//! A Packed image's grant-free Describe runs its admitted Serve entry with
//! Describe launch metadata over a read-only view of the admitted release.
//! Only the bodies the operation reaches are decoded and joined.
use super::*;
use crate::AssemblyRecord;
use crate::code_admission::{
    BodySource, ExportClosure, ReleaseLease, RuntimeRelease, limits, packed,
};
use crate::test_eval::Evaluated;
use hirsel_core_eval::{EntryObservations, Nans, Outcome};
use hirsel_core_ids::encoding::{read_compact_prefix, write_compact};
use hirsel_core_ids::launch::Metadata;
use hirsel_core_ir::Callee;
use hirsel_core_ir::normal::PackedClosure;
use hirsel_core_ir::release_recipe::{BodyRef, ObjectRef, Recipe};
use hirsel_core_layout::{Layout, Tag, case_of};
use hirsel_core_materialize::{Join, PreparedUnit};
use std::collections::HashMap;
use std::io::{self, Read, Write};

/// The product a locally admitted release's Describe launch binds.
pub enum DescribeProduct {
    Packed(ContentHash),
    Executable(ContentHash),
}

impl VerifiedRelease {
    /// A Describe view over this locally admitted release. The caller has
    /// checked the bound product against the release.
    pub fn describe_view(mut self, product: DescribeProduct) -> Result<DescribeView, NativeStop> {
        let (digest, revision) = match product {
            DescribeProduct::Packed(digest) => {
                let recipe = self
                    .serving_recipe()?
                    .ok_or_else(|| NativeStop::Entry("the release is no Place".into()))?;
                (digest, recipe.factory.revision)
            }
            DescribeProduct::Executable(digest) => {
                let serve = self.recipe().serve().expect("verified Serve");
                (digest, hirsel_core_ir::code_revision(serve.address))
            }
        };
        let export_index = self
            .recipe()
            .exports
            .iter()
            .position(|export| export.is_serve())
            .expect("verified Serve");
        let root = self.root();
        let recipe = self.recipe().clone();
        let source = self.source();
        let export = self.project(export_index, true, drop);
        let parts = ViewParts::new(root, &recipe, &export)?;
        Ok(parts.bind(source, recipe.packs, digest, revision))
    }
}

/// Counts what one Describe evaluation read from its view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct DescribeWork {
    pub(crate) indexed: usize,
    pub(crate) packs: usize,
    pub(crate) joined: usize,
    pub(crate) evaluations: usize,
}

trait MemberView {
    fn progress(&self, _phase: &'static str, _joined: usize, _evaluations: usize) {}
    fn indexed(&self) -> usize;
    fn packs(&self) -> usize;
    fn load(&mut self, symbol: &ContentHash) -> Result<Option<(Identity, Module)>, NativeStop>;
}

struct Operation<'a> {
    entry: &'a Identity,
    decl: &'a EntryDecl,
    limit: u64,
    revisions: &'a hirsel_core_eval::Revisions,
    launch: &'a Metadata,
}

impl Operation<'_> {
    /// Preparation predicts the order of member reads. Every body still comes
    /// from this view, and only this grant-free evaluation supplies the answer.
    fn evaluate(
        &self,
        view: &mut impl MemberView,
        prepared: &[[u8; 32]],
    ) -> Result<(Evaluated, DescribeWork), NativeStop> {
        let _phase = crate::meter::trace::span("packed Describe evaluation");
        view.progress("entry", 0, 0);
        let entry = self.entry.digest();
        let (identity, module) = view
            .load(&entry)?
            .filter(|(identity, _)| identity == self.entry)
            .ok_or_else(|| NativeStop::Entry("the Describe entry is absent".into()))?;
        let result = result_layout(self.entry, self.decl, &module)?;
        let mut join = Join::new(self.entry);
        let mut cache = normal::AbiClosureCache::default();
        let unit = PreparedUnit::new(&identity, Cow::Owned(module), FuncId(0), &mut cache);
        join.add_prepared(unit).map_err(NativeStop::Entry)?;
        let mut held = BTreeSet::from([entry]);
        let mut work = DescribeWork {
            indexed: view.indexed(),
            ..DescribeWork::default()
        };
        if let Some((first, rest)) = prepared.split_first() {
            if *first != entry.0 {
                return Err(NativeStop::Entry("wrong prepared Describe entry".into()));
            }
            view.progress("preload", 1, 0);
            for &hash in rest {
                let symbol = ContentHash(hash);
                if !held.insert(symbol) {
                    return Err(NativeStop::Entry(
                        "duplicate prepared Describe member".into(),
                    ));
                }
                let (identity, module) = view.load(&symbol)?.ok_or_else(|| {
                    NativeStop::Entry(
                        "prepared Describe member outside the admitted release".into(),
                    )
                })?;
                let unit = PreparedUnit::new(&identity, Cow::Owned(module), FuncId(0), &mut cache);
                join.add_prepared(unit).map_err(NativeStop::Entry)?;
            }
        }
        loop {
            work.evaluations += 1;
            let sample = work.evaluations.is_power_of_two();
            if sample {
                view.progress("snapshot", held.len(), work.evaluations);
            }
            let (module, function) = if prepared.is_empty() {
                join.snapshot()
            } else {
                std::mem::replace(&mut join, Join::new(self.entry)).finish()
            }
            .map_err(NativeStop::Entry)?;
            if sample {
                view.progress("evaluate", held.len(), work.evaluations);
            }
            let absent = match evaluate_description(
                module,
                function,
                &result,
                self.limit,
                self.revisions,
                self.launch,
            ) {
                Err(_) if !prepared.is_empty() => {
                    return Err(NativeStop::Entry("incomplete prepared Describe".into()));
                }
                Err(absent) => absent,
                Ok(evaluated) => {
                    view.progress("result", held.len(), work.evaluations);
                    work.joined = held.len();
                    work.packs = view.packs();
                    let trace = crate::meter::trace::count;
                    trace("Describe members indexed", work.indexed as u64);
                    trace("Describe packs decoded", work.packs as u64);
                    trace("Describe members joined", work.joined as u64);
                    trace("Describe evaluations", work.evaluations as u64);
                    return Ok((evaluated, work));
                }
            };
            if sample {
                view.progress("load", held.len(), work.evaluations);
            }
            let missing = join
                .symbols()
                .find_map(|(id, symbol)| (id == absent).then_some(symbol))
                .expect("joined function has a symbol");
            let mut queue = vec![missing];
            let before = held.len();
            while let Some(symbol) = queue.pop() {
                if !held.insert(symbol) {
                    continue;
                }
                let (identity, module) = view.load(&symbol)?.ok_or_else(|| {
                    NativeStop::Entry(
                        "the Describe operation reached code outside the admitted release".into(),
                    )
                })?;
                let mut callees = Vec::new();
                if let Some(body) = &module.functions[0].body {
                    for call in &body.calls {
                        if let Callee::Direct(callee) = call.callee
                            && module.functions[callee.index()].body.is_none()
                        {
                            callees.push(callee);
                        }
                    }
                }
                let unit = PreparedUnit::new(&identity, Cow::Owned(module), FuncId(0), &mut cache);
                queue.extend(callees.into_iter().map(|f| unit.symbols()[f.index()]));
                join.add_prepared(unit).map_err(NativeStop::Entry)?;
            }
            if held.len() == before {
                return Err(NativeStop::Entry(
                    "the Describe operation reached a body it already joined".into(),
                ));
            }
        }
    }
}

/// The operation metadata the admitting side sends first. The inspector
/// requests member bodies only as the operation reaches them.
#[derive(serde::Serialize, serde::Deserialize)]
struct DescribeHeader {
    root: ContentHash,
    digest: ContentHash,
    target: String,
    n_place: u64,
    revision: ContentHash,
    limit: u64,
    entry: Identity,
    decl: EntryDecl,
    revisions: hirsel_core_eval::Revisions,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum DescribeRequest {
    Member(ContentHash),
    Pack(ContentHash),
    Preparation,
}

type Constants = Vec<(hirsel_core_ids::DefPath, Arc<hirsel_core_ir::StaticValue>)>;
type MemberReply = Option<(Identity, Constants, ObjectRef, Option<ObjectRef>, Vec<u8>)>;

/// Reads served to one inspector: member records and shared pack frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DescribeReads {
    pub members: u64,
    pub packs: u64,
}

/// A read-only view of one admitted release for a bounded inspector. It
/// answers only for the release's own members.
pub struct DescribeView {
    source: Arc<BodySource>,
    packs: Vec<ObjectRef>,
    header: Vec<u8>,
    members: HashMap<ContentHash, (Identity, BodyRef, Constants)>,
    served: BTreeSet<ContentHash>,
    preparation: Vec<u8>,
    order: Vec<[u8; 32]>,
    reads: DescribeReads,
}

struct ViewParts {
    header: DescribeHeader,
    members: HashMap<ContentHash, (Identity, BodyRef, Constants)>,
}

impl ViewParts {
    fn new<M>(
        root: ContentHash,
        recipe: &Recipe,
        export: &ExportClosure<M>,
    ) -> Result<Self, NativeStop> {
        let entry = recipe.serve().expect("admitted Serve").identity.clone();
        let parameters = export
            .units
            .get(&entry)
            .and_then(|unit| unit.annex.1.clone())
            .ok_or_else(|| NativeStop::Entry("Serve lacks startup parameters".into()))?;
        Ok(Self {
            header: DescribeHeader {
                root,
                digest: ContentHash::default(),
                target: recipe.launch.target.clone(),
                n_place: recipe.launch.n_place,
                revision: ContentHash::default(),
                limit: recipe.launch.root_limit,
                decl: EntryDecl {
                    unit: false,
                    exit: true,
                    parameters,
                    error: None,
                },
                entry,
                revisions: export
                    .addresses
                    .iter()
                    .map(|(id, at)| (id.digest(), hirsel_core_ir::code_revision(*at)))
                    .collect(),
            },
            members: export
                .units
                .iter()
                .map(|(id, unit)| (id.digest(), (id.clone(), unit.code, unit.values.clone())))
                .collect(),
        })
    }

    fn bind(
        mut self,
        source: Arc<BodySource>,
        packs: Vec<ObjectRef>,
        digest: ContentHash,
        revision: ContentHash,
    ) -> DescribeView {
        self.header.digest = digest;
        self.header.revision = revision;
        let mut header = Vec::new();
        write_compact(&mut header, &self.header).expect("in-memory header");
        DescribeView {
            source,
            packs,
            header,
            members: self.members,
            served: BTreeSet::new(),
            preparation: Vec::new(),
            order: Vec::new(),
            reads: DescribeReads::default(),
        }
    }
}

impl RuntimeRelease {
    /// Bind a Describe view of the packed assembly to this admitted release
    /// under its lease. No body or pack is read until the inspector asks.
    pub fn describe_view(
        &self,
        lease: &ReleaseLease<'_>,
        record: &AssemblyRecord,
        module: &std::fs::File,
    ) -> Result<DescribeView, NativeStop> {
        let (head, digest) = hirsel_mod::named(module)
            .map_err(|why| NativeStop::Entry(format!("module: {why:?}")))?;
        if !record.packed
            || record.recipe != self.root()
            || lease.root() != self.root()
            || record.recipe_len != self.recipe_bytes().len() as u64
            || head.coreir != self.root()
            || digest != record.digest
        {
            return Err(NativeStop::Entry(
                "the packed assembly does not match the admitted release".into(),
            ));
        }
        let place = self
            .closure
            .place
            .as_ref()
            .ok_or_else(|| NativeStop::Entry("the release is no Place".into()))?;
        let parts = ViewParts::new(self.root(), self.recipe(), &self.closure.export)?;
        let packs = self.recipe().packs.clone();
        let source = Arc::new(crate::code_admission::body_source(
            lease.reservation(),
            &packs,
        ));
        Ok(parts.bind(source, packs, digest, place.recipe.factory.revision))
    }

    /// Prepare a Describe view for a dedicated executable whose digest is
    /// known only after this release is consumed. The view reads under the
    /// same lease, which must outlive it.
    pub fn describe_executable(
        &self,
        lease: &ReleaseLease<'_>,
    ) -> Result<impl FnOnce(ContentHash) -> DescribeView + use<>, NativeStop> {
        if lease.root() != self.root() {
            return Err(NativeStop::Entry(
                "the lease does not hold the admitted release".into(),
            ));
        }
        let parts = ViewParts::new(self.root(), self.recipe(), &self.closure.export)?;
        let packs = self.recipe().packs.clone();
        let source = Arc::new(crate::code_admission::body_source(
            lease.reservation(),
            &packs,
        ));
        let serve = self.recipe().serve().expect("admitted Serve");
        let revision = hirsel_core_ir::code_revision(serve.address);
        Ok(move |digest| parts.bind(source, packs, digest, revision))
    }
}

impl DescribeView {
    pub fn header(&self) -> &[u8] {
        &self.header
    }

    pub fn member_limit(&self) -> usize {
        self.members.len()
    }

    pub fn preload(&mut self, members: &[[u8; 32]]) -> Result<(), NativeStop> {
        if members.is_empty() || members.len() > self.member_limit() {
            return Err(NativeStop::Entry(
                "invalid prepared Describe member count".into(),
            ));
        }
        self.preparation = members.as_flattened().to_vec();
        Ok(())
    }

    pub fn into_member_order(self) -> Vec<[u8; 32]> {
        self.order
    }

    pub fn reads(&self) -> DescribeReads {
        self.reads
    }

    /// Answer one inspector request. A pack frame is served only for a pack
    /// that holds a member already answered.
    pub fn answer(&mut self, request: &[u8]) -> Result<Vec<u8>, NativeStop> {
        let (request, rest): (DescribeRequest, _) = read_compact_prefix(request)?;
        if !rest.is_empty() {
            return Err(NativeStop::Entry("trailing Describe request".into()));
        }
        let mut out = Vec::new();
        match request {
            DescribeRequest::Preparation => out = std::mem::take(&mut self.preparation),
            DescribeRequest::Member(symbol) => {
                if self.order.len() >= self.member_limit() {
                    return Err(NativeStop::Entry(
                        "too many Describe member requests".into(),
                    ));
                }
                self.order.push(symbol.0);
                self.reads.members += 1;
                let reply: MemberReply = match self.members.get(&symbol) {
                    None => None,
                    Some((identity, code, values)) => {
                        let pack = code.pack.map(|index| self.packs[index as usize]);
                        let loose = match pack {
                            Some(pack) => {
                                self.served.insert(pack.hash);
                                Vec::new()
                            }
                            None => self.source.read_verified(ObjectKind::Body, &code.body)?,
                        };
                        Some((identity.clone(), values.clone(), code.body, pack, loose))
                    }
                };
                write_compact(&mut out, &reply)?;
            }
            DescribeRequest::Pack(hash) => {
                if !self.served.contains(&hash) {
                    return Err(NativeStop::Entry(
                        "the Describe inspector asked for a pack it holds no member of".into(),
                    ));
                }
                self.reads.packs += 1;
                let pack = *self
                    .packs
                    .iter()
                    .find(|pack| pack.hash == hash)
                    .expect("admitted pack");
                // Admission already checked each member against this content-addressed pack.
                out = self.source.read_verified(ObjectKind::Body, &pack)?;
            }
        }
        Ok(out)
    }

    /// Serve the header and then one reply per length-framed request until
    /// the inspector closes the stream.
    pub fn serve(
        &mut self,
        mut stream: impl Read + Write,
        mut checkpoint: impl FnMut() -> io::Result<()>,
    ) -> Result<DescribeReads, NativeStop> {
        let _phase = crate::meter::trace::span("packed Describe view");
        checkpoint()?;
        write_frame(&mut stream, &self.header)?;
        loop {
            let mut len = [0; 4];
            match stream.read_exact(&mut len) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => break,
                Err(error) => return Err(error.into()),
            }
            let len = u32::from_le_bytes(len) as usize;
            if len > MAX_REQUEST {
                return Err(NativeStop::Entry("oversized Describe request".into()));
            }
            let mut request = vec![0; len];
            stream.read_exact(&mut request)?;
            checkpoint()?;
            let reply = self.answer(&request)?;
            write_frame(&mut stream, &reply)?;
        }
        let reads = self.reads;
        let trace = crate::meter::trace::count;
        trace("Describe member reads", reads.members);
        trace("Describe pack reads", reads.packs);
        Ok(reads)
    }
}

const MAX_REQUEST: usize = 1 << 10;

fn write_frame(stream: &mut impl Write, bytes: &[u8]) -> io::Result<()> {
    let len = u32::try_from(bytes.len()).map_err(io::Error::other)?;
    stream.write_all(&len.to_le_bytes())?;
    stream.write_all(bytes)?;
    stream.flush()
}

/// The inspector's side of a Describe view: one request, one reply.
pub trait DescribeReader {
    fn progress(&self, _phase: &'static str, _joined: usize, _evaluations: usize) {}
    fn ask(&mut self, request: &[u8]) -> io::Result<Vec<u8>>;
}

impl DescribeReader for DescribeView {
    fn ask(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.answer(request).map_err(io::Error::other)
    }
}

/// Length-framed transport matching [`DescribeView::serve`].
pub struct StreamReader<S> {
    stream: S,
    max_frame: u64,
    trace: Option<(std::fs::File, std::time::Instant)>,
}

impl<S: Read + Write> StreamReader<S> {
    pub fn new(stream: S, max_frame: u64) -> Self {
        Self {
            stream,
            max_frame,
            trace: None,
        }
    }

    pub fn trace_to(&mut self, output: std::fs::File) {
        self.trace = Some((output, std::time::Instant::now()));
        self.progress("header", 0, 0);
    }

    pub fn header(&mut self) -> io::Result<Vec<u8>> {
        self.frame()
    }

    fn frame(&mut self) -> io::Result<Vec<u8>> {
        let mut len = [0; 4];
        self.stream.read_exact(&mut len)?;
        let len = u32::from_le_bytes(len);
        if u64::from(len) > self.max_frame {
            return Err(io::Error::from_raw_os_error(libc::EFBIG));
        }
        let mut bytes = vec![0; len as usize];
        self.stream.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

impl<S: Read + Write> DescribeReader for StreamReader<S> {
    fn progress(&self, phase: &'static str, joined: usize, evaluations: usize) {
        if let Some((output, start)) = &self.trace {
            let mut output = output;
            let pid = std::process::id();
            let elapsed = start.elapsed().as_millis();
            let data =
                hirsel_guard::data_used().map_or_else(|| "unknown".to_owned(), |n| n.to_string());
            let line = format!(
                "hirsel-describe phase={phase} pid={pid} elapsed_ms={elapsed} joined={joined} evaluations={evaluations} vm_data_bytes={data}\n"
            );
            let _ = output.write_all(line.as_bytes());
        }
    }

    fn ask(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        write_frame(&mut self.stream, request)?;
        self.frame()
    }
}

/// Run Describe, or Preview with its input, as the bounded inspector. The
/// inspector holds no store and no grant; every body comes through `reader`.
pub fn evaluate_packed_describe(
    header: &[u8],
    root: ContentHash,
    digest: ContentHash,
    preview: Option<Vec<u8>>,
    reader: &mut impl DescribeReader,
) -> Result<Evaluated, NativeStop> {
    Ok(evaluate_view(header, root, digest, preview, reader)?.0)
}

fn evaluate_view(
    header: &[u8],
    root: ContentHash,
    digest: ContentHash,
    preview: Option<Vec<u8>>,
    reader: &mut impl DescribeReader,
) -> Result<(Evaluated, DescribeWork), NativeStop> {
    let (header, rest): (DescribeHeader, _) = read_compact_prefix(header)?;
    if !rest.is_empty() {
        return Err(NativeStop::Entry("trailing Describe input".into()));
    }
    if header.root != root || header.digest != digest {
        return Err(NativeStop::Entry(
            "the Describe input names a different packed assembly".into(),
        ));
    }
    let mut launch = Metadata::embedded(Some(digest.0), &header.target, header.n_place, true)
        .with_launch_identity(Some(header.revision.0), true);
    if let Some(input) = preview {
        if input.len() as u64 > header.n_place {
            return Err(io::Error::from_raw_os_error(libc::EFBIG).into());
        }
        launch = launch.with_preview(input);
    }
    let mut request = Vec::new();
    write_compact(&mut request, &DescribeRequest::Preparation)?;
    let preparation = reader.ask(&request)?;
    let (prepared, tail) = preparation.as_chunks::<32>();
    if !tail.is_empty() {
        return Err(NativeStop::Entry("truncated prepared Describe".into()));
    }
    let mut view = ReaderView {
        reader,
        frames: HashMap::new(),
        active: None,
        members: 0,
    };
    Operation {
        entry: &header.entry,
        decl: &header.decl,
        limit: header.limit,
        revisions: &header.revisions,
        launch: &launch,
    }
    .evaluate(&mut view, prepared)
}

struct ReaderView<'r, R> {
    reader: &'r mut R,
    // Keep each admitted frame for non-adjacent requests, but expand only
    // the current pack. Most of its bodies never participate in Describe.
    frames: HashMap<ContentHash, Vec<u8>>,
    active: Option<(ContentHash, PackedClosure)>,
    members: usize,
}

impl<R: DescribeReader> MemberView for ReaderView<'_, R> {
    fn progress(&self, phase: &'static str, joined: usize, evaluations: usize) {
        self.reader.progress(phase, joined, evaluations);
    }
    fn indexed(&self) -> usize {
        self.members
    }
    fn packs(&self) -> usize {
        self.frames.len()
    }
    fn load(&mut self, symbol: &ContentHash) -> Result<Option<(Identity, Module)>, NativeStop> {
        let mut request = Vec::new();
        write_compact(&mut request, &DescribeRequest::Member(*symbol))?;
        let reply = self.reader.ask(&request)?;
        self.members += 1;
        let (reply, rest): (MemberReply, _) = read_compact_prefix(&reply)?;
        if !rest.is_empty() {
            return Err(NativeStop::Entry("trailing Describe reply".into()));
        }
        let Some((identity, values, body, pack, loose)) = reply else {
            return Ok(None);
        };
        if identity.digest() != *symbol {
            return Err(NativeStop::Entry(
                "the Describe view answered a different member".into(),
            ));
        }
        let mut module = match pack {
            None => {
                if loose.len() as u64 != body.len || ObjectKind::Body.hash(&loose) != body.hash {
                    return Err(NativeStop::Entry(
                        "the Describe member does not match its body".into(),
                    ));
                }
                normal::assembly_module(&loose)
            }
            Some(pack) => {
                if self
                    .active
                    .as_ref()
                    .is_none_or(|(hash, _)| *hash != pack.hash)
                {
                    self.active = None;
                    let frame = match self.frames.entry(pack.hash) {
                        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
                        std::collections::hash_map::Entry::Vacant(entry) => {
                            let mut request = Vec::new();
                            write_compact(&mut request, &DescribeRequest::Pack(pack.hash))?;
                            entry.insert(self.reader.ask(&request)?)
                        }
                    };
                    if frame.len() as u64 != pack.len {
                        return Err(NativeStop::Entry(
                            "the Describe pack does not match its length".into(),
                        ));
                    }
                    // unbounded-ok: the inspector runs under a process memory limit
                    // and the admitting side verified this content-addressed pack.
                    let budget = limits::local_budget();
                    let decoded = packed::decode_pack(frame, pack.hash, &budget.debit())?;
                    self.active = Some((pack.hash, decoded));
                }
                let (_, decoded) = self.active.as_ref().expect("active Describe pack");
                let entry = decoded.find_body(body.hash).ok_or_else(|| {
                    NativeStop::Entry("the Describe member is absent from its pack".into())
                })?;
                decoded.unpack_module(entry).map_err(AdmissionError::from)?
            }
        };
        hirsel_code_admission::bind_module_constants(&mut module, &values);
        Ok(Some((identity, module)))
    }
}

struct ResultLayout {
    size: usize,
    tag: Tag,
    exit: usize,
    grants: usize,
}

fn result_layout(
    entry: &Identity,
    decl: &EntryDecl,
    module: &Module,
) -> Result<ResultLayout, NativeStop> {
    let (abi, _) = crate::native::bound_entry_abi(decl, &entry.definition, module, FuncId(0))
        .map_err(NativeStop::Entry)?;
    let Layout::Fixed(layout) = abi.recipe.layout else {
        return Err(NativeStop::Entry("Serve result has no fixed layout".into()));
    };
    let (Some(tag), Some(exit)) = (layout.tag, abi.exit_offset) else {
        return Err(NativeStop::Entry(
            "Serve must return Result[(), Exit]".into(),
        ));
    };
    Ok(ResultLayout {
        size: layout.size as usize,
        tag,
        exit: exit as usize,
        grants: decl.parameters.len(),
    })
}

fn evaluate_description(
    module: Module,
    function: FuncId,
    layout: &ResultLayout,
    limit: u64,
    revisions: &hirsel_core_eval::Revisions,
    launch: &Metadata,
) -> Result<Evaluated, FuncId> {
    let ResultLayout {
        size,
        tag,
        exit,
        grants,
    } = layout;
    let mut result = vec![0; *size];
    let grants = vec![0; *grants];
    let (report, _) = hirsel_core_eval::run_entry_with_grants(
        Cow::Owned(module),
        function,
        &grants,
        limit,
        Nans::Canonical,
        Some(&mut result),
        u64::MAX,
        revisions,
        EntryObservations {
            events: false,
            cleanup_trace: false,
        },
        &[],
        Some(launch),
        None,
        None,
        Default::default(),
    );
    if let (Outcome::Stopped("AbsentBody"), Some(absent)) = (&report.outcome, report.absent) {
        return Err(absent);
    }
    let mut stderr = report.stderr;
    let status = match report.outcome {
        Outcome::Returned(_) => {
            let mut word = [0; 8];
            let width = tag.width as usize;
            let at = tag.offset as usize;
            word[..width].copy_from_slice(&result[at..at + width]);
            if case_of(tag, u64::from_le_bytes(word)) == 0 {
                0
            } else {
                match result[*exit] {
                    status @ 1..=100 => i32::from(status),
                    _ => 1,
                }
            }
        }
        Outcome::Failed(_) => {
            for head in report.heads {
                stderr.extend_from_slice(head.as_bytes());
                stderr.push(b'\n');
            }
            101
        }
        Outcome::Stopped(_) => 102,
    };
    Ok(Evaluated {
        status,
        stdout: report.stdout,
        stderr,
        timed_out: false,
        wall_time: std::time::Duration::ZERO,
        outcome_record: None,
    })
}

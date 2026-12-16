use super::super::object_product::Spool;
use super::*;
use crate::remote::{Remote, build};
use hirsel_core_ids::{CodegenProfile, CompilerIdentity};
use hirsel_core_ir::{RevisionRoot, debug_bundle::DebugRows, source::NativeObject};
use std::sync::Mutex;

#[derive(Serialize, Deserialize)]
struct Plan {
    target: String,
    profile: CodegenProfile,
    llvm: ContentHash,
    runtime: ContentHash,
    std: ContentHash,
    lent: Vec<ContentHash>,
    entry: FuncId,
    entered: Vec<Identity>,
    closed: bool,
    teardown: bool,
    bound: usize,
}

pub(super) struct Worker<'a> {
    keys: &'a [ContentHash],
    completed: Mutex<Batch>,
}

#[derive(Default)]
struct Batch {
    bytes: usize,
    records: BTreeMap<ContentHash, Vec<u8>>,
}

pub(super) enum Piece {
    Ready(Parts, Vec<Held>),
    Missing(ContentHash),
    Omitted,
}

pub(super) struct Dispatch<'a> {
    remote: Option<&'a Remote>,
    worker: Option<&'a Worker<'a>>,
    input: Option<io::Result<Vec<u8>>>,
    compiler: CompilerIdentity,
    cursors: bool,
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn eligible(options: &NativeOptions) -> bool {
    options.llvm_release()
        && options.output_kind == OutputKind::Executable
        && options.target == crate::host::HOST_TARGET.triple()
        && options.coverage.is_none()
        && options.foreign_grants.is_empty()
        && !options.capture
        && !options.recording
        && !options.profiling
        && options.replay.is_none()
        && options.logical_charge_report.is_none()
        && !DevDiag::LlvmPrintedOracle.is_set()
}

pub(super) fn check(options: &NativeOptions) -> Result<(), NativeStop> {
    if options
        .remote
        .as_ref()
        .is_some_and(|r| r.executor().is_some())
        && !eligible(options)
    {
        return Err(NativeStop::Entry(
            "remote compilation requires an ordinary host LLVM release executable".into(),
        ));
    }
    Ok(())
}

#[derive(Default)]
struct Evidence(Vec<u8>);

impl io::Write for Evidence {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() > build::INPUT - self.0.len() {
            return Err(invalid(
                "remote release input exceeds the expanded byte limit",
            ));
        }
        self.0.extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> Dispatch<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        options: &'a NativeOptions,
        module: &Module,
        entry: FuncId,
        entered: &[Identity],
        closed: bool,
        runtime: ContentHash,
        std: &StdSide,
        worker: Option<&'a Worker<'a>>,
    ) -> Self {
        let cursors = hirsel_core_ir::paired_work::uses_cursors(module);
        let remote = options
            .remote
            .as_deref()
            .filter(|_| eligible(options) && !cursors);
        // Whole-program conclusions such as may_fail cannot be checked from
        // projected declarations. Send their common evidence once per batch.
        let input = remote.and_then(Remote::executor).map(|_| {
            if module.law_reach.is_some()
                || module
                    .functions
                    .iter()
                    .filter_map(|f| f.body.as_ref())
                    .any(|b| !b.parked_returns.is_empty())
            {
                return Err(invalid("unsupported remote release input"));
            }
            let plan = Plan {
                target: options.target.clone(),
                profile: options.codegen,
                llvm: crate::tool_inputs::llvm_library()?,
                runtime,
                std: std.key,
                lent: std.lent.iter().map(|(_, b)| b.address).collect(),
                entry,
                entered: entered.to_vec(),
                closed,
                teardown: options.store_teardown,
                bound: partition_bound(false),
            };
            let mut input = Evidence::default();
            encoding::write_compact(
                &mut input,
                &(
                    &plan,
                    module,
                    &module.descriptor_revisions,
                    DebugRows::of(module),
                ),
            )?;
            hirsel_zstd::encode(&input.0, 3)
        });
        Self {
            remote,
            worker,
            input,
            compiler: options.compiler,
            cursors: cursors
                && worker.is_none()
                && options
                    .remote
                    .as_ref()
                    .is_some_and(|r| r.executor().is_some()),
        }
    }

    pub(super) fn lookup(
        &self,
        store: &Store,
        spool: &Spool,
        key: ContentHash,
    ) -> io::Result<Option<Piece>> {
        if let Some(worker) = self.worker {
            return Ok(worker
                .keys
                .binary_search(&key)
                .is_err()
                .then_some(Piece::Omitted));
        }
        if self.cursors {
            return Err(invalid(
                "remote compilation cannot build this program: it counts work with core cursors, \
                 whose authority a builder cannot reconstruct, and its release partitions are not \
                 in the cache",
            ));
        }
        let Some(remote) = self.remote else {
            return Ok(None);
        };
        if let Some(bytes) = remote.partition(store, key)? {
            return stage(store, spool, key, &bytes).map(Some);
        }
        Ok(self.input.is_some().then_some(Piece::Missing(key)))
    }

    pub(super) fn generated(
        &self,
        key: ContentHash,
        record: Parts,
        held: Vec<Held>,
    ) -> io::Result<Piece> {
        if let Some(worker) = self.worker {
            let bytes = pack(key, &record, &held)?;
            let mut out = worker.completed.lock().unwrap();
            let remaining = build::RESULT - 32 - 4 * worker.keys.len();
            out.bytes += bytes.len();
            if out.bytes > remaining {
                return Err(invalid("remote build result exceeds its byte limit"));
            }
            if out.records.insert(key, bytes).is_some() {
                return Err(invalid("duplicate release partition"));
            }
            return Ok(Piece::Omitted);
        }
        Ok(Piece::Ready(record, held))
    }

    pub(super) fn finish(
        self,
        store: &Store,
        spool: &Spool,
        pieces: Vec<Piece>,
    ) -> io::Result<(Parts, Vec<Held>)> {
        let keys = pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Missing(k) => Some(*k),
                _ => None,
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if !keys.is_empty() {
            let remote = self
                .remote
                .expect("a missed remote partition has a session");
            let input = self.input.expect("a remote miss has inputs")?;
            let request = build::request(self.compiler, &keys, &input)?;
            drop(input);
            remote
                .executor()
                .expect("a remote miss has an executor")
                .execute(&request)?;
            remote.refresh_partitions()?;
        }
        let mut joined = Joined::default();
        for piece in pieces {
            let piece = match piece {
                Piece::Missing(key) => {
                    let bytes = self.remote.unwrap().partition(store, key)?.ok_or_else(|| {
                        invalid("builder did not publish the requested partition")
                    })?;
                    stage(store, spool, key, &bytes)?
                }
                ready => ready,
            };
            match piece {
                Piece::Ready(record, held) => joined.add(record, held),
                Piece::Omitted if self.worker.is_some() => (),
                _ => return Err(invalid("incomplete remote release")),
            }
        }
        Ok(joined.finish())
    }
}

fn pack(key: ContentHash, record: &Parts, held: &[Held]) -> io::Result<Vec<u8>> {
    let objects = held
        .iter()
        .map(|part| {
            Ok(NativeObject {
                bytes: part.range.read()?,
                debug: part.debug.as_ref().map(|d| d.debug()).transpose()?,
                coverage: None,
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    let mut bytes = key.0.to_vec();
    encoding::write_fixed_vec(&mut bytes, &(record, objects))?;
    Ok(bytes)
}

fn stage(store: &Store, spool: &Spool, key: ContentHash, bytes: &[u8]) -> io::Result<Piece> {
    let payload = bytes
        .strip_prefix(&key.0)
        .ok_or_else(|| invalid("remote partition key mismatch"))?;
    let (record, objects): (Parts, Vec<NativeObject>) = encoding::read_fixed(payload)?;
    if record.schema != parts::PARTS_SCHEMA || record.parts.len() != objects.len() {
        return Err(invalid("invalid remote partition metadata"));
    }
    let held = record
        .parts
        .iter()
        .zip(objects)
        .map(|(&key, object)| {
            if object.bytes.is_empty() {
                return Err(invalid("empty remote object"));
            }
            let bare = store.put_blob(&object.bytes)?;
            Held::stage(spool, key, bare, object, false)
        })
        .collect::<io::Result<Vec<_>>>()?;
    Ok(Piece::Ready(record, held))
}

pub(crate) fn compile(
    compiler: CompilerIdentity,
    keys: &[ContentHash],
    body: &[u8],
) -> io::Result<BTreeMap<ContentHash, Vec<u8>>> {
    let bytes = hirsel_zstd::decode_bounded(body, build::INPUT)?;
    let (plan, mut module, revisions, debug): (
        Plan,
        Module,
        BTreeMap<FuncId, RevisionRoot>,
        Vec<DebugRows>,
    ) = encoding::read_compact(&bytes)?;
    drop(bytes);
    if plan.target != crate::host::HOST_TARGET.triple()
        || !plan.profile.optimized()
        || plan.llvm != crate::tool_inputs::llvm_library()?
        || plan.bound != partition_bound(false)
        || DevDiag::LlvmPrintedOracle.is_set()
    {
        return Err(invalid(
            "incompatible remote compiler, target or partition policy",
        ));
    }
    module.descriptor_revisions = revisions;
    DebugRows::put(&mut module, debug).ok_or_else(|| invalid("invalid remote debug rows"))?;
    hirsel_core_ir::wf::module(&module).map_err(io::Error::other)?;
    if hirsel_core_ir::paired_work::uses_cursors(&module) {
        return Err(invalid("untrusted core work cursor"));
    }
    let entry = module
        .functions
        .get(plan.entry.index())
        .filter(|row| row.body.is_some())
        .ok_or_else(|| invalid("invalid remote entry"))?;
    let instance = module.identity(entry.instance);
    let temp = tempfile::tempdir()?;
    let mut options = NativeOptions::development(
        compiler,
        plan.target,
        PathBuf::new(),
        Link::Driver(PathBuf::new()),
        PathBuf::new(),
        temp.path().to_owned(),
    );
    options.codegen = plan.profile;
    options.backend = Backend::Llvm;
    options.store_teardown = plan.teardown;
    let std = super::super::std_release::build_side(&options, plan.std, &plan.lent)?;
    let store = Store::cas(temp.path())?;
    let spool = Spool::new(&store);
    let worker = Worker {
        keys,
        completed: Mutex::default(),
    };
    emit_release_image(
        &instance,
        &[],
        &[],
        (module, plan.entry),
        &plan.entered,
        &options,
        plan.runtime,
        &store,
        plan.closed,
        &std,
        None,
        &spool,
        Some(&worker),
    )
    .map_err(io::Error::other)?;
    let result = worker.completed.into_inner().unwrap().records;
    if result.len() != keys.len() {
        return Err(invalid(
            "remote build plan differs from the compiler's derived keys",
        ));
    }
    Ok(result)
}

#[cfg(test)]
#[path = "offload_tests.rs"]
mod tests;

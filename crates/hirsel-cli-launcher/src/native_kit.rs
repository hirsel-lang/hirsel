//! The host side of one native kit operation: admit the producer and the
//! target kit independently and publish only verified outputs.
//!
//! Nothing here is reachable from a command, flag or environment variable;
//! public admission of native kits stays closed.

pub mod installed;

use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::batch::{BatchRefusal, BatchRequest, ItemResult, decode_reply};
use hirsel_rt_host::native_kit::{
    AdmittedEdge, BuildEdge, Digest, Kit, KitInput, KitRefusal, Role, Side, admit_edge,
};
use std::io;
use std::path::{Path, PathBuf};

/// The installed native provider for an admitted edge.
pub trait NativeProvider {
    fn call(&mut self, admitted: &AdmittedEdge, request: &[u8]) -> io::Result<Vec<u8>>;
}

/// One native operation over a build edge.
pub struct NativeRun<'a> {
    pub role: Role,
    pub host: Target,
    pub output: Target,
    pub edge: &'a BuildEdge,
    pub request: u64,
    pub sequence: u32,
    pub settings: Digest,
    pub output_limit: u64,
    pub items: Vec<Vec<u8>>,
}

/// What an admitted operation produced.
#[derive(Debug, Eq, PartialEq)]
pub enum NativeOutcome {
    /// The producer pin grants publication: item `i` is `out/item-<i>`.
    Published(Vec<PathBuf>),
    /// No publication grant: the validated outputs, in item order.
    Results(Vec<Vec<u8>>),
}

#[derive(Debug)]
pub enum NativeRunRefusal {
    Kit(KitRefusal),
    Registration(io::Error),
    /// The compiler's standalone writer lays a program out over the target
    /// shell itself; the host never forwards that role to a provider.
    Standalone,
    Provider(io::Error),
    Reply(BatchRefusal),
    Engine {
        index: usize,
        failure: Vec<u8>,
    },
    Publish(io::Error),
}

/// Reopen the authorized kits on each operation.
pub fn run_native_operation(
    run: NativeRun<'_>,
    root: &Path,
    provider: &mut dyn NativeProvider,
    out: &Path,
) -> Result<NativeOutcome, NativeRunRefusal> {
    let kits = installed::read(
        root,
        installed::KitRequest {
            role: run.role,
            host: run.host,
            output: run.output,
            edge: run.edge,
        },
    )
    .map_err(NativeRunRefusal::Registration)?;
    run_with_kits(run, &kits.producer, kits.target.as_ref(), provider, out)
}

pub(crate) fn run_with_kits(
    run: NativeRun<'_>,
    producer: &Kit,
    target: Option<&Kit>,
    provider: &mut dyn NativeProvider,
    out: &Path,
) -> Result<NativeOutcome, NativeRunRefusal> {
    let admitted = admit_edge(run.role, run.host, run.output, run.edge, producer, target)
        .map_err(NativeRunRefusal::Kit)?;
    if admitted.role == (Role::DirectLayout { standalone: true }) {
        return Err(NativeRunRefusal::Standalone);
    }
    let request = BatchRequest {
        operation: run.role.operation(),
        request: run.request,
        provider_revision: admitted.producer.inputs[&KitInput::Provider],
        target: admitted.output_target(),
        settings: run.settings,
        sequence: run.sequence,
        inputs: admitted.input_digests(),
        output_limit: run.output_limit,
        items: run.items,
    };
    let reply = provider
        .call(&admitted, &request.encode())
        .map_err(NativeRunRefusal::Provider)?;
    let reply = decode_reply(&request, &reply).map_err(NativeRunRefusal::Reply)?;
    let mut outputs = Vec::with_capacity(reply.items.len());
    for (index, item) in reply.items.into_iter().enumerate() {
        match item {
            ItemResult::Output(bytes) => outputs.push(bytes),
            ItemResult::Failure(failure) => {
                return Err(NativeRunRefusal::Engine { index, failure });
            }
        }
    }
    if !admitted.publishes() {
        return Ok(NativeOutcome::Results(outputs));
    }
    publish(out, &outputs)
        .map(NativeOutcome::Published)
        .map_err(NativeRunRefusal::Publish)
}

fn publish(out: &Path, outputs: &[Vec<u8>]) -> io::Result<Vec<PathBuf>> {
    let staged: Vec<(PathBuf, PathBuf)> = (0..outputs.len())
        .map(|index| {
            (
                out.join(format!(".item-{index}.partial")),
                out.join(format!("item-{index}")),
            )
        })
        .collect();
    let written = staged
        .iter()
        .zip(outputs)
        .try_for_each(|((partial, _), bytes)| std::fs::write(partial, bytes));
    let renamed = written.and_then(|()| {
        staged
            .iter()
            .try_for_each(|(partial, final_path)| std::fs::rename(partial, final_path))
    });
    if let Err(error) = renamed {
        for (partial, final_path) in &staged {
            let _ = std::fs::remove_file(partial);
            let _ = std::fs::remove_file(final_path);
        }
        return Err(error);
    }
    Ok(staged
        .into_iter()
        .map(|(_, final_path)| final_path)
        .collect())
}

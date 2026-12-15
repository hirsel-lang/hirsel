//! The source module service and its designation-local PACK-1 admissions.
use super::{Designation, Input, refusal};
use crate::{Limit, Refusal, worker};
use hirsel_core_ids::ContentHash;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::AtomicBool;

pub const WORKER: &str = "__compile-source-module";
/// PACK-3 `evaluate`: the worker that builds a guest's export with its codec
/// adapter and runs it on the hook executor.
pub const EVALUATE_WORKER: &str = "__evaluate-guest";
/// The evaluate worker drops its launch syscalls before reading a request;
/// a worker that cannot is refused.
pub fn seal_evaluate_worker() -> std::io::Result<()> {
    crate::host::seal_guest()
}
/// A guest worker reads this designation's accepted checked images.
pub const GUEST_CACHE: &str = "HIRSEL_GUEST_CHECKED";
/// The private directory in which a guest worker stages a complete image.
pub const GUEST_STAGING: &str = "HIRSEL_GUEST_CHECKED_STAGING";
/// Maximum image bytes a guest worker may read or stage.
pub const GUEST_IMAGE_LIMIT: &str = "HIRSEL_GUEST_CHECKED_IMAGE_LIMIT";
/// The evaluate reply tags the worker writes before its step count:
/// returned, out of steps, out of bytes, failed.
pub const EVALUATE_TAGS: [u8; 4] = [0, 12, 13, 14];
/// The result cannot fit in the worker reply format.
pub const OUTPUT_STATUS: i32 = 5;
/// Off by default. When the host process has this variable, the module
/// worker writes its `Meter` stages to the path it names; nothing reads it back.
pub const METRICS: &str = "HIRSEL_MODULE_METRICS";

pub struct Submission<'a> {
    pub signature: ContentHash,
    /// The closed spelling of the pinned signature, reported on a mismatch.
    pub spelling: &'a str,
    pub module: &'a str,
    pub export: &'a str,
    /// Each source member by relative path, in the guest's order.
    pub sources: Vec<(&'a str, &'a str)>,
    pub archive: &'a [u8],
}

impl<'a> Submission<'a> {
    pub fn decode(bytes: &'a [u8]) -> Option<Self> {
        let (signature, rest) = bytes.split_first_chunk::<32>()?;
        let mut input = Input(rest);
        let spelling = input.text()?;
        let module = input.text()?;
        let export = input.text()?;
        let n = input.count()?;
        // Each source carries two eight-byte lengths.
        let mut sources = Vec::with_capacity(n.min(input.0.len() / 16));
        for _ in 0..n {
            sources.push((input.text()?, input.text()?));
        }
        Some(Self {
            signature: ContentHash(*signature),
            spelling,
            module,
            export,
            sources,
            archive: input.0,
        })
    }
}

/// One-based lines; columns count Unicode scalars from one. The span ends
/// before `end_line:end_column`.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Span {
    pub file: String,
    pub line: u64,
    pub column: u64,
    pub end_line: u64,
    pub end_column: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Fix {
    /// 0 safe, 1 maybe, 2 placeholder.
    pub applicability: u8,
    pub edits: Vec<(Span, String)>,
}

/// The checker's diagnostic as `compiler.Diagnostic` carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Diagnostic {
    pub rule: String,
    pub at: Span,
    pub message: String,
    pub declared: Option<String>,
    pub required: Option<String>,
    pub related: Vec<(Span, String)>,
    pub fixes: Vec<Fix>,
}

impl Designation {
    /// Open the exact bytes admitted by this designation. The loader supplies its own pool.
    pub fn admitted_module(
        &self,
        key: ContentHash,
        digest: ContentHash,
    ) -> std::io::Result<Option<File>> {
        let Some(bound) = self.bound.lock().unwrap().clone() else {
            return Ok(None);
        };
        let path = bound._scratch.path().join(format!("{key}-{digest}"));
        match File::open(path) {
            Ok(file) => Ok(Some(file)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub fn admit_module_input(&self, bytes: usize) -> Result<(), (u64, Vec<u8>)> {
        if bytes as u64 > self.bounds.max_raw_content_bytes {
            Err(refusal(Refusal::Limit(Limit::Input)))
        } else {
            Ok(())
        }
    }

    pub fn compile_module(&self, input: &[u8], cancelled: &AtomicBool) -> (u64, Vec<u8>) {
        self.compile(input, cancelled).unwrap_or_else(refusal)
    }

    fn compile(&self, input: &[u8], cancelled: &AtomicBool) -> Result<(u64, Vec<u8>), Refusal> {
        if input.len() as u64 > self.bounds.max_raw_content_bytes {
            return Err(Refusal::Limit(Limit::Input));
        }
        let bound = self.service().map_err(crate::unavailable)?;
        let result = worker::run_module(
            &bound.service,
            input.len() as u64,
            cancelled,
            WORKER,
            bound.service.caps,
            self.bounds.diagnostics_bytes,
            |out| {
                out.write_all(&self.bounds.max_raw_content_bytes.to_le_bytes())?;
                out.write_all(&(self.bounds.diagnostics_bytes as u64).to_le_bytes())?;
                out.write_all(input)
            },
        )?;
        match result.status.code() {
            Some(0) => {}
            Some(1) => return Ok((11, result.bytes)),
            Some(2) => {
                return Err(Refusal::Unsupported(
                    String::from_utf8_lossy(&result.diagnostics).into_owned(),
                ));
            }
            Some(3) => {
                return Err(Refusal::Unavailable(
                    String::from_utf8_lossy(&result.diagnostics).into_owned(),
                ));
            }
            Some(4) => return Err(Refusal::Limit(Limit::Input)),
            _ => {
                return Err(Refusal::Internal(format!(
                    "module worker ended with {}",
                    result.status
                )));
            }
        }
        let module = hirsel_mod::Module::parse(&result.bytes)
            .map_err(|error| Refusal::Internal(format!("module worker reply: {error:?}")))?;
        let entry = module
            .entries()
            .find(|e| e.role == hirsel_mod::EntryRole::Callable)
            .ok_or_else(|| Refusal::Internal("missing compiled export".into()))?;
        let key = module.header.key();
        let digest = hirsel_mod::digest(&result.bytes);
        let mut used = bound.admitted_bytes.lock().unwrap();
        let path = bound._scratch.path().join(format!("{key}-{digest}"));
        if !path.try_exists().map_err(crate::unavailable)? {
            let size = result.bytes.len() as u64;
            if size > self.bounds.output_bytes - *used {
                return Err(Refusal::Limit(Limit::Output));
            }
            let mut tmp = tempfile::NamedTempFile::new_in(bound._scratch.path())
                .map_err(crate::unavailable)?;
            tmp.write_all(&result.bytes).map_err(crate::unavailable)?;
            tmp.persist(path).map_err(crate::unavailable)?;
            *used += size;
        }
        Ok((0, [key.0, digest.0, entry.identity.0].concat()))
    }

    /// Refuse an evaluate request over this designation's limits before any
    /// worker: the request is `step_limit`, `byte_limit`, then a submission.
    pub fn admit_evaluate_input(&self, input: &[u8]) -> Result<(), (u64, Vec<u8>)> {
        self.evaluate_limits(input)
            .map(|_| ())
            .map_err(|_| refusal(Refusal::Limit(Limit::Input)))
    }

    fn evaluate_limits(&self, input: &[u8]) -> Result<(u64, u64), ()> {
        let steps = input.get(..8).ok_or(())?;
        let bytes = input.get(8..16).ok_or(())?;
        let steps = u64::from_le_bytes(steps.try_into().unwrap());
        let bytes = u64::from_le_bytes(bytes.try_into().unwrap());
        if input.len() as u64 > self.bounds.max_raw_content_bytes
            || steps == 0
            || bytes == 0
            || steps > self.evaluate.steps
            || bytes > self.evaluate.bytes
        {
            return Err(());
        }
        Ok((steps, bytes))
    }

    /// Run one guest evaluation. A reply is the result tag and the steps it
    /// took, then the payload; the host debits the steps from its caller.
    pub fn evaluate(&self, input: &[u8], cancelled: &AtomicBool) -> (u64, Vec<u8>) {
        self.run_evaluate(input, cancelled).unwrap_or_else(refusal)
    }

    fn run_evaluate(
        &self,
        input: &[u8],
        cancelled: &AtomicBool,
    ) -> Result<(u64, Vec<u8>), Refusal> {
        self.evaluate_limits(input)
            .map_err(|()| Refusal::Limit(Limit::Input))?;
        let bound = self.service().map_err(crate::unavailable)?;
        let result = worker::run_module(
            &bound.service,
            input.len() as u64,
            cancelled,
            EVALUATE_WORKER,
            bound.service.caps,
            self.bounds.diagnostics_bytes,
            |out| {
                out.write_all(&self.bounds.max_raw_content_bytes.to_le_bytes())?;
                out.write_all(&(self.bounds.diagnostics_bytes as u64).to_le_bytes())?;
                out.write_all(input)
            },
        )?;
        match result.status.code() {
            Some(0) => {}
            Some(1) => return Ok((11, result.bytes)),
            Some(2) => {
                return Err(Refusal::Unsupported(
                    String::from_utf8_lossy(&result.diagnostics).into_owned(),
                ));
            }
            Some(3) => {
                return Err(Refusal::Unavailable(
                    String::from_utf8_lossy(&result.diagnostics).into_owned(),
                ));
            }
            Some(4) => return Err(Refusal::Limit(Limit::Input)),
            Some(OUTPUT_STATUS) => return Err(Refusal::Limit(Limit::Output)),
            _ => {
                return Err(Refusal::Internal(format!(
                    "evaluate worker ended with {}",
                    result.status
                )));
            }
        }
        match result.bytes.split_first() {
            Some((tag, rest)) if EVALUATE_TAGS.contains(tag) && rest.len() >= 8 => {
                Ok((u64::from(*tag), rest.to_vec()))
            }
            _ => Err(Refusal::Internal("evaluate worker reply".into())),
        }
    }
}

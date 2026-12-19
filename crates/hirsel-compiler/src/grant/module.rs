//! The source module service and its designation-local PACK-1 admissions.
use super::{Designation, refusal};
use crate::{EvaluateLimits, Limit, Refusal, worker};
use hirsel_core_ids::ContentHash;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::AtomicBool;

pub const WORKER: &str = "__compile-source-module";
/// PACK-3 `evaluate`: the pinned self-hosted producer checks a guest's
/// export with its codec adapter and runs it.
pub const EVALUATE_WORKER: &str = "__evaluate-guest";
/// The evaluate reply tags the worker writes before its step count:
/// returned, out of steps, out of bytes, failed.
pub const EVALUATE_TAGS: [u8; 4] = [RETURNED, OUT_OF_TIME, CAPACITY, FAILED];
const RETURNED: u8 = 0;
const OUT_OF_TIME: u8 = 12;
const CAPACITY: u8 = 13;
const FAILED: u8 = 14;
/// The result cannot fit in the worker reply format.
pub const OUTPUT_STATUS: i32 = 5;
/// Off by default. When the host process has this variable, the module
/// worker writes its `Meter` stages to the path it names; nothing reads it back.
pub const METRICS: &str = "HIRSEL_MODULE_METRICS";

pub(crate) fn validate_reply(bytes: &[u8], limits: EvaluateLimits) -> Result<(), Refusal> {
    let invalid = || Refusal::Internal("evaluate worker reply".into());
    let mut input = crate::workspace::Reader(bytes);
    let tag = input.byte().map_err(|_| invalid())?;
    let spent = input.word().map_err(|_| invalid())?;
    if spent > limits.steps {
        return Err(invalid());
    }
    match tag {
        RETURNED if spent > 0 && input.0.len() as u64 <= limits.bytes => return Ok(()),
        OUT_OF_TIME if spent == limits.steps => {}
        CAPACITY => {}
        FAILED if spent > 0 => {
            let count = input.count().map_err(|_| invalid())?;
            if count == 0 {
                return Err(invalid());
            }
            for _ in 0..count {
                input.text().map_err(|_| invalid())?;
            }
        }
        _ => return Err(invalid()),
    }
    input.finish().map_err(|_| invalid())
}

impl EvaluateLimits {
    pub(crate) fn request(self, input: &[u8], raw_limit: u64) -> Result<Self, ()> {
        let steps = input.get(..8).ok_or(())?;
        let bytes = input.get(8..16).ok_or(())?;
        let steps = u64::from_le_bytes(steps.try_into().unwrap());
        let bytes = u64::from_le_bytes(bytes.try_into().unwrap());
        if input.len() as u64 > raw_limit
            || steps == 0
            || bytes == 0
            || steps > self.steps
            || bytes > self.bytes
        {
            return Err(());
        }
        Ok(EvaluateLimits { steps, bytes })
    }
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
        self.submit(input, cancelled).unwrap_or_else(refusal)
    }

    /// Refuse an evaluate request over this designation's limits before any
    /// worker: the request is `step_limit`, `byte_limit`, then a submission.
    pub fn admit_evaluate_input(&self, input: &[u8]) -> Result<(), (u64, Vec<u8>)> {
        self.evaluate_limits(input)
            .map(|_| ())
            .map_err(|_| refusal(Refusal::Limit(Limit::Input)))
    }

    fn evaluate_limits(&self, input: &[u8]) -> Result<EvaluateLimits, ()> {
        self.evaluate
            .request(input, self.bounds.max_raw_content_bytes)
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
        let bound = self.service().map_err(crate::unavailable)?;
        let result = self
            .guest(&bound)?
            .evaluate(input, self.evaluate, cancelled)?;
        if let Some(answer) = answer(&result, "evaluate")? {
            return Ok(answer);
        }
        let (tag, rest) = result
            .bytes
            .split_first()
            .expect("validated evaluate reply");
        Ok((u64::from(*tag), rest.to_vec()))
    }

    fn submit(&self, input: &[u8], cancelled: &AtomicBool) -> Result<(u64, Vec<u8>), Refusal> {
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
        if let Some(answer) = answer(&result, "module")? {
            return Ok(answer);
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
}

/// The answer a worker status settles before its reply is read, or `None`
/// for a reply to decode. Only the evaluate producer reports an output stop.
fn answer(result: &worker::Reply, kind: &str) -> Result<Option<(u64, Vec<u8>)>, Refusal> {
    let text = || String::from_utf8_lossy(&result.diagnostics).into_owned();
    match result.status.code() {
        Some(0) => Ok(None),
        Some(1) => Ok(Some((11, result.bytes.clone()))),
        Some(2) => Err(Refusal::Unsupported(text())),
        Some(3) => Err(Refusal::Unavailable(text())),
        Some(4) => Err(Refusal::Limit(Limit::Input)),
        Some(OUTPUT_STATUS) if kind == "evaluate" => Err(Refusal::Limit(Limit::Output)),
        _ => Err(Refusal::Internal(format!(
            "{kind} worker ended with {}",
            result.status
        ))),
    }
}

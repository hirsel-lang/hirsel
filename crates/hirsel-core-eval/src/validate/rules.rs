use super::*;
use crate::sealed::{Inputs, invoke, workspace};
use hirsel_core_layout::map_hash::PreparedKey;
use hirsel_data::image::Image;
use hirsel_data::validate::{Exit, Memory, Rules};
use hirsel_data::{ErrorKind, Limits, ReadFault};

pub(super) struct Canonical;

struct Executor {
    ops: Option<Vec<u8>>,
    left: u64,
    bytes: u64,
    workspace: u64,
}

impl hirsel_data::validate::Engine for Canonical {
    fn validate(
        &self,
        document: hirsel_data::validate::Document<'_>,
    ) -> Result<Option<hirsel_data::Report>, ReadFault> {
        let image = hirsel_data::guest::Envelope::open(document.witness)?.ops;
        let mut ops = Vec::new();
        ops.try_reserve_exact(image.len()).map_err(|_| memory())?;
        ops.extend_from_slice(image);
        let limits = document.limits;
        document.admit(&mut Executor {
            ops: Some(ops),
            left: limits.validation_steps,
            bytes: limits.validation_bytes,
            workspace: workspace(&limits),
        })
    }
}

fn memory() -> ReadFault {
    ReadFault::resource(ErrorKind::HostMemory)
}
fn invalid() -> ReadFault {
    ReadFault::resource(ErrorKind::Invalid("compiler witness"))
}

fn blocks(image: Option<Image>) -> Result<Vec<u8>, ReadFault> {
    let mut out = Vec::new();
    if let Some(image) = image {
        for block in image.blocks {
            let (parent, offset) = block.parent.unwrap_or_default();
            out.try_reserve(24usize.saturating_add(block.bytes.len()))
                .map_err(|_| memory())?;
            for word in [parent, offset, block.bytes.len()] {
                out.extend_from_slice(&(word as u64).to_le_bytes());
            }
            out.extend_from_slice(&block.bytes);
        }
    }
    Ok(out)
}

fn word(bytes: &mut &[u8]) -> Result<u64, ReadFault> {
    let (word, rest) = bytes.split_at_checked(8).ok_or_else(invalid)?;
    *bytes = rest;
    Ok(u64::from_le_bytes(word.try_into().unwrap()))
}

impl Rules for Executor {
    fn key(&self) -> PreparedKey {
        PreparedKey::new(&hirsel_core_layout::map_index::derive(&MAP_KEY).2)
    }

    fn run(
        &mut self,
        rule: usize,
        canonical: u64,
        value: Option<Image>,
        check: Image,
        read: &mut dyn FnMut(&dyn Memory, u64) -> Result<(), ReadFault>,
    ) -> Result<Exit, ReadFault> {
        if canonical > self.left {
            self.left = 0;
            return Ok(Exit::Steps);
        }
        if canonical > self.bytes {
            return Ok(Exit::Bytes);
        }
        let value = blocks(value)?;
        let check = blocks(Some(check))?;
        let ops = self.ops.take().ok_or_else(memory)?;
        let mut inputs = Inputs {
            views: [(0, 0, ops.len()), (1, 0, value.len()), (2, 0, check.len())],
            data: [ops, value, check],
        };
        INTERPRETED_RULES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let result = invoke(
            &mut inputs,
            &[rule as u64, canonical, self.left, self.bytes],
            self.workspace,
            None,
        );
        self.ops = Some(std::mem::take(&mut inputs.data[0]));
        let (_, output) = result.map_err(|stop| {
            if stop == PureStop::HostMemory {
                memory()
            } else {
                invalid()
            }
        })?;
        let mut bytes = output.as_deref().ok_or_else(invalid)?;
        let exit = match word(&mut bytes)? {
            0 => Exit::Returned,
            1 => Exit::Steps,
            2 => Exit::Bytes,
            3 => Exit::Activations,
            4 => Exit::Failed,
            5 => return Err(memory()),
            _ => return Err(invalid()),
        };
        self.left = self
            .left
            .checked_sub(word(&mut bytes)?)
            .ok_or_else(invalid)?;
        let at = word(&mut bytes)?;
        let mut sink = Sink::default();
        while !bytes.is_empty() {
            let id = word(&mut bytes)?;
            let n = usize::try_from(word(&mut bytes)?).map_err(|_| invalid())?;
            let (block, rest) = bytes.split_at_checked(n).ok_or_else(invalid)?;
            sink.blocks.try_reserve(1).map_err(|_| memory())?;
            if id == 0 || sink.blocks.insert(id, block).is_some() {
                return Err(invalid());
            }
            bytes = rest;
        }
        read(&sink, at)?;
        if sink.invalid.get() {
            return Err(invalid());
        }
        Ok(exit)
    }
}

#[derive(Default)]
struct Sink<'a> {
    blocks: std::collections::HashMap<u64, &'a [u8]>,
    invalid: std::cell::Cell<bool>,
}

impl Sink<'_> {
    fn range(&self, at: u64, n: u64) -> &[u8] {
        let data = self
            .blocks
            .get(&(at >> 32))
            .and_then(|b| b.get((at as u32 as usize)..))
            .and_then(|b| b.get(..usize::try_from(n).ok()?));
        data.unwrap_or_else(|| {
            self.invalid.set(true);
            &[]
        })
    }
}

impl Memory for Sink<'_> {
    fn load(&self, at: u64, size: u64) -> u64 {
        let mut word = [0; 8];
        let data = self.range(at, size);
        if data.len() > 8 {
            self.invalid.set(true);
            return 0;
        }
        word[..data.len()].copy_from_slice(data);
        u64::from_le_bytes(word)
    }
    fn bytes(&self, at: u64, len: u64) -> Vec<u8> {
        if len == 0 {
            Vec::new()
        } else {
            self.range(at, len).to_vec()
        }
    }
}

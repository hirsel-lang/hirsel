//! The two fixed entry points of the build-sealed guest evaluator. A document
//! lends its input and envelope to the nested machine. The only callbacks are
//! the outer decoder's admissions, image journal and committed step mirror.
use super::eval_host::EvalHost;
use super::pure::{Embed, Pure, frame_prices};
use super::*;
use hirsel_core_ids::{DefPath, encoding};

struct Root {
    module: PureModule<'static>,
    entry: FuncId,
    prices: Vec<Option<u64>>,
}

fn root<'a>(bytes: &'a [u8], name: &str) -> Option<(Root, &'a [u8])> {
    let ((entry, module), rest) = encoding::read_compact_prefix::<(FuncId, Module)>(bytes).ok()?;
    let function = module.functions.get(entry.index())?;
    let def = &module.instances.get(function.instance.index())?.definition;
    if *def != DefPath::from_full(name)? {
        return None;
    }
    // A type can name a codec declaration for which the join included no
    // body. Such metadata cannot be called. Every actual function operand,
    // implicit cleanup and the entry itself must resolve to a local body.
    let local = |id: FuncId| {
        module
            .functions
            .get(id.index())
            .and_then(|f| f.body.as_ref())
    };
    local(entry)?;
    for ty in &module.types {
        if let Some(cleanup) = ty.finalizer {
            local(FuncId(cleanup.0))?;
        }
    }
    for body in module.functions.iter().filter_map(|f| f.body.as_ref()) {
        for inst in &body.insts {
            if let Inst::FunctionRef { function, .. } | Inst::DescriptorRef { function, .. } = inst
            {
                local(*function)?;
            }
        }
        for call in &body.calls {
            match call.callee {
                Callee::Direct(f) => {
                    local(f)?;
                }
                Callee::Runtime(RtOp::DataDecode { .. } | RtOp::Host(_))
                | Callee::PackExport(_) => return None,
                _ => {}
            }
        }
    }
    let module = PureModule::owned(module);
    let prices = frame_prices(&module);
    Some((
        Root {
            module,
            entry,
            prices,
        },
        rest,
    ))
}

const PACKAGE: &[u8] = include_bytes!(concat!("../evaluator.", "ir"));
const SEAL: &[u8; 32] = include_bytes!(concat!("../evaluator.", "seal"));
const VERIFIER: &[u8; 32] = include_bytes!(concat!("../evaluator.", "verifier"));

// The build pins the verifier separately from its seal over both decoded,
// verified roots. Neither pin comes from the package being opened.
fn open(bytes: &[u8], verifier: &[u8; 32]) -> Option<[Root; 2]> {
    if ContentHash::of_parts("hirsel.verified-evaluator.v1", [verifier.as_slice(), bytes]).0
        != *SEAL
    {
        return None;
    }
    let (document, bytes) = root(bytes, "hirsel.ai/guest_eval@1/evaluator/document")?;
    let (rule, rest) = root(bytes, "hirsel.ai/guest_eval@1/evaluator/rule")?;
    rest.is_empty().then_some([document, rule])
}

thread_local! {
    static ROOTS: Option<[Root;2]> = open(PACKAGE, VERIFIER);
}

pub(super) struct Inputs {
    pub data: [Vec<u8>; 3],
    pub views: [(usize, usize, usize); 3],
}

pub(super) fn workspace(limits: &hirsel_data::Limits) -> u64 {
    (limits.input_bytes as u64)
        .saturating_add(limits.decoded_bytes as u64)
        .saturating_add(limits.validation_bytes)
        .saturating_add(1 << 20)
}

struct Invocation<'a> {
    limit: Limit,
    inputs: &'a mut Inputs,
    words: &'a [u64],
    blocks: [u64; 3],
}

impl<'m> Embed<'m> for Invocation<'_> {
    fn root(&self) -> Limit {
        self.limit.clone()
    }
    fn install(&mut self, m: &mut Machine<'m, Pure<'m>>) -> Vec<u64> {
        for (ptr, data) in self.blocks.iter_mut().zip(&mut self.inputs.data) {
            if !data.is_empty() {
                *ptr = m.block_with_bytes(std::mem::take(data), None, 0, None);
            }
        }
        let mut args = Vec::with_capacity(3 + self.words.len());
        for (id, offset, size) in self.inputs.views {
            let at = m.block_with_bytes(vec![0; 24], None, 0, None);
            m.mem[split(at).0].align = 8;
            if size != 0 {
                m.store(at, 8, self.blocks[id] + offset as u64);
            }
            m.store(at + 8, 8, size as u64);
            m.store(at + 16, 8, size as u64);
            args.push(at);
        }
        args.extend_from_slice(self.words);
        args
    }
    fn finish(&mut self, _: &Machine<'m, Pure<'m>>, _: Option<u64>) {}
    fn reclaim(&mut self, m: &mut Machine<'m, Pure<'m>>) {
        for (at, data) in self.blocks.into_iter().zip(&mut self.inputs.data) {
            if at != 0 {
                *data = std::mem::take(&mut m.mem[split(at).0].bytes);
            }
        }
    }
}

pub(super) fn invoke(
    inputs: &mut Inputs,
    words: &[u64],
    workspace: u64,
    host: Option<&mut dyn EvalHost>,
) -> Result<(Vec<u64>, Option<Vec<u8>>), PureStop> {
    ROOTS.with(|roots| {
        let root = &roots.as_ref().ok_or(PureStop::Code)?[usize::from(host.is_none())];
        let limit = Limit::new(workspace, None, 0);
        let scope = validate::Account {
            prices: &root.prices,
            root: limit.clone(),
        };
        let mut embed = Invocation {
            limit,
            inputs,
            words,
            blocks: [0; 3],
        };
        let input = PureInput {
            limit: workspace,
            steps: Some(u64::MAX),
            map_hash_key: Some([0; 16]),
            ..PureInput::default()
        };
        let run = match host {
            Some(host) => pure::run_package(
                &root.module,
                root.entry,
                &input,
                &scope,
                &mut embed,
                Some(&mut *host),
            ),
            None => pure::run_embedded(&root.module, root.entry, input, &scope, &mut embed),
        };
        match run.outcome {
            Outcome::Returned(words) => Ok((words, run.held_bytes)),
            Outcome::Stopped(PureStop::Capacity | PureStop::HostMemory) => {
                Err(PureStop::HostMemory)
            }
            Outcome::Stopped(stop) => Err(stop),
            _ => Err(PureStop::Code),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_build_sealed_roots_execute() {
        assert!(open(PACKAGE, VERIFIER).is_some());
        assert!(open(&[], VERIFIER).is_none());
        let mut stale = *VERIFIER;
        stale[0] ^= 1;
        assert!(open(PACKAGE, &stale).is_none());
        let mut bytes = PACKAGE.to_vec();
        bytes[0] ^= 1;
        assert!(open(&bytes, VERIFIER).is_none());
        bytes[0] ^= 1;
        bytes.push(0);
        assert!(open(&bytes, VERIFIER).is_none());
    }

    #[test]
    fn both_sealed_entries_are_well_formed_in_the_consumer() {
        let ((entry, mut document), rest) =
            encoding::read_compact_prefix::<(FuncId, Module)>(PACKAGE).unwrap();
        let (_, rule) = encoding::read_compact::<(FuncId, Module)>(rest).unwrap();
        hirsel_core_ir::wf::module(&document).unwrap();
        hirsel_core_ir::wf::module(&rule).unwrap();
        assert!(root(rest, "hirsel.ai/guest_eval@1/evaluator/document").is_none());

        document.functions[entry.index()].signature = SigId(u32::MAX);
        assert!(hirsel_core_ir::wf::module(&document).is_err());
        let mut malformed = Vec::new();
        encoding::write_compact_vec(&mut malformed, &(entry, document)).unwrap();
        malformed.extend_from_slice(rest);
        assert!(open(&malformed, VERIFIER).is_none());
    }
}

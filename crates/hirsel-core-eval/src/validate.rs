use super::pure::{Embed, Pure, frame_prices, run_embedded};
use super::*;
#[cfg(not(eval_package_producer))]
mod rules;

const ACTIVATIONS: usize = 64;
/// Fixed map hash key so map iteration order is deterministic across engines.
const MAP_KEY: [u8; 16] = [0; 16];
const CLEANUP_SLOT: u64 = 32;

#[cfg(not(eval_package_producer))]
static INTERPRETED_RULES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Process-wide host rule invocations through the interpreter, including
/// those before the compiler starts metering a request.
#[cfg(not(eval_package_producer))]
pub fn interpreted_rules() -> u64 {
    INTERPRETED_RULES.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn install() {
    #[cfg(not(eval_package_producer))]
    hirsel_data::validate::install(&rules::Canonical);
}

pub fn witness_artifact(module: Module, entry: FuncId) -> Result<Vec<u8>, String> {
    let module = PureModule::owned(module);
    let prices = frame_prices(&module);
    let account = Account {
        prices: &prices,
        root: Limit::new(64 << 20, None, 0),
    };
    let mut witness = Witness {
        root: account.root.clone(),
        envelope: None,
    };
    let run = run_embedded(
        &module,
        entry,
        PureInput::constant(Default::default()),
        &account,
        &mut witness,
    );
    match (run.outcome, witness.envelope) {
        (Outcome::Returned(_), Some(strings)) => Ok(strings),
        (outcome, _) => Err(format!("the witness run ended with {outcome:?}")),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Evaluated {
    Returned(Vec<u8>),
    OutOfTime,
    Capacity,
    Failed(Vec<String>),
}

/// Execute a closed compiler program after verifying its build-time pin.
pub fn run_program(
    domain: &str,
    program: &[u8],
    digest: &[u8; 32],
    input: Vec<u8>,
) -> Result<Vec<u8>, String> {
    prepare_program(domain, program, digest)?(input)
}

/// Check the pin and prepare the immutable code once for a stream of
/// requests. Each call still gets a fresh machine, budget and guest memory.
pub fn prepare_program(
    domain: &str,
    program: &[u8],
    digest: &[u8; 32],
) -> Result<impl Fn(Vec<u8>) -> Result<Vec<u8>, String>, String> {
    use hirsel_core_ids::{ContentHash, encoding};
    if ContentHash::of_parts(domain, [program]).0 != *digest {
        return Err(format!("invalid {domain} program"));
    }
    let (entry, module) = encoding::read_compact(program).map_err(|e| e.to_string())?;
    let module = PureModule::owned(module);
    let prices = frame_prices(&module);
    Ok(move |input: Vec<u8>| {
        let left = remaining(&input, isize::MAX as u64)
            .ok_or_else(|| format!("{domain} program: Capacity"))?;
        match run_prepared(&module, &prices, entry, input, u64::MAX - 1, left).0 {
            Evaluated::Returned(bytes) => Ok(bytes),
            other => Err(format!("{domain} program: {other:?}")),
        }
    })
}

pub fn evaluate(
    module: Module,
    entry: FuncId,
    input: Vec<u8>,
    steps: u64,
    bytes: u64,
) -> (Evaluated, u64) {
    let Some(left) = remaining(&input, bytes) else {
        return (Evaluated::Capacity, 0);
    };
    let module = PureModule::owned(module);
    run_prepared(&module, &frame_prices(&module), entry, input, steps, left)
}

fn remaining(input: &[u8], bytes: u64) -> Option<u64> {
    bytes.checked_sub(hirsel_core_layout::charge::seq(input.len() as u64, 1)?)
}

fn run_prepared(
    module: &PureModule<'_>,
    prices: &[Option<u64>],
    entry: FuncId,
    input: Vec<u8>,
    steps: u64,
    left: u64,
) -> (Evaluated, u64) {
    let account = Account {
        prices,
        root: Limit::new(left, None, 0),
    };
    let mut embed = Guest {
        root: account.root.clone(),
        entry,
        input: Some(input),
        output: None,
    };
    let run_input = PureInput {
        activations: ACTIVATIONS,
        instructions: steps,
        steps: Some(steps.saturating_add(1)),
        map_hash_key: Some(MAP_KEY),
        unit_work: true,
        ..PureInput::default()
    };
    let run = run_embedded(module, entry, run_input, &account, &mut embed);
    let taken = run.instructions.saturating_add(run.steps.saturating_sub(1));
    if taken > steps {
        return (Evaluated::OutOfTime, steps);
    }
    let ended = match run.outcome {
        Outcome::Returned(_) => match embed.output {
            Some(output) => Evaluated::Returned(output),
            None => Evaluated::Failed(vec!["the adapter returned no bytes".into()]),
        },
        Outcome::Stopped(PureStop::OutOfTime | PureStop::Instructions) => Evaluated::OutOfTime,
        Outcome::Stopped(PureStop::Capacity) => Evaluated::Capacity,
        Outcome::Failed(causes) => Evaluated::Failed(causes),
        other => Evaluated::Failed(vec![format!("{other:?}")]),
    };
    (ended, taken)
}

struct Guest {
    root: Limit,
    entry: FuncId,
    input: Option<Vec<u8>>,
    output: Option<Vec<u8>>,
}

impl<'m> Embed<'m> for Guest {
    fn cause_text<'a>(
        &self,
        machine: &'a Machine<'m, Pure<'m>>,
        cause: &Cause,
    ) -> std::borrow::Cow<'a, str> {
        if cause.kind == "Fail" {
            machine.fail_text(cause)
        } else {
            cause.kind.into()
        }
    }

    fn root(&self) -> Limit {
        self.root.clone()
    }

    fn install(&mut self, m: &mut Machine<'m, Pure<'m>>) -> Vec<u64> {
        let input = self.input.take().unwrap_or_default();
        let n = input.len() as u64;
        let at = m.block_with_bytes(vec![0; 24], None, 0, None);
        m.mem[split(at).0].align = 8;
        if n != 0 {
            let data = m.block_with_bytes(input, None, 0, None);
            m.mem[split(data).0].class = Some(Some(Cleanup::Terminal));
            m.store(at, 8, data);
        }
        m.store(at + 8, 8, n);
        m.store(at + 16, 8, n);
        let signature = &m.m.signatures[m.m.functions[self.entry.index()].signature.index()];
        signature
            .params
            .iter()
            .map(|param| match *param {
                Param::Address { .. } => at,
                p => m.load(at, bytes_of(p.word(|_| unreachable!("not an address")))),
            })
            .collect()
    }

    fn finish(&mut self, m: &Machine<'m, Pure<'m>>, destination: Option<u64>) {
        self.output = destination.map(|at| {
            let len = m.load(at + 8, 8) as usize;
            if len == 0 {
                Vec::new()
            } else {
                m.get(m.load(at, 8), len).to_vec()
            }
        });
    }
}

struct Witness {
    root: Limit,
    envelope: Option<Vec<u8>>,
}

impl<'m> Embed<'m> for Witness {
    fn root(&self) -> Limit {
        self.root.clone()
    }

    fn install(&mut self, _: &mut Machine<'m, Pure<'m>>) -> Vec<u64> {
        Vec::new()
    }

    fn finish(&mut self, m: &Machine<'m, Pure<'m>>, destination: Option<u64>) {
        let string = |at: u64| {
            let len = m.load(at + 8, 8) as usize;
            if len == 0 {
                Vec::new()
            } else {
                m.get(m.load(at, 8), len).to_vec()
            }
        };
        self.envelope = destination.map(string);
    }
}

pub(super) struct Account<'a> {
    pub(super) prices: &'a [Option<u64>],
    pub(super) root: Limit,
}

impl Account<'_> {
    fn price(&self, workspace: PureWorkspace) -> u64 {
        match workspace {
            PureWorkspace::Frame(f) => self.prices[f.index()].unwrap_or(0),
            PureWorkspace::CleanupSlots(n) => (n as u64).saturating_mul(CLEANUP_SLOT),
        }
    }
}

impl PureScope for Account<'_> {
    fn admit(&self, _: PureOperation) -> Result<(), EnclosingRefusal> {
        Ok(())
    }
    fn reserve(&self, workspace: PureWorkspace) -> Result<(), WorkspaceCapacity> {
        let n = self.price(workspace);
        let mut state = self.root.0.state.lock().unwrap();
        if n > state.cap - state.used {
            return Err(WorkspaceCapacity);
        }
        state.used += n;
        Ok(())
    }
    fn release(&self, workspace: PureWorkspace) {
        self.root.subtract(self.price(workspace));
    }
}

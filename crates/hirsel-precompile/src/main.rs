//! One checked module per process. No artifact or cache crosses the pipe.
use hirsel_core_contained::compile;
use hirsel_core_layout::{Target::*, isa::X86_64_BASE};
use std::io::{self, Read, Write};
hirsel_guard::install!();

fn main() -> io::Result<()> {
    let mut input = io::stdin().lock();
    let (mut plan, mut budget) = ([0], [0; 8]);
    input.read_exact(&mut plan)?;
    input.read_exact(&mut budget)?;
    if hirsel_guard::limit().is_none_or(|n| n > u64::from_le_bytes(budget)) {
        std::process::exit(hirsel_guard::EXIT_STATUS);
    }
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    // SAFETY: the three plans use the same ISA baselines as target assembly.
    let engine = unsafe {
        match plan[0] {
            0 => compile::engine(X86_64Linux.triple(), X86_64_BASE.cranelift_features()),
            1 => compile::engine(Aarch64Linux.triple(), []),
            2 => compile::engine(Aarch64Darwin.triple(), []),
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        }
    };
    let mut out = io::stdout().lock();
    match engine.and_then(|e| e.precompile_module(&bytes)).map(drop) {
        Ok(()) => out.write_all(&[0]),
        Err(error) => write!(out, "\x01{error}"),
    }?;
    out.flush()
}

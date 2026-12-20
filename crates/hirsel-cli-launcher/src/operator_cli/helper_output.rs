use crate::finite::{Effect, Envelope, Failure};
use serde_json::Value;
use std::{
    fs::File,
    io::{self, BufReader, Read as _, Seek as _},
};

pub(super) fn envelope(name: &'static str) -> Envelope {
    let mut env = Envelope::read(name);
    env.contract = hirsel_cli_args::default_contract(name);
    env
}

pub(super) fn document(file: &mut File) -> Result<Value, Failure> {
    file.rewind().map_err(Failure::io)?;
    serde_json::from_reader(BufReader::new(file))
        .map_err(|error| Failure::damaged(format!("invalid helper JSON: {error}")))
}

pub(super) fn exported(result: Value) -> i32 {
    let mut env = envelope("store export");
    env.set_outcome("Exported", Effect::Committed);
    env.set_result(result);
    hirsel_cli_args::render::emit_json(&mut env.inner)
}

pub(super) fn message(file: &mut File, fallback: &str) -> io::Result<String> {
    file.rewind()?;
    let mut bytes = Vec::new();
    file.take(16 * 1024).read_to_end(&mut bytes)?;
    let detail = String::from_utf8_lossy(&bytes);
    let detail = detail.trim();
    Ok(if detail.is_empty() { fallback } else { detail }.to_owned())
}

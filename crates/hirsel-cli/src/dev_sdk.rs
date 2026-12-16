//! Each SDK output tracks its own last published release; a set-wide record would hide a partial edit.
use super::{Error, session};
use hirsel_sdk::Describe;
use serde_json::{Value, json};
use std::path::Path;

pub(super) trait Publish {
    fn path(&self) -> &Path;
    fn write(&self, describe: &Describe) -> Result<(), Error>;
}

impl Publish for super::workspace::Output {
    fn path(&self) -> &Path {
        super::workspace::Output::path(self)
    }

    fn write(&self, describe: &Describe) -> Result<(), Error> {
        super::workspace::Output::write(self, describe)
    }
}

#[derive(Clone, PartialEq)]
pub(super) struct Published {
    pub(super) identity: [u8; 32],
    pub(super) digest: Vec<u8>,
}

#[derive(Clone, Default)]
pub(super) struct State {
    pub(super) published: Option<Published>,
    pub(super) failure: Option<String>,
    pub(super) generation: u64,
}

pub(super) struct Outputs {
    states: Vec<State>,
    current: session::Current,
}

impl Outputs {
    pub(super) fn new(count: usize, current: session::Current) -> Self {
        Self {
            current,
            states: vec![State::default(); count],
        }
    }

    pub(super) fn publish<O: Publish>(
        &mut self,
        outputs: &[O],
        identity: [u8; 32],
        describe: &Describe,
    ) -> Vec<Value> {
        assert_eq!(outputs.len(), self.states.len());
        let release = Published {
            identity,
            digest: describe.digest.clone(),
        };
        let mut failures = Vec::new();
        for (output, state) in outputs.iter().zip(&mut self.states) {
            if state.failure.is_some() || state.published.as_ref() != Some(&release) {
                match output.write(describe) {
                    Ok(()) => {
                        state.generation += 1;
                        state.published = Some(release.clone());
                        state.failure = None;
                    }
                    Err(error) => {
                        let error = error.to_string();
                        failures.push(failure(output, &error));
                        state.failure = Some(error);
                    }
                }
            }
            self.current
                .lock()
                .unwrap()
                .sdk
                .insert(output.path().to_owned(), state.clone());
        }
        failures
    }

    pub(super) fn refuse<O: Publish>(&mut self, outputs: &[O], error: &str) -> Vec<Value> {
        for (output, state) in outputs.iter().zip(&mut self.states) {
            state.failure = Some(error.to_owned());
            self.current
                .lock()
                .unwrap()
                .sdk
                .insert(output.path().to_owned(), state.clone());
        }
        outputs
            .iter()
            .map(|output| failure(output, error))
            .collect()
    }

    pub(super) fn complete(&self) -> bool {
        !self.states.is_empty() && self.states.iter().all(|state| state.published.is_some())
    }

    pub(super) fn status<O: Publish>(&self, outputs: &[O]) -> Value {
        outputs
            .iter()
            .zip(&self.states)
            .map(|(output, state)| {
                let hex = hirsel_core_ids::hex::encode;
                json!({
                    "output": output.path().display().to_string(),
                    "identity": state.published.as_ref().map(|release| hex(&release.identity)),
                    "digest": state.published.as_ref().map(|release| hex(&release.digest)),
                    "failure": state.failure,
                })
            })
            .collect()
    }
}

fn failure(output: &impl Publish, error: &str) -> Value {
    json!({"output": output.path().display().to_string(), "error": error})
}

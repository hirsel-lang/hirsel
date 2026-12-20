//! Host admission delegates a hooked document to the installed runtime.
use super::decoded::storage;
use super::guest::{Construction, Field, Plan};
use super::image::Image;
use super::*;
use hirsel_core_layout::case_of;

type Result<T> = std::result::Result<T, ReadFault>;

pub(crate) struct Validation {
    plan: Plan,
    witness: &'static [u8],
}

impl std::fmt::Debug for Validation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Validation")
    }
}

mod report_image;

pub struct Document<'a> {
    pub witness: &'a [u8],
    pub input: &'a [u8],
    pub limits: Limits,
    plan: &'a Plan,
}

impl Document<'_> {
    pub fn report(self, image: &Image) -> Result<Option<Report>> {
        report_image::read(self.plan, image, self.limits.diagnostics)
    }
}

pub trait Engine: Sync {
    fn validate(&self, document: Document<'_>) -> Result<Option<Report>>;
}

static ENGINE: std::sync::OnceLock<&'static dyn Engine> = std::sync::OnceLock::new();

/// Install the process's validation engine. The first one stays.
pub fn install(engine: &'static dyn Engine) {
    let _ = ENGINE.set(engine);
}

impl Descriptor {
    /// A root a host reader validates: the compiler witness of its type and
    /// the rule image the compiler built with it.
    pub fn validated(witness: &'static [u8]) -> Result<Self> {
        let envelope = guest::Envelope::open(witness)?;
        let (mut schema, plan) = envelope.construction()?;
        schema.validation = Some(Validation { plan, witness });
        Ok(schema)
    }

    pub(crate) fn unrunnable(&self) -> Option<&'static str> {
        self.hooks().next()?;
        if self.validation.is_none() {
            Some(
                "schema declares a validation hook but carries no rule image (a built-in root's is rebuilt by `hirsel builtin-rules`)",
            )
        } else if ENGINE.get().is_none() {
            Some(
                "schema declares a validation hook but this process installed no validation engine",
            )
        } else {
            None
        }
    }
}

pub(crate) fn host(input: &[u8], schema: &Descriptor, limits: Limits) -> Result<Option<Report>> {
    let (Some(validation), Some(engine)) = (&schema.validation, ENGINE.get()) else {
        return Ok(None);
    };
    engine.validate(Document {
        witness: validation.witness,
        input,
        limits,
        plan: &validation.plan,
    })
}

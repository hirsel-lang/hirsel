//! Closed data schemas, typed literal documents and source-preserving edits.
mod decoded;
use decoded::{Decoded, Members};
mod edit;
pub mod guest;
pub mod image;
mod read;
mod report;
pub mod validate;
pub use report::{Issue, Origin, Outcome, Report, Role, RuleSite};
mod scalar;
mod syntax;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use syntax::{Item, NodeId, NodeKind, SyntaxFile, TokenId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

pub use edit::{Edit, PathPart, quote};
pub use read::{decode, decode_with_root, pre_read_strings, project_field, structure};
pub use syntax::data_tokens;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub input_bytes: usize,
    pub depth: usize,
    pub nodes: usize,
    pub collection: usize,
    pub decoded_bytes: usize,
    pub comparison_bytes: usize,
    pub diagnostics: usize,
    /// HCFG-VALIDATE-1: the steps all hooks on one document share.
    pub validation_steps: u64,
    /// HCFG-VALIDATE-1: the live bytes of one hook invocation.
    pub validation_bytes: u64,
}
impl From<[u64; 9]> for Limits {
    fn from(words: [u64; 9]) -> Self {
        let size = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        Self {
            input_bytes: size(words[0]),
            depth: size(words[1]),
            nodes: size(words[2]),
            collection: size(words[3]),
            decoded_bytes: size(words[4]),
            comparison_bytes: size(words[5]),
            diagnostics: size(words[6]),
            validation_steps: words[7],
            validation_bytes: words[8],
        }
    }
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            input_bytes: 1 << 20,
            depth: 64,
            nodes: 1 << 17,
            collection: 1 << 16,
            decoded_bytes: 1 << 22,
            comparison_bytes: 1 << 24,
            diagnostics: 1,
            validation_steps: 1 << 22,
            validation_bytes: 1 << 22,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorKind {
    HostMemory,
    Capacity { requested: u64, available: u64 },
    Invalid(&'static str),
    Limit(&'static str),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFault {
    pub kind: ErrorKind,
    pub span: Span,
}
impl ReadFault {
    pub fn resource(kind: ErrorKind) -> Self {
        error(kind, Span::default())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    Scalar(Scalar),
    Unit,
    List(Box<Shape>),
    Map(Box<Shape>),
    Option(Box<Shape>),
    Tuple(Vec<Shape>),
    Named(usize),
}
#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scalar {
    Bool,
    Char,
    String,
    Bytes,
    U8,
    U16,
    U32,
    U64,
    I8,
    I16,
    I32,
    I64,
    F32,
    F64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub shape: Shape,
    pub default: Option<Value>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Fields {
    Labelled(Vec<Field>),
    Positional(Vec<Shape>),
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Case {
    pub name: String,
    pub fields: Fields,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Body {
    Record(Vec<Field>),
    Sum(Vec<Case>),
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Nominal {
    pub module: String,
    pub name: String,
    pub body: Body,
    /// The `@validate(function)` hook of the declaration (HCFG-VALIDATE-1), a
    /// function of `module`. A hooked nominal is part of the schema identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validate: Option<String>,
}
#[derive(Debug)]
pub struct Descriptor {
    module: String,
    types: Vec<Nominal>,
    digest: String,
    validation: Option<validate::Validation>,
}
impl Descriptor {
    pub fn module(&self) -> &str {
        &self.module
    }
    pub fn root(&self) -> &str {
        &self.types[0].name
    }
    pub fn types(&self) -> &[Nominal] {
        &self.types
    }
    pub fn digest(&self) -> &str {
        &self.digest
    }
    /// The first reachable nominal that declares a validation hook.
    pub fn hooked(&self) -> Option<&Nominal> {
        self.types.iter().find(|t| t.validate.is_some())
    }
    /// The index of each type with a validation hook, in descriptor order.
    pub fn hooks(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.types.len()).filter(|&i| self.types[i].validate.is_some())
    }
    pub fn bytes(&self) -> Vec<u8> {
        serde_json::to_vec(&(1u8, &self.module, &self.types)).unwrap()
    }

    /// Reconstitute a descriptor emitted by the build-time lowerer. The bytes
    /// and digest are pinned by the consumer together in its binary.
    pub fn embedded(bytes: &'static [u8], digest: &'static str) -> Result<Self, ReadFault> {
        let invalid = || {
            error(
                ErrorKind::Invalid("invalid embedded descriptor"),
                Span::default(),
            )
        };
        if digest_hex(bytes) != digest {
            return Err(invalid());
        }
        let (version, module, types): (u8, String, Vec<Nominal>) =
            serde_json::from_slice(bytes).map_err(|_| invalid())?;
        if version != 1 || !matches!(types.first().map(|n| &n.body), Some(Body::Record(_))) {
            return Err(invalid());
        }
        Ok(Self {
            module,
            types,
            digest: digest.into(),
            validation: None,
        })
    }
}

fn digest_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Debug)]
pub struct Document<'s> {
    pub schema: &'s Descriptor,
    pub value: Value,
    syntax: SyntaxFile,
    index: read::Index<'s>,
}
#[derive(Clone, Copy)]
struct Site<'a>(Item<'a>, NodeId);
impl<'a> Site<'a> {
    fn kids(self) -> impl ExactSizeIterator<Item = Site<'a>> + Clone {
        self.0
            .tree
            .children(self.1)
            .iter()
            .map(move |&id| Self(self.0, id))
    }
    fn kind(self) -> NodeKind {
        self.0.tree.node(self.1).kind
    }
    fn token(self) -> Option<&'a str> {
        self.0
            .tree
            .node(self.1)
            .token
            .map(|t| self.0.tree.token_text(self.0.text, t))
    }
    fn span(self) -> Span {
        self.0.tree.node(self.1).origin.span
    }
    fn words(self) -> impl Iterator<Item = &'a str> {
        self.0
            .tree
            .node(self.1)
            .origin
            .tokens
            .clone()
            .filter(move |&i| !self.0.tree.tokens[i as usize].kind.is_trivia())
            .map(move |i| self.0.tree.token_text(self.0.text, TokenId(i)))
    }
    fn error(self, msg: &'static str) -> ReadFault {
        error(ErrorKind::Invalid(msg), self.span())
    }
}
fn error(kind: ErrorKind, span: Span) -> ReadFault {
    ReadFault { kind, span }
}
#[cfg(test)]
mod tests;

#[cfg(test)]
hirsel_guard::install!();

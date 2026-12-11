//! The field plan of a construction (LANG-9): a label selects a field, not a position.
//! Body constructors, manifest constants and compact literals share this one planner.
//! It reads only the written operands, so no operand runs for a malformed plan. The plan
//! keeps source order, which is evaluation order (LANG-6). Callers index fields, layout,
//! anchors and installation by the declared ordinal.

use hirsel_core_syntax::NodeId;

use crate::decls::FieldDecl;

/// A written construction operand as its caller classifies it.
#[derive(Clone, Copy)]
pub(crate) enum Operand<'s> {
    /// `name: operand`.
    Labelled(&'s str, NodeId),
    /// A bare local `name`, which is `name: name`; constants have no puns.
    Pun(&'s str),
    /// Any other unlabelled operand.
    Other,
}

/// One written operand: its argument node, its field's declared ordinal and the
/// expression that is evaluated.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Supplied {
    pub arg: NodeId,
    pub field: usize,
    pub operand: NodeId,
}

/// The first reason a plan is malformed, in source order; `Missing` comes last.
pub(crate) enum PlanError {
    /// A label, or a pun, names no live field. `expected` lists the unsupplied fields.
    Unknown {
        arg: NodeId,
        written: String,
        expected: String,
        live: String,
    },
    /// The second operand for a field; `first` is the operand that supplied it.
    Duplicate {
        arg: NodeId,
        first: NodeId,
        name: String,
    },
    /// An unlabelled operand that is not a pun; `expected` as for `Unknown`.
    Unlabelled { arg: NodeId, expected: String },
    /// A label on a positional payload.
    Labelled { arg: NodeId, written: String },
    /// The fields no operand supplied, in declaration order.
    Missing { names: Vec<String> },
}

/// The plan of `args` against `fields`. A positional payload is planned by position; its
/// arity is the caller's (LANG-11). A labelled one takes any order of the live fields,
/// each exactly once.
pub(crate) fn plan<const COMPLETE: bool>(
    fields: &[FieldDecl],
    labelled: bool,
    args: &[NodeId],
    operands: &[Operand<'_>],
) -> Result<Vec<Supplied>, PlanError> {
    if !labelled {
        return args
            .iter()
            .zip(operands)
            .enumerate()
            .map(|(field, (&arg, operand))| match operand {
                Operand::Labelled(written, _) => Err(PlanError::Labelled {
                    arg,
                    written: format!("{written}:"),
                }),
                _ => Ok(Supplied {
                    arg,
                    field,
                    operand: arg,
                }),
            })
            .collect();
    }
    let ordinal = |name: &str| fields.iter().position(|f| f.name == name);
    let named = |operand: &Operand<'_>| match *operand {
        Operand::Labelled(name, _) | Operand::Pun(name) => ordinal(name),
        Operand::Other => None,
    };
    let mut named_anywhere = vec![false; fields.len()];
    for operand in operands {
        if let Some(i) = named(operand) {
            named_anywhere[i] = true;
        }
    }
    let unsupplied: Vec<&str> = fields
        .iter()
        .zip(&named_anywhere)
        .filter(|(_, named)| !**named)
        .map(|(f, _)| f.name.as_str())
        .collect();
    let labels = |names: &mut dyn Iterator<Item = &str>| {
        names
            .map(|n| format!("{n}:"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let live = labels(&mut fields.iter().map(|f| f.name.as_str()));
    let expected = if unsupplied.is_empty() {
        live.clone()
    } else {
        labels(&mut unsupplied.iter().copied())
    };
    let mut first: Vec<Option<NodeId>> = vec![None; fields.len()];
    let mut plan = Vec::with_capacity(args.len());
    for (&arg, operand) in args.iter().zip(operands) {
        let (name, operand) = match *operand {
            Operand::Labelled(name, operand) => (name, operand),
            Operand::Pun(name) => (name, arg),
            Operand::Other => {
                return Err(PlanError::Unlabelled {
                    arg,
                    expected: unsupplied.first().map_or(live.clone(), |n| format!("{n}:")),
                });
            }
        };
        let Some(field) = ordinal(name) else {
            return Err(PlanError::Unknown {
                arg,
                written: format!("{name}:"),
                expected,
                live,
            });
        };
        if let Some(first) = first[field] {
            return Err(PlanError::Duplicate {
                arg,
                first,
                name: name.to_owned(),
            });
        }
        first[field] = Some(arg);
        plan.push(Supplied {
            arg,
            field,
            operand,
        });
    }
    if COMPLETE && plan.len() < fields.len() {
        let names = unsupplied.iter().map(|n| (*n).to_owned()).collect();
        return Err(PlanError::Missing { names });
    }
    Ok(plan)
}

impl PlanError {
    /// The refusal's message.
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Unknown { written, live, .. } => {
                let name = written.trim_end_matches(':');
                format!("there is no field `{name}` here; the fields are {live}")
            }
            Self::Duplicate { name, .. } => format!("the field `{name}` is supplied twice"),
            Self::Unlabelled { expected, .. } => {
                format!("this operand is not a field pun; label it, as `{expected}`")
            }
            Self::Labelled { .. } => "this payload is not labelled".to_owned(),
            Self::Missing { names } => {
                let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
                format!("the fields {} are not supplied", names.join(", "))
            }
        }
    }
    /// The written fact and the required one, when the refusal compares them (PROG-7).
    pub(crate) fn comparison(&self) -> Option<(String, String)> {
        match self {
            Self::Unknown {
                written, expected, ..
            } => Some((written.clone(), expected.clone())),
            Self::Unlabelled { expected, .. } => Some(("positional".to_owned(), expected.clone())),
            Self::Labelled { written, .. } => Some((written.clone(), "positional".to_owned())),
            Self::Missing { .. } | Self::Duplicate { .. } => None,
        }
    }
    /// The operand it is reported at; `None` for a missing field, reported at `)`.
    pub(crate) fn at(&self) -> Option<NodeId> {
        match self {
            Self::Unknown { arg, .. }
            | Self::Duplicate { arg, .. }
            | Self::Unlabelled { arg, .. }
            | Self::Labelled { arg, .. } => Some(*arg),
            Self::Missing { .. } => None,
        }
    }
}

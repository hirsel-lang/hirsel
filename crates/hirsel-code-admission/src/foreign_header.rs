mod outcome;
pub use outcome::Outcome;

use hirsel_core_ids::{DefPath, ForeignThread};
use hirsel_core_ir::{Loan, Module, Param, PlaceTy, Result_, Signature};
use hirsel_core_layout::{Body, Carried, FieldTy, Repr, Scalar, Ty};

#[derive(Clone, Copy)]
pub enum Argument<'a> {
    Scalar(Scalar),
    List { element: Scalar, mutable: bool },
    Handle { kind: &'a str, release: bool },
    Dir,
}

#[derive(Clone, Copy)]
pub enum Return<'a> {
    Bytes,
    Unit,
    Scalar(Scalar),
    New(&'a str),
    Instance(&'a str),
}

/// A PROG-9 header as carried by a foreign leaf. Admission and codegen must
/// interpret the same header the archive's ABI text was checked against.
/// `state` is the contained interface's host state from its FFI-16 table: the
/// header's `mut s: S` after `Foreign`, which never crosses into the guest.
pub struct Abi<'a> {
    contained: bool,
    pub interface: &'a str,
    pub waits: bool,
    pub instance: bool,
    pub state: Option<&'a str>,
    arguments: &'a str,
    pub result: Return<'a>,
}

impl<'a> Abi<'a> {
    pub fn declares_bytes(header: &str) -> bool {
        split(header).is_some_and(|(_, _, _, result)| {
            result == "core@1/core/Result[core@1/core/List[u8],core@1/foreign/GuestStop]"
        })
    }

    pub fn declares_waits(header: &str) -> bool {
        split(header).is_some_and(|(_, _, waits, _)| waits)
    }

    pub fn parse(header: &'a str, contained: bool, state: Option<&'a str>) -> Option<Self> {
        let (interface, arguments, waits, result) = split(header)?;
        let result = if contained {
            result
                .strip_prefix("core@1/core/Result[")?
                .strip_suffix(",core@1/foreign/GuestStop]")?
        } else {
            result
        };
        let interface = definition_path(
            interface
                .strip_prefix("core@1/core/Foreign[")?
                .strip_suffix(']')?,
        )?;
        let mut instance = false;
        let arguments = if contained && arguments.starts_with("mut core@1/foreign/Instance[") {
            let tail = arguments
                .strip_prefix("mut core@1/foreign/Instance[")?
                .strip_prefix(interface)?
                .strip_prefix(']')?;
            instance = true;
            if tail.is_empty() {
                ""
            } else {
                tail.strip_prefix(',').filter(|s| !s.is_empty())?
            }
        } else {
            arguments
        };
        let instantiate = contained
            && result
                .strip_prefix("core@1/foreign/Instance[")
                .and_then(|s| s.strip_suffix(']'))
                == Some(interface);
        if instantiate && (instance || !arguments.is_empty()) {
            return None;
        }
        let state = if instantiate { None } else { state };
        let arguments = match state {
            None => arguments,
            Some(state) => {
                let rest = arguments.strip_prefix("mut ")?.strip_prefix(state)?;
                match rest.strip_prefix(',') {
                    Some("") => return None,
                    Some(rest) => rest,
                    None if rest.is_empty() => rest,
                    None => return None,
                }
            }
        };
        let result = match result {
            _ if instantiate => Return::Instance(interface),
            "core@1/core/List[u8]" if contained => Return::Bytes,
            "()" => Return::Unit,
            scalar if ffi_scalar(scalar).is_some() => Return::Scalar(ffi_scalar(scalar)?),
            result => Return::New(handle_kind(
                result
                    .strip_prefix("core@1/core/Option[")?
                    .strip_suffix(']')?,
            )?),
        };
        let mut releases = 0;
        let mut count = 0;
        if !arguments.is_empty() {
            for argument in arguments.split(',') {
                match argument_kind(argument)? {
                    Argument::Dir if contained => return None,
                    Argument::Handle { release: true, .. } => releases += 1,
                    _ => {}
                }
                count += 1;
            }
        }
        if releases != 0 && (count != 1 || matches!(result, Return::New(_) | Return::Bytes)) {
            return None;
        }
        let abi = Self {
            contained,
            interface,
            waits,
            instance,
            state,
            arguments,
            result,
        };
        if state.is_some() && abi.handles() {
            return None;
        }
        Some(abi)
    }

    pub(crate) fn handles(&self) -> bool {
        matches!(self.result, Return::New(_))
            || (self.arguments()).any(|argument| matches!(argument, Argument::Handle { .. }))
    }

    pub fn arguments(&self) -> impl Iterator<Item = Argument<'a>> {
        self.arguments
            .split_terminator(',')
            .map(|arg| argument_kind(arg).unwrap())
    }

    pub fn line(&self, symbol: &str, thread: ForeignThread) -> String {
        let mode = match thread {
            ForeignThread::Any => {
                if self.waits {
                    "waits"
                } else {
                    "stack"
                }
            }
            ForeignThread::Own => "own",
            ForeignThread::Initial => "initial",
        };
        self.format_line(symbol, mode)
    }

    pub fn contained_line(&self, symbol: &str) -> String {
        self.format_line(symbol, "contained")
    }

    fn format_line(&self, symbol: &str, mode: &str) -> String {
        let args: Vec<_> = self
            .arguments()
            .map(|arg| match arg {
                Argument::Scalar(s) => s.name().to_owned(),
                Argument::List {
                    element,
                    mutable: false,
                } => format!("list {}", element.name()),
                Argument::List {
                    element,
                    mutable: true,
                } => format!("mut list {}", element.name()),
                Argument::Dir => "dir".into(),
                Argument::Handle { kind, release } => {
                    let mode = if release { "take" } else { "handle" };
                    format!("{mode} {kind}")
                }
            })
            .collect();
        let result = match self.result {
            Return::Instance(_) => "instance".into(),
            Return::Bytes => "bytes".into(),
            Return::Unit => "()".into(),
            Return::Scalar(s) => s.name().to_owned(),
            Return::New(kind) => format!("new {kind}"),
        };
        format!("{symbol} {mode} ({}) -> {result}", args.join(", "))
    }

    pub fn matches_slot(&self, slot: &Signature, module: &Module) -> bool {
        let Some((&Param::Value(Ty::Scalar(Scalar::U64)), params)) = slot.params.split_first()
        else {
            return false;
        };
        let params = if self.instance {
            let Some((
                &Param::Address {
                    place: PlaceTy::Declared(id),
                    loan: Loan::Mut,
                },
                rest,
            )) = params.split_first()
            else {
                return false;
            };
            if !module
                .types
                .get(id.index())
                .is_some_and(|shape| matches_instance(shape, self.interface))
            {
                return false;
            }
            rest
        } else {
            params
        };
        let params = match self.state {
            None => params,
            Some(state) => match params.split_first() {
                Some((&state_param, rest)) if is_state(state_param, module, state) => rest,
                _ => return false,
            },
        };
        if slot.never || !slot.anchors.is_empty() || params.len() != self.arguments().count() {
            return false;
        }
        if !params.iter().zip(self.arguments()).all(|(&param, arg)| match arg {
            Argument::Scalar(s) => param == Param::Value(Ty::Scalar(s)),
            Argument::Handle { .. } | Argument::Dir => param == Param::Value(Ty::Scalar(Scalar::U64)),
            Argument::List { element, mutable } => {
                let Param::Address { place: PlaceTy::Declared(ty), loan } = param else {
                    return false;
                };
                let shape = &module.types[ty.index()];
                let items = |ty: &FieldTy| {
                    matches!(ty, FieldTy::Seq(item) if **item == FieldTy::Scalar(element))
                };
                loan == (if mutable { Loan::Mut } else { Loan::View })
                    && shape
                        .name
                        .strip_prefix("core@1/core/List[")
                        .and_then(|rest| rest.strip_suffix(']'))
                        == Some(element.name())
                    && shape.carried == Carried::Address
                    && shape.repr == Repr::Own
                    && matches!(&shape.body, Body::Record(fields) if matches!(fields.as_slice(), [field] if items(&field.ty)))
                    && shape.held.as_ref().is_some_and(items)
                    && shape.finalizer.is_none()
            }
        }) {
            return false;
        }
        if self.contained {
            return Outcome::GuestStop.matches(self.result, slot, module);
        }
        match self.result {
            Return::Instance(_) | Return::Bytes => false,
            Return::Unit => slot.results.is_empty() && slot.dest.is_none(),
            Return::Scalar(s) => {
                slot.results == [Result_::Value(Ty::Scalar(s))] && slot.dest.is_none()
            }
            Return::New(kind) => {
                slot.results.is_empty()
                    && slot.dest.is_some_and(|ty| {
                        module
                            .types
                            .get(ty.index())
                            .is_some_and(|shape| matches_option(shape, module, kind))
                    })
            }
        }
    }
}

fn matches_instance(shape: &hirsel_core_layout::Shape, interface: &str) -> bool {
    shape
        .name
        .strip_prefix("core@1/foreign/Instance[")
        .and_then(|s| s.strip_suffix(']'))
        .is_some_and(|name| names_kind(name, interface))
        && shape.repr == Repr::Resource
        && shape.carried == Carried::Address
        && shape.finalizer.is_some()
        && !shape.send
        && shape.clone.is_none()
        && shape.codec.is_none()
        && shape.held.is_none()
        && matches!(&shape.body, Body::Record(fields) if matches!(fields.as_slice(), [id,generation]
            if id.name=="id" && generation.name=="generation" && id.ty==FieldTy::Scalar(Scalar::U64) && generation.ty==id.ty))
}

fn matches_option(shape: &hirsel_core_layout::Shape, module: &Module, kind: &str) -> bool {
    let Body::Variant(cases) = &shape.body else {
        return false;
    };
    let [none, some] = cases.as_slice() else {
        return false;
    };
    let [field] = some.fields.as_slice() else {
        return false;
    };
    let FieldTy::Inline(id) = field.ty else {
        return false;
    };
    let Some(ptr) = module.types.get(id.index()) else {
        return false;
    };
    shape
        .name
        .strip_prefix("core@1/core/Option[")
        .and_then(|s| s.strip_suffix(']'))
        == Some(ptr.name.as_str())
        && hirsel_core_layout::foreign_kind(ptr).is_some_and(|row| names_kind(row, kind))
        && shape.carried == Carried::Address
        && shape.repr == Repr::Own
        && shape.held.is_none()
        && shape.finalizer.is_none()
        && none.name == "None"
        && none.fields.is_empty()
        && some.name == "Some"
}

fn split(header: &str) -> Option<(&str, &str, bool, &str)> {
    let inner = header.strip_prefix('(')?;
    let mut depth = 0usize;
    let close = inner.bytes().position(|byte| match byte {
        b'[' | b'(' => {
            depth += 1;
            false
        }
        b']' => {
            depth = depth.saturating_sub(1);
            false
        }
        b')' if depth == 0 => true,
        b')' => {
            depth -= 1;
            false
        }
        _ => false,
    })?;
    let (parameters, tail) = (&inner[..close], &inner[close + 1..]);
    let (waits, tail) = tail
        .strip_prefix("waits")
        .map_or((false, tail), |t| (true, t));
    let result = tail.strip_prefix("->")?;
    let (interface, arguments) = match parameters.split_once(',') {
        Some((_, "")) => return None,
        Some(parts) => parts,
        None => (parameters, ""),
    };
    Some((interface, arguments, waits, result))
}

/// FFI-12: why a contained header does not take its interface's host state
/// `state` as `mut s: S` immediately after `Foreign`, or takes host state the
/// interface does not have. `None` when it agrees.
pub fn contained_state_refusal(header: &str, state: Option<&str>) -> Option<String> {
    if Abi::parse(header, true, state).is_some() {
        return None;
    }
    let Some((_, arguments, _, result)) = split(header) else {
        return Some("is not a PROG-9 foreign header".into());
    };
    if !result.starts_with("core@1/core/Result[") || !result.ends_with(",core@1/foreign/GuestStop]")
    {
        return Some("must return Result[T, foreign.GuestStop]".into());
    }
    let unexpected = || Some("is not a contained foreign header".into());
    match state {
        Some(state) => {
            let first = arguments.strip_prefix("mut ").and_then(|rest| {
                rest.strip_prefix(state)
                    .filter(|rest| rest.is_empty() || rest.starts_with(','))
            });
            Some(match first {
                None => format!(
                    "does not take mut s: {state} immediately after Foreign, \
                     the host state its interface's import targets take"
                ),
                Some(_) => format!(
                    "takes or makes a foreign handle, which no function of an \
                     interface with host state {state} does"
                ),
            })
        }
        None => {
            let Some(first) = top_level(arguments)
                .next()
                .and_then(|a| a.strip_prefix("mut "))
            else {
                return unexpected();
            };
            Some(format!(
                "takes host state {first}, which no import target of its interface takes"
            ))
        }
    }
}

/// The comma-separated items of a PROG-9 list, split outside brackets.
fn top_level(text: &str) -> impl Iterator<Item = &str> {
    let mut depth = 0usize;
    let mut start = 0;
    let mut at = 0;
    std::iter::from_fn(move || {
        if start > text.len() {
            return None;
        }
        for (offset, byte) in text.as_bytes()[at..].iter().enumerate() {
            match byte {
                b'[' | b'(' => depth += 1,
                b']' | b')' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    let end = at + offset;
                    let item = &text[start..end];
                    start = end + 1;
                    at = start;
                    return Some(item);
                }
                _ => {}
            }
        }
        let item = &text[start..];
        start = text.len() + 1;
        Some(item)
    })
}

/// Whether a signature's parameter is the exclusive place of the host state
/// whose PROG-9 type text is `state`.
pub fn is_state(param: Param, module: &Module, state: &str) -> bool {
    let Param::Address {
        place,
        loan: Loan::Mut,
    } = param
    else {
        return false;
    };
    match place {
        PlaceTy::Value(Ty::Scalar(scalar)) => scalar.name() == state,
        PlaceTy::Declared(ty) => module
            .types
            .get(ty.index())
            .and_then(|shape| type_text(&shape.name))
            .is_some_and(|text| text == state),
        PlaceTy::Value(_) => false,
    }
}

/// A layout row's type name, as `Display` spells paths and `, ` separates
/// arguments, in PROG-9's type text.
fn type_text(name: &str) -> Option<String> {
    fn item(name: &str, out: &mut String) -> Option<()> {
        if let Some(inner) = name.strip_prefix('(') {
            out.push('(');
            list(inner.strip_suffix(')')?, out)?;
            out.push(')');
            return Some(());
        }
        let (head, arguments) = match name.split_once('[') {
            Some((head, rest)) => (head, Some(rest.strip_suffix(']')?)),
            None => (name, None),
        };
        if Scalar::from_name(head).is_some()
            || head == "Inline"
            || head.bytes().all(|b| b.is_ascii_digit())
        {
            out.push_str(head);
        } else {
            out.push_str(&DefPath::from_full(head)?.definition_identity());
        }
        if let Some(arguments) = arguments {
            out.push('[');
            list(arguments, out)?;
            out.push(']');
        }
        Some(())
    }
    fn list(text: &str, out: &mut String) -> Option<()> {
        if text.is_empty() {
            return Some(());
        }
        for (index, part) in top_level(text).enumerate() {
            if index > 0 {
                out.push(',');
            }
            item(part.trim_start(), out)?;
        }
        Some(())
    }
    let mut out = String::new();
    item(name, &mut out)?;
    Some(out)
}

fn argument_kind(text: &str) -> Option<Argument<'_>> {
    if text == "core@1/core/Dir" {
        return Some(Argument::Dir);
    }
    if let Some(element) = text
        .strip_prefix("core@1/core/List[")
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(ffi_scalar)
    {
        return Some(Argument::List {
            element,
            mutable: false,
        });
    }
    if let Some(element) = text
        .strip_prefix("mut core@1/core/List[")
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(ffi_scalar)
    {
        return Some(Argument::List {
            element,
            mutable: true,
        });
    }
    if let Some(scalar) = ffi_scalar(text) {
        return Some(Argument::Scalar(scalar));
    }
    let (value, release) = text
        .strip_prefix("take ")
        .map_or((text, false), |value| (value, true));
    Some(Argument::Handle {
        kind: handle_kind(value)?,
        release,
    })
}

fn ffi_scalar(text: &str) -> Option<Scalar> {
    Scalar::from_name(text).filter(|s| !matches!(s, Scalar::Bool | Scalar::Char))
}

/// Whether a layout row's kind, spelled as `Display` writes a path, is the header's kind,
/// spelled as PROG-9's identity text.
fn names_kind(row: &str, kind: &str) -> bool {
    DefPath::from_full(row).is_some_and(|path| path.definition_identity() == kind)
}

fn handle_kind(text: &str) -> Option<&str> {
    definition_path(
        text.strip_prefix("core@1/foreign/Ptr[")?
            .strip_suffix(']')?,
    )
}

fn definition_path(text: &str) -> Option<&str> {
    (text
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"_@/%.-".contains(&b))
        && DefPath::from_full(text).is_some())
    .then_some(text)
}

pub fn c_scalar(scalar: Scalar) -> &'static str {
    match scalar {
        Scalar::I8 => "int8_t",
        Scalar::I16 => "int16_t",
        Scalar::I32 => "int32_t",
        Scalar::I64 => "int64_t",
        Scalar::U8 => "uint8_t",
        Scalar::U16 => "uint16_t",
        Scalar::U32 => "uint32_t",
        Scalar::U64 => "uint64_t",
        Scalar::F32 => "float",
        Scalar::F64 => "double",
        Scalar::Bool | Scalar::Char => unreachable!("not FFI-5 scalars"),
    }
}

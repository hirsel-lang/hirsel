use super::Return;
use hirsel_core_ir::{Module, Signature};
use hirsel_core_layout::{
    Body, Carried, FieldTy, Repr, Scalar, Shape, abi_layout::contained_v4 as v4,
};

#[derive(Clone, Copy)]
pub enum Outcome {
    GuestStop,
    Request,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Self::GuestStop => "core@1/foreign/GuestStop",
            Self::Request => "core@1/foreign/Request",
        }
    }

    pub fn cases(self) -> &'static [&'static str] {
        match self {
            Self::GuestStop => &[
                "Unreachable",
                "MemoryOutOfBounds",
                "TableOutOfBounds",
                "IndirectCallToNull",
                "BadSignature",
                "IntegerOverflow",
                "IntegerDivisionByZero",
                "BadConversionToInteger",
                "StackOverflow",
                "RequestedExit",
                "RequestedTrap",
            ],
            Self::Request => &["RequestExit", "RequestTrap"],
        }
    }

    pub fn exit(self) -> usize {
        match self {
            Self::GuestStop => v4::REQUESTED_EXIT.into(),
            Self::Request => v4::REQUEST_EXIT.into(),
        }
    }

    pub(crate) fn matches(self, reply: Return<'_>, slot: &Signature, module: &Module) -> bool {
        let Some(row) = slot.dest.and_then(|id| module.types.get(id.index())) else {
            return false;
        };
        if !slot.results.is_empty() || !plain(row, Carried::Address) {
            return false;
        }
        let Body::Variant(cases) = &row.body else {
            return false;
        };
        let [ok, error] = cases.as_slice() else {
            return false;
        };
        let ([value], [stop]) = (ok.fields.as_slice(), error.fields.as_slice()) else {
            return false;
        };
        let FieldTy::Inline(id) = stop.ty else {
            return false;
        };
        let Some(stop) = module.types.get(id.index()) else {
            return false;
        };
        let Some((inner, error_name)) = row
            .name
            .strip_prefix("core@1/core/Result[")
            .and_then(|s| s.strip_suffix(']'))
            .and_then(|s| s.rsplit_once(", "))
        else {
            return false;
        };
        ok.name == "Ok"
            && error.name == "Error"
            && error_name == self.name()
            && self.matches_error(stop)
            && matches_reply(reply, inner, &value.ty, module)
    }

    fn matches_error(self, shape: &Shape) -> bool {
        let Body::Variant(cases) = &shape.body else {
            return false;
        };
        plain(shape, Carried::Address) && shape.name == self.name()
            && cases.len() == self.cases().len()
            && cases.iter().zip(self.cases()).enumerate().all(|(index, (case, name))| {
                case.name == *name && if index == self.exit() {
                    matches!(case.fields.as_slice(), [code] if code.ty == FieldTy::Scalar(Scalar::U32))
                } else {
                    case.fields.is_empty()
                }
            })
    }
}

fn plain(shape: &Shape, carried: Carried) -> bool {
    shape.repr == Repr::Own
        && shape.carried == carried
        && shape.held.is_none()
        && shape.finalizer.is_none()
        && shape.clone.is_none()
}

fn matches_reply(reply: Return<'_>, name: &str, ty: &FieldTy, module: &Module) -> bool {
    if let Return::Scalar(s) = reply {
        return name == s.name() && *ty == FieldTy::Scalar(s);
    }
    let FieldTy::Inline(id) = ty else {
        return false;
    };
    let Some(row) = module.types.get(id.index()).filter(|row| row.name == name) else {
        return false;
    };
    match reply {
        Return::Bytes => {
            let bytes = FieldTy::Seq(Box::new(FieldTy::Scalar(Scalar::U8)));
            name == "core@1/core/List[u8]"
                && row.carried == Carried::Address
                && row.repr == Repr::Own
                && row.held.as_ref() == Some(&bytes)
                && row.finalizer.is_none()
                && matches!(&row.body, Body::Record(fields) if matches!(fields.as_slice(),[field] if field.ty == bytes))
        }
        Return::Unit => {
            name == "()"
                && plain(row, Carried::Nothing)
                && matches!(&row.body, Body::Record(fields) if fields.is_empty())
        }
        Return::Instance(interface) => super::matches_instance(row, interface),
        Return::New(kind) => super::matches_option(row, module, kind),
        Return::Scalar(_) => unreachable!(),
    }
}

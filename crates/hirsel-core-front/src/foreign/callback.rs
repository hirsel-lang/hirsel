use crate::decls::{
    H_CAPABILITY, H_OPAQUE, H_RAW_HANDLE, H_REGION, H_RESOURCE, H_SCOPED, bounded, holds_of,
};
use crate::{FnDecl, Mode, Program, TyId, TyKind};
use hirsel_core_layout::Scalar;
use hirsel_core_layout::abi_layout::contained_v4::Lane;

/// FFI-12: what an import target takes and returns across a contained
/// crossing. `state` is the PROG-9 type text of its host state `S`, `None` for
/// unit state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallbackLanes {
    pub state: Option<String>,
    pub params: Vec<Lane>,
    pub result: Option<Lane>,
    pub requesting: bool,
    pub waits: bool,
}

impl CallbackLanes {
    pub fn is_allocator(&self) -> bool {
        self.state.as_deref() == Some("u64")
            && self.params == [Lane::U32; 6]
            && self.result == Some(Lane::U64)
            && !self.requesting
            && !self.waits
    }
}

impl Program<'_> {
    pub fn contained_callback(&self, function: &FnDecl) -> Result<CallbackLanes, String> {
        if !function.visibility.is_public() {
            return Err(format!("{} is private", function.path));
        }
        if !function.generics.is_empty() {
            return Err(format!("{} is generic", function.path));
        }
        if function.body.is_none() {
            return Err(format!("{} has no body", function.path));
        }
        let memory = |index: usize| {
            function
                .params
                .get(index)
                .is_some_and(|param| self.is_guest_memory(param.ty))
        };
        let (state, rest) = match function.params.first() {
            Some(_) if memory(0) => (None, &function.params[..]),
            Some(first) if memory(1) => {
                if first.mode != Mode::Mut {
                    return Err(format!(
                        "{} takes its host state other than mut",
                        function.path
                    ));
                }
                let state = self.host_state(first.ty).ok_or_else(|| {
                    format!(
                        "{} takes host state {}, which is not closed owned data",
                        function.path,
                        self.index.symbols.text(first.name),
                    )
                })?;
                (Some(state), &function.params[1..])
            }
            _ => {
                return Err(format!(
                    "{} does not take mut m: foreign.GuestMemory first",
                    function.path
                ));
            }
        };
        if rest[0].mode != Mode::Mut {
            return Err(format!(
                "{} takes its guest memory other than mut",
                function.path
            ));
        }
        let lanes = &rest[1..];
        let params = lanes
            .iter()
            .map(|param| {
                let lane =
                    (self.lane(param.ty)).filter(|_| param.mode == Mode::View && !param.bytes);
                lane.ok_or_else(|| {
                    format!(
                        "{} takes {}, which is not a by-value i32, u32, i64, u64, f32 or f64",
                        function.path,
                        self.index.symbols.text(param.name),
                    )
                })
            })
            .collect::<Result<_, _>>()?;
        let request = self.outcome(function.result, "foreign.Request");
        let reply = request.unwrap_or(function.result);
        let result = match self.types.kind(reply) {
            TyKind::Unit => None,
            _ => Some(self.lane(reply).ok_or_else(|| {
                format!(
                    "{} returns other than (), i32, u32, i64, u64, f32 or f64 or such a result in Result[R, foreign.Request]",
                    function.path
                )
            })?),
        };
        Ok(CallbackLanes {
            state,
            params,
            result,
            requesting: request.is_some(),
            waits: function.waits,
        })
    }

    /// FFI-12: `S`'s PROG-9 type text when it is closed owned data: no
    /// borrowed storage, resource, capability, region, foreign pointer,
    /// callable or user finalizer at any depth.
    pub(crate) fn host_state(&self, ty: TyId) -> Option<String> {
        let forbidden = H_RESOURCE | H_CAPABILITY | H_SCOPED | H_REGION | H_OPAQUE | H_RAW_HANDLE;
        if holds_of(&self.decls, &self.types, ty, &mut bounded(&[])) & forbidden != 0
            || self.holds_function(ty)
            || self.finalizes(ty)
        {
            return None;
        }
        crate::identity::closed_type_text(&self.decls, &self.types, ty)
    }

    fn finalizes(&self, ty: TyId) -> bool {
        let mut stack = vec![ty];
        let mut seen = std::collections::HashSet::new();
        while let Some(ty) = stack.pop() {
            if !seen.insert(ty) {
                continue;
            }
            match self.types.kind(ty) {
                TyKind::Tuple(xs) => stack.extend(xs.iter().copied()),
                TyKind::Array(x, _) | TyKind::View(x) | TyKind::Anchored(x, _) => stack.push(*x),
                TyKind::Adt(d, args) => {
                    let decl = &self.decls[d.index()];
                    if decl.finalizer.is_some() {
                        return true;
                    }
                    stack.extend(args.iter().copied());
                    stack.extend(
                        decl.all_fields()
                            .map(|field| field.ty)
                            .filter(|&field| !matches!(self.types.kind(field), TyKind::Param(_))),
                    );
                }
                _ => {}
            }
        }
        false
    }

    pub(crate) fn is_guest_memory(&self, ty: crate::TyId) -> bool {
        matches!(self.types.kind(ty), TyKind::Adt(d, args)
            if args.is_empty() && self.decls[d.index()].path.is_core("foreign.GuestMemory"))
    }

    fn lane(&self, ty: crate::TyId) -> Option<Lane> {
        Some(match self.types.kind(ty) {
            TyKind::Scalar(Scalar::I32) => Lane::I32,
            TyKind::Scalar(Scalar::U32) => Lane::U32,
            TyKind::Scalar(Scalar::I64) => Lane::I64,
            TyKind::Scalar(Scalar::U64) => Lane::U64,
            TyKind::Scalar(Scalar::F32) => Lane::F32,
            TyKind::Scalar(Scalar::F64) => Lane::F64,
            _ => return None,
        })
    }
}

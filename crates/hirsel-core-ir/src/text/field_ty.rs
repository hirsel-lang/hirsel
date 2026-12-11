use super::*;
use hirsel_core_layout::FieldTy;

pub(super) fn field_ty(f: &FieldTy) -> String {
    match f {
        FieldTy::Scalar(s) => s.name().into(),
        FieldTy::Vector(v) => format!("v{}x{}", v.lanes(), v.lane().name()),
        FieldTy::Inline(t) => format!("t{}", t.0),
        FieldTy::Box(t) => format!("box t{}", t.0),
        FieldTy::Seq(e) => format!("seq {}", field_ty(e)),
        FieldTy::Columns(e) => format!("columns {}", field_ty(e)),
        FieldTy::FrozenBytes => "frozen_bytes".into(),
        FieldTy::Rc(t) => format!("rc t{}", t.0),
        FieldTy::Arc(t) => format!("arc t{}", t.0),
        FieldTy::Shared(t) => format!("shared t{}", t.0),
        FieldTy::RegionRef(t) => format!("region_ref t{}", t.0),
        FieldTy::Array(e, n) => format!("array {n} {}", field_ty(e)),
        FieldTy::Fn(s) => format!("fn g{}", s.0),
        FieldTy::OwnFn(s) => format!("ownfn g{}", s.0),
        FieldTy::ScopedFn(s) => format!("scopedfn g{}", s.0),
        FieldTy::Dest => "dest".into(),
        FieldTy::Writer => "writer".into(),
        FieldTy::Code(s) => format!("code g{}", s.0),
        FieldTy::BorrowMut(p) => format!("borrow mut p{}", p.0),
        FieldTy::Ptr(p) => format!("ptr p{}", p.0),
        FieldTy::Descriptor(s) => format!("descriptor g{}", s.0),
        FieldTy::CodeSlot(s) => format!("codeslot g{}", s.0),
        FieldTy::View(e) => format!("view {}", field_ty(e)),
        FieldTy::Mut(e) => format!("mut {}", field_ty(e)),
        FieldTy::Handle(handle) => HANDLE_NAMES
            .iter()
            .find_map(|&(name, kind)| (*handle == kind).then_some(name))
            .expect("every Handle has a text spelling")
            .into(),
        FieldTy::Map(k, v) => format!("map {} {}", field_ty(k), field_ty(v)),
        FieldTy::Text => "text".into(),
        FieldTy::FixedSpan(e) => format!("fixed {}", field_ty(e)),
        FieldTy::SeqSpan(e) => format!("seqspan {}", field_ty(e)),
        FieldTy::IndexedSpan(e) => format!("indexed {}", field_ty(e)),
        FieldTy::Link(t) => format!("link t{}", t.0),
        FieldTy::Locator(t) => format!("locator {}", field_ty(t)),
    }
}

impl Line<'_> {
    pub(super) fn field_ty(&mut self) -> R<FieldTy> {
        let boxed = |l: &mut Self| l.field_ty().map(Box::new);
        Ok(match self.peek().ok_or("expected a field type")? {
            "box" | "rc" | "arc" | "shared" | "region_ref" | "link" => {
                let w = self.next()?;
                let t = self.tref()?;
                match w {
                    "box" => FieldTy::Box(t),
                    "rc" => FieldTy::Rc(t),
                    "arc" => FieldTy::Arc(t),
                    "shared" => FieldTy::Shared(t),
                    "region_ref" => FieldTy::RegionRef(t),
                    _ => FieldTy::Link(t),
                }
            }
            "frozen_bytes" => {
                self.next()?;
                FieldTy::FrozenBytes
            }
            "seq" | "columns" | "fixed" | "seqspan" | "indexed" | "view" | "mut" | "locator" => {
                let w = self.next()?;
                let e = boxed(self)?;
                match w {
                    "view" => FieldTy::View(e),
                    "mut" => FieldTy::Mut(e),
                    "locator" => FieldTy::Locator(e),
                    "seq" => FieldTy::Seq(e),
                    "columns" => FieldTy::Columns(e),
                    "fixed" => FieldTy::FixedSpan(e),
                    "seqspan" => FieldTy::SeqSpan(e),
                    _ => FieldTy::IndexedSpan(e),
                }
            }
            "map" => {
                self.next()?;
                FieldTy::Map(boxed(self)?, boxed(self)?)
            }
            "array" => {
                self.next()?;
                let n = self.num::<u64>()?;
                FieldTy::Array(boxed(self)?, n)
            }
            "borrow" => {
                self.next()?;
                self.expect("mut")?;
                FieldTy::BorrowMut(self.ptr_ref()?)
            }
            "ptr" => {
                self.next()?;
                FieldTy::Ptr(self.ptr_ref()?)
            }
            "fn" | "ownfn" | "scopedfn" | "code" | "descriptor" | "codeslot" => {
                let w = self.next()?;
                let s = hirsel_core_layout::SigRef(self.id('g')?);
                match w {
                    "fn" => FieldTy::Fn(s),
                    "ownfn" => FieldTy::OwnFn(s),
                    "scopedfn" => FieldTy::ScopedFn(s),
                    "code" => FieldTy::Code(s),
                    "descriptor" => FieldTy::Descriptor(s),
                    _ => FieldTy::CodeSlot(s),
                }
            }
            w => {
                self.next()?;
                match w {
                    "dest" => FieldTy::Dest,
                    "writer" => FieldTy::Writer,
                    "text" => FieldTy::Text,
                    w => {
                        if let Some((lanes, lane)) =
                            w.strip_prefix('v').and_then(|t| t.split_once('x'))
                            && let Some(shape) = lanes
                                .parse()
                                .ok()
                                .zip(Scalar::from_name(lane))
                                .and_then(|(lanes, lane)| Vector::new(lane, lanes))
                        {
                            FieldTy::Vector(shape)
                        } else {
                            match (Scalar::from_name(w), w.strip_prefix('t').map(str::parse)) {
                                (Some(s), _) => FieldTy::Scalar(s),
                                (None, Some(Ok(n))) => {
                                    FieldTy::Inline(hirsel_core_layout::TypeRef(n))
                                }
                                _ => FieldTy::Handle(
                                    HANDLE_NAMES
                                        .iter()
                                        .find_map(|&(name, kind)| (w == name).then_some(kind))
                                        .ok_or_else(|| format!("unknown field type `{w}`"))?,
                                ),
                            }
                        }
                    }
                }
            }
        })
    }
}

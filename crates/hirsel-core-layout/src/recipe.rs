use std::cmp::Reverse;
mod carriage;
mod zero_sizes;
use carriage::carries;
use zero_sizes::ZeroSizes;

use crate::shape::{
    Body, Carried, Field, FieldTy, FuncRef, Handle, Repr, Row, Shape, Ty, TypeRef, Width,
};

pub const POINTER: u64 = 8;
const SEQ_CARRIER: u64 = 24;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum PhysicalLayout {
    #[default]
    Native64,
}

impl PhysicalLayout {
    pub const fn pointer_bytes(self) -> u64 {
        POINTER
    }

    pub fn held_size(
        self,
        shapes: &[Row],
        recipes: &[RecipeRow],
        holder: Repr,
        ty: &FieldTy,
    ) -> (u64, u64, u64) {
        measure(shapes, holder, ty, &|t| &recipes[t.index()]).expect("an accepted field type")
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Recipe {
    pub layout: Layout,
    pub logical_size: Option<u64>,
    pub plain: bool,
    pub has_buffer: bool,
    pub drop: Option<DropRecipe>,
}

pub type RecipeRow = std::sync::Arc<Recipe>;

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Layout {
    Fixed(Fixed),
    Compact(CompactSet),
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CompactSet {
    pub declared: Width,
    pub at: [Compact; 3],
}

impl CompactSet {
    pub fn at(&self, w: Width) -> &Compact {
        &self.at[w.index()]
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub offset: u64,
    pub width: u64,
    pub encoding: Encoding,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Encoding {
    Direct,
    /// Case `c != dataful` encodes as `start + (c - first) mod 2^(8*width)`; all other patterns mean `dataful`.
    Niche {
        dataful: u32,
        first: u32,
        last: u32,
        start: u64,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Niche {
    pub offset: u64,
    pub width: u64,
    pub start: u64,
    pub count: u64,
}

pub fn case_of(tag: &Tag, word: u64) -> u32 {
    let Encoding::Niche {
        dataful,
        first,
        last,
        start,
    } = tag.encoding
    else {
        return word as u32;
    };
    let mut relative = word.wrapping_sub(start);
    if tag.width < 8 {
        relative &= (1u64 << (8 * tag.width)) - 1;
    }
    if relative <= u64::from(last - first) {
        first + relative as u32
    } else {
        dataful
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Fixed {
    pub size: u64,
    pub align: u64,
    pub tag: Option<Tag>,
    pub offsets: Vec<Vec<u64>>,
    pub niche: Option<Niche>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Pos {
    At(u64),
    After { field: u32, plus: u64 },
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Size {
    Fixed(u64),
    FixedSpan {
        stride: u64,
    },
    SeqSpan,
    /// Stored byte length excludes the `count * W` offset trailer; holder extent includes it.
    IndexedSpan,
    Inline(TypeRef),
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct CField {
    pub pos: Pos,
    pub size: Size,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Compact {
    pub width: Width,
    pub tag: Option<Tag>,
    pub fields: Vec<Vec<CField>>,
    pub fixed_extent: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct FieldDrop {
    pub field: u32,
    pub offset: u64,
    pub ty: FieldTy,
}

/// Cleanup tests sequence capacity (not data pointer) because static literals have non-null data with capacity 0.
#[derive(Clone, Debug, Eq, PartialEq, Hash, serde::Serialize, serde::Deserialize)]
pub struct DropRecipe {
    pub finalizer: Option<FuncRef>,
    pub fields: Vec<Vec<FieldDrop>>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LayoutError {
    Cycle {
        ty: String,
    },
    Field {
        ty: String,
        field: String,
        why: &'static str,
    },
    TooLarge {
        ty: String,
    },
    Empty {
        ty: String,
    },
    Carried {
        ty: String,
    },
    LogicalRange {
        ty: String,
        field: String,
        bytes: u128,
    },
    NativeRange {
        ty: String,
        field: String,
        bytes: u128,
    },
}

fn tag_width(cases: usize) -> u64 {
    if cases <= 1 << 8 {
        1
    } else if cases <= 1 << 16 {
        2
    } else {
        4
    }
}

fn checked_align_up(n: u64, a: u64) -> Option<u64> {
    n.div_ceil(a).checked_mul(a)
}

fn wide_align_up(n: u128, a: u64) -> u128 {
    n.div_ceil(a.into()) * u128::from(a)
}

fn align_up(n: u64, a: u64) -> u64 {
    n.div_ceil(a) * a
}

mod budget;
pub use budget::{ComputeError, compute_budgeted};
pub fn compute(shapes: &[Row]) -> Result<Vec<RecipeRow>, LayoutError> {
    match compute_budgeted(shapes, |_| Ok::<_, std::convert::Infallible>(())) {
        Ok(rows) => Ok(rows),
        Err(ComputeError::Layout(error)) => Err(error),
        Err(ComputeError::Budget(never)) => match never {},
    }
}

struct Computed {
    rows: Vec<Option<RecipeRow>>,
    effects: std::cell::RefCell<Effects>,
}

#[derive(Default)]
struct Effects {
    /// 0 unknown, 1 order-free, 2 effectful.
    rows: Vec<u8>,
    pending: Vec<(TypeRef, usize)>,
    targets: Vec<TypeRef>,
    send: Sendable,
    zero: ZeroSizes,
}

impl Effects {
    fn effectful(&mut self, shapes: &[Row], root: TypeRef) -> bool {
        let Effects {
            rows,
            pending,
            targets,
            send,
            ..
        } = self;
        if rows.len() < shapes.len() {
            rows.resize(shapes.len(), 0);
        }
        match rows[root.index()] {
            1 => return false,
            2 => return true,
            _ => {}
        }

        pending.clear();
        rows[root.index()] = 3;
        pending.push((root, 0));
        let mut cursor = 0;
        let mut found = false;
        'walk: while let Some(&(t, _)) = pending.get(cursor) {
            let shape = &shapes[t.index()];
            if shape.repr == Repr::Resource || shape.finalizer.is_some() {
                found = true;
                break;
            }
            for f in shape_fields(shape) {
                targets.clear();
                if !owned_rows(shapes, send, &f.ty, targets) {
                    found = true;
                    break 'walk;
                }
                for &d in targets.iter() {
                    match rows[d.index()] {
                        2 => {
                            found = true;
                            break 'walk;
                        }
                        0 => {
                            rows[d.index()] = 3;
                            pending.push((d, cursor));
                        }
                        _ => {}
                    }
                }
            }
            cursor += 1;
        }
        if found {
            loop {
                let (t, parent) = pending[cursor];
                rows[t.index()] = 2;
                if cursor == 0 {
                    break;
                }
                cursor = parent;
            }
            for &(t, _) in pending.iter() {
                if rows[t.index()] == 3 {
                    rows[t.index()] = 0;
                }
            }
        } else {
            for &(t, _) in pending.iter() {
                rows[t.index()] = 1;
            }
        }
        found
    }
}

mod sendable;
use sendable::{Sendable, owned_rows};

#[derive(Clone, Copy, PartialEq)]
enum State {
    Todo,
    Visiting,
    Done,
}

fn visit(
    shapes: &[Row],
    root: TypeRef,
    state: &mut [State],
    order: &mut Vec<TypeRef>,
    stack: &mut Vec<TypeRef>,
) -> Result<(), LayoutError> {
    stack.push(root);
    while let Some(&t) = stack.last() {
        match state[t.index()] {
            State::Done => {
                stack.pop();
            }
            State::Visiting | State::Todo => {
                state[t.index()] = State::Visiting;
                let pending =
                    inline_deps(&shapes[t.index()]).find(|d| state[d.index()] != State::Done);
                if let Some(d) = pending {
                    if state[d.index()] == State::Visiting {
                        return Err(LayoutError::Cycle {
                            ty: shapes[t.index()].name.clone(),
                        });
                    }
                    stack.push(d);
                    continue;
                }
                order.push(t);
                state[t.index()] = State::Done;
                stack.pop();
            }
        }
    }
    Ok(())
}

mod inline_deps;
use inline_deps::{inline_deps, shape_fields};

fn cases(shape: &Shape) -> Vec<&[Field]> {
    match &shape.body {
        Body::Record(f) => vec![&f[..]],
        Body::Variant(c) => c.iter().map(|c| &c.fields[..]).collect(),
    }
}

fn done(out: &Computed, t: TypeRef) -> &Recipe {
    out.rows[t.index()]
        .as_deref()
        .expect("inline dependency computed first")
}

fn recipe(shapes: &[Row], this: TypeRef, out: &Computed) -> Result<Recipe, LayoutError> {
    let shape = &shapes[this.index()];
    let refused = || LayoutError::Carried {
        ty: shape.name.clone(),
    };
    if !carries(shapes, shape) {
        return Err(refused());
    }
    let recipe = match shape.repr {
        Repr::Compact(w) => compact(shapes, shape, w, out),
        _ => fixed(shapes, shape, this, out),
    }?;
    if let (Body::Variant(_), Carried::Value(t)) = (&shape.body, shape.carried) {
        let word = |f: &Fixed| {
            f.tag
                .is_some_and(|tag| tag.offset == 0 && tag.width == f.size)
                && matches!(t, Ty::Scalar(s) if s.size() == f.size)
        };
        if !matches!(&recipe.layout, Layout::Fixed(f) if word(f)) {
            return Err(refused());
        }
    }
    Ok(recipe)
}

fn err(shape: &Shape, f: &Field, why: &'static str) -> LayoutError {
    LayoutError::Field {
        ty: shape.name.clone(),
        field: f.name.clone(),
        why,
    }
}

fn field_order(repr: Repr, measured: &[(u64, u64, u64)]) -> Vec<usize> {
    let mut order: Vec<_> = (0..measured.len()).collect();
    if repr == Repr::Own {
        order.sort_unstable_by_key(|&i| {
            let (size, align, _) = measured[i];
            (Reverse(align), Reverse(size), i)
        });
    }
    order
}

fn place_in_order(
    measured: &[(u64, u64, u64)],
    order: &[usize],
    start: u64,
) -> Result<(Vec<u64>, u64), (usize, u128)> {
    let mut off = start;
    let mut offsets = vec![0; measured.len()];
    for &i in order {
        let (size, align, _) = measured[i];
        off = checked_align_up(off, align).ok_or_else(|| (i, wide_align_up(off.into(), align)))?;
        offsets[i] = off;
        off = off
            .checked_add(size)
            .ok_or_else(|| (i, u128::from(off) + u128::from(size)))?;
    }
    Ok((offsets, off))
}

fn place_row(
    shape: &Shape,
    row: &[Field],
    measured: &[(u64, u64, u64)],
    start: u64,
) -> Result<(Vec<u64>, u64), LayoutError> {
    let order;
    let order = match measured.len() {
        0 => &[][..],
        1 => &[0],
        _ => {
            order = field_order(shape.repr, measured);
            &order
        }
    };
    place_in_order(measured, order, start).map_err(|(i, bytes)| LayoutError::NativeRange {
        ty: shape.name.clone(),
        field: row[i].name.clone(),
        bytes,
    })
}

mod niche;

use niche::{best_niche, niche_layout};

fn fixed(
    shapes: &[Row],
    shape: &Shape,
    this: TypeRef,
    out: &Computed,
) -> Result<Recipe, LayoutError> {
    let rows = cases(shape);
    let variant = matches!(shape.body, Body::Variant(_));
    let get = |t: TypeRef| done(out, t);
    let mut measured = Vec::with_capacity(rows.len());
    for row in &rows {
        let mut m = Vec::with_capacity(row.len());
        for f in row.iter() {
            m.push(measure(shapes, shape.repr, &f.ty, &get).map_err(|error| error.at(shape, f))?);
        }
        measured.push(m);
    }
    let logical = logical_size(shape, &rows, &measured, variant)?;
    let fields_align = measured.iter().flatten().map(|&(_, a, _)| a).max();
    let niched = if variant {
        niche_layout(shapes, &rows, &measured, shape, out)?
    } else {
        None
    };
    let (offsets, end, tag, niche, align) = if let Some((offsets, end, tag, rest)) = niched {
        (offsets, end, Some(tag), rest, fields_align.unwrap_or(1))
    } else {
        let width = variant.then(|| tag_width(rows.len()));
        let align = fields_align.into_iter().chain(width).max().unwrap_or(1);
        let start = width.map_or(0, |t| align_up(t, align));
        let mut offsets = Vec::with_capacity(rows.len());
        let mut end = start;
        for (m, fields) in measured.iter().zip(&rows) {
            let (row, row_end) = place_row(shape, fields, m, start)?;
            end = end.max(row_end);
            offsets.push(row);
        }
        let niche = match width {
            Some(w) => {
                let spare = (1u64 << (8 * w)) - rows.len() as u64;
                (spare > 0).then_some(Niche {
                    offset: 0,
                    width: w,
                    start: rows.len() as u64,
                    count: spare,
                })
            }
            None => best_niche(
                shapes,
                rows.first().copied().unwrap_or(&[]),
                offsets.first().map_or(&[][..], |o| &o[..]),
                &get,
            )
            .map(|(_, niche)| niche),
        };
        let tag = width.map(|width| Tag {
            offset: 0,
            width,
            encoding: Encoding::Direct,
        });
        (offsets, end, tag, niche, align)
    };
    let size = checked_align_up(end, align).ok_or_else(|| LayoutError::NativeRange {
        ty: shape.name.clone(),
        field: rows
            .iter()
            .flat_map(|r| r.iter())
            .last()
            .map_or_else(String::new, |f| f.name.clone()),
        bytes: wide_align_up(end.into(), align),
    })?;
    let drop = drop_recipe(shapes, shape, &rows, &offsets, out, this);
    let has_buffer = shape_fields(shape).any(|f| measure::has_buffer(&f.ty, &get));
    Ok(Recipe {
        has_buffer,
        plain: drop.is_none() && shape.repr != Repr::Resource && !has_buffer,
        drop,
        logical_size: Some(logical),
        layout: Layout::Fixed(Fixed {
            size,
            align,
            tag,
            offsets,
            niche,
        }),
    })
}

mod measure;
use measure::{logical_size, measure};

pub fn field_size(shapes: &[Row], recipes: &[RecipeRow], ty: &FieldTy) -> (u64, u64, u64) {
    PhysicalLayout::Native64.held_size(shapes, recipes, Repr::Own, ty)
}

pub fn columns<'s>(shapes: &'s [Row], row: &'s FieldTy) -> Vec<&'s FieldTy> {
    if let FieldTy::Inline(t) = row
        && let Body::Record(fields) = &shapes[t.index()].body
        && !fields.is_empty()
    {
        return fields.iter().map(|f| &f.ty).collect();
    }
    vec![row]
}

fn needs_drop(shapes: &[Row], ty: &FieldTy, out: &Computed) -> bool {
    drops(
        shapes,
        ty,
        &|t| done(out, t).drop.is_some(),
        &mut out.effects.borrow_mut().zero,
    )
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Cleanup {
    Terminal,
    Fixed,
    Dynamic,
    Resource,
}

pub fn cleanup_class(shapes: &[Row], recipes: &[RecipeRow], edge: &FieldTy) -> Option<Cleanup> {
    let drop = |t: TypeRef| recipes[t.index()].drop.is_some();
    let mut zero = ZeroSizes::default();
    Some(match edge {
        FieldTy::Box(t) | FieldTy::Rc(t) | FieldTy::Arc(t) => {
            if shapes[t.index()].repr == Repr::Resource {
                Cleanup::Resource
            } else if drop(*t) {
                Cleanup::Fixed
            } else {
                Cleanup::Terminal
            }
        }
        FieldTy::FrozenBytes => Cleanup::Terminal,
        FieldTy::Seq(e) | FieldTy::Columns(e) if !drops(shapes, e, &drop, &mut zero) => {
            Cleanup::Terminal
        }
        FieldTy::Map(k, v)
            if !drops(shapes, k, &drop, &mut zero) && !drops(shapes, v, &drop, &mut zero) =>
        {
            Cleanup::Terminal
        }
        FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..) => Cleanup::Dynamic,
        FieldTy::OwnFn(_) => Cleanup::Fixed,
        _ => return None,
    })
}

fn drops(
    shapes: &[Row],
    ty: &FieldTy,
    drop: &dyn Fn(TypeRef) -> bool,
    zero: &mut ZeroSizes,
) -> bool {
    match ty {
        FieldTy::Seq(e) | FieldTy::Columns(e) => !zero.field(shapes, e),
        FieldTy::FrozenBytes => true,
        FieldTy::Inline(t) => !matches!(shapes[t.index()].repr, Repr::Compact(_)) && drop(*t),
        FieldTy::Handle(Handle::Capability) => false,
        FieldTy::Box(_)
        | FieldTy::Rc(_)
        | FieldTy::Arc(_)
        | FieldTy::Shared(_)
        | FieldTy::Map(..)
        | FieldTy::OwnFn(_)
        | FieldTy::Code(_)
        | FieldTy::CodeSlot(_)
        | FieldTy::Handle(_) => true,
        FieldTy::Array(e, n) => *n > 0 && drops(shapes, e, drop, zero),
        _ => false,
    }
}

fn drop_recipe(
    shapes: &[Row],
    shape: &Shape,
    rows: &[&[Field]],
    offsets: &[Vec<u64>],
    out: &Computed,
    this: TypeRef,
) -> Option<DropRecipe> {
    let any = shape.repr == Repr::Resource || shape.finalizer.is_some();
    let drops = |row: &[Field], offs: &[u64]| {
        row.iter()
            .enumerate()
            .filter(|(_, f)| needs_drop(shapes, &f.ty, out))
            .map(|(i, f)| FieldDrop {
                field: i as u32,
                offset: offs[i],
                ty: f.ty.clone(),
            })
            .collect::<Vec<_>>()
    };
    let mut fields = if let ([row], [offs]) = (rows, offsets) {
        let row = drops(row, offs);
        if row.is_empty() && !any {
            return None;
        }
        vec![row]
    } else {
        rows.iter()
            .zip(offsets)
            .map(|(row, offs)| drops(row, offs))
            .collect()
    };
    if fields.iter().any(|r| r.len() > 1) && out.effects.borrow_mut().effectful(shapes, this) {
        for row in &mut fields {
            row.reverse();
        }
    }
    (any || fields.iter().any(|r| !r.is_empty())).then_some(DropRecipe {
        finalizer: shape.finalizer,
        fields,
    })
}

fn compact(
    shapes: &[Row],
    shape: &Shape,
    declared: Width,
    out: &Computed,
) -> Result<Recipe, LayoutError> {
    let rows = cases(shape);
    if matches!(shape.body, Body::Record(ref f) if f.is_empty()) {
        return Err(LayoutError::Empty {
            ty: shape.name.clone(),
        });
    }
    // Two-case compact optional link uses a zero distance for its empty case.
    let link_option = match rows.as_slice() {
        [a, b] if matches!(shape.body, Body::Variant(_)) => match (a, b) {
            ([], [f]) if matches!(f.ty, FieldTy::Link(_)) => Some(1),
            ([f], []) if matches!(f.ty, FieldTy::Link(_)) => Some(0),
            _ => None,
        },
        _ => None,
    };
    let encode = |w: Width| -> Result<Compact, LayoutError> {
        let tag = match link_option {
            Some(dataful) => Some(Tag {
                offset: 0,
                width: w.bytes(),
                encoding: Encoding::Niche {
                    dataful,
                    first: 1 - dataful,
                    last: 1 - dataful,
                    start: 0,
                },
            }),
            None => matches!(shape.body, Body::Variant(_)).then(|| Tag {
                offset: 0,
                width: tag_width(rows.len()),
                encoding: Encoding::Direct,
            }),
        };
        let start = match tag {
            Some(Tag {
                width,
                encoding: Encoding::Direct,
                ..
            }) => width,
            _ => 0,
        };
        let mut fields = Vec::with_capacity(rows.len());
        let mut extents = Vec::with_capacity(rows.len());
        for row in &rows {
            let mut pos = Pos::At(start);
            let mut cfs = Vec::with_capacity(row.len());
            for (i, f) in row.iter().enumerate() {
                let size = compact_size(shapes, shape, f, &f.ty, w, false, out)?;
                let next = match (&size, pos) {
                    (Size::Fixed(n), Pos::At(o)) => Pos::At(
                        o.checked_add(*n)
                            .ok_or_else(|| err(shape, f, "logical size exceeds 2^64 - 1 bytes"))?,
                    ),
                    (Size::Fixed(n), Pos::After { field, plus }) => Pos::After {
                        field,
                        plus: plus
                            .checked_add(*n)
                            .ok_or_else(|| err(shape, f, "logical size exceeds 2^64 - 1 bytes"))?,
                    },
                    (_, _) => Pos::After {
                        field: i as u32,
                        plus: 0,
                    },
                };
                cfs.push(CField { pos, size });
                pos = next;
            }
            extents.push(match pos {
                Pos::At(_) if link_option.is_some() && row.is_empty() => Some(w.bytes()),
                Pos::At(n) => Some(n),
                Pos::After { .. } => None,
            });
            fields.push(cfs);
        }
        let fixed_extent = match extents.first() {
            Some(Some(e)) if extents.iter().all(|x| *x == Some(*e)) => Some(*e),
            _ => None,
        };
        Ok(Compact {
            width: w,
            tag,
            fields,
            fixed_extent,
        })
    };
    let at = [
        encode(Width::U16)?,
        encode(Width::U32)?,
        encode(Width::U64)?,
    ];
    let fixed_extent = at[declared.index()].fixed_extent;
    if fixed_extent.is_some_and(|e| e > declared.max_blob()) {
        return Err(LayoutError::TooLarge {
            ty: shape.name.clone(),
        });
    }
    Ok(Recipe {
        layout: Layout::Compact(CompactSet { declared, at }),
        logical_size: fixed_extent,
        plain: true,
        has_buffer: false,
        drop: None,
    })
}

fn compact_size(
    shapes: &[Row],
    shape: &Shape,
    f: &Field,
    ty: &FieldTy,
    w: Width,
    element: bool,
    out: &Computed,
) -> Result<Size, LayoutError> {
    Ok(match ty {
        FieldTy::Scalar(s) => Size::Fixed(s.size()),
        FieldTy::Link(_) if element => {
            return Err(err(
                shape,
                f,
                "a link is a field, never an element (MEM-10)",
            ));
        }
        FieldTy::Link(t) => {
            if !matches!(shapes[t.index()].repr, Repr::Compact(_)) {
                return Err(err(
                    shape,
                    f,
                    "a link targets a compact type in the same blob",
                ));
            }
            Size::Fixed(w.bytes())
        }
        FieldTy::Inline(t) if element && shapes[t.index()].repr == Repr::Own => {
            match packed_plain(shapes, *t)
                .map_err(|()| err(shape, f, "logical size exceeds 2^64 - 1 bytes"))?
            {
                Some(n) => Size::Fixed(n),
                None => {
                    return Err(err(
                        shape,
                        f,
                        "a sequence element must have a packed encoding",
                    ));
                }
            }
        }
        FieldTy::Inline(t)
            if element
                && matches!(shapes[t.index()].repr, Repr::Compact(_))
                && out.rows[t.index()].is_none() =>
        {
            Size::Inline(*t)
        }
        FieldTy::Inline(t) => match &done(out, *t).layout {
            Layout::Compact(set) => set.at(w).fixed_extent.map_or(Size::Inline(*t), Size::Fixed),
            Layout::Fixed(_) => match packed_plain(shapes, *t)
                .map_err(|()| err(shape, f, "logical size exceeds 2^64 - 1 bytes"))?
            {
                Some(n) if element => Size::Fixed(n),
                _ => {
                    return Err(err(
                        shape,
                        f,
                        "a compact type holds only compact data inline; an element is packed",
                    ));
                }
            },
        },
        FieldTy::Text => Size::FixedSpan { stride: 1 },
        FieldTy::Array(..) => {
            return Err(err(
                shape,
                f,
                "a compact type holds no inline array (MEM-9)",
            ));
        }
        FieldTy::Vector(_) => {
            return Err(err(shape, f, "a compact type holds no vector (SEM-11)"));
        }
        FieldTy::FixedSpan(e) => match compact_size(shapes, shape, f, e, w, true, out)? {
            Size::Fixed(stride) => Size::FixedSpan { stride },
            _ => return Err(err(shape, f, "FixedSpan elements have one fixed size")),
        },
        FieldTy::SeqSpan(e) | FieldTy::IndexedSpan(e) => {
            compact_size(shapes, shape, f, e, w, true, out)?;
            if matches!(ty, FieldTy::SeqSpan(_)) {
                Size::SeqSpan
            } else {
                Size::IndexedSpan
            }
        }
        _ => {
            return Err(err(
                shape,
                f,
                "a compact type holds no own, counted, resource or locator field",
            ));
        }
    })
}

fn packed_plain(shapes: &[Row], t: TypeRef) -> Result<Option<u64>, ()> {
    let shape = &shapes[t.index()];
    let Body::Record(fields) = &shape.body else {
        return Ok(None);
    };
    if shape.repr != Repr::Own || fields.is_empty() {
        return Ok(None);
    }
    let mut size = 0u64;
    for field in fields {
        let bytes = match &field.ty {
            FieldTy::Scalar(x) => Some(x.size()),
            FieldTy::Inline(t) => packed_plain(shapes, *t)?,
            _ => None,
        };
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        size = size.checked_add(bytes).ok_or(())?;
    }
    Ok(Some(size))
}

pub(crate) fn map_stride(
    shapes: &[Row],
    recipes: &[RecipeRow],
    key: &FieldTy,
    value: &FieldTy,
) -> u64 {
    let measured = [
        (8, 8, 8),
        field_size(shapes, recipes, key),
        field_size(shapes, recipes, value),
    ];
    let align = measured.iter().map(|&(_, align, _)| align).max().unwrap();
    let (_, end) = place_in_order(&measured, &field_order(Repr::Own, &measured), 0)
        .expect("an accepted map entry");
    align_up(end, align)
}

use super::*;
use std::mem::size_of;

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ComputeError<E> {
    Layout(LayoutError),
    Budget(E),
}

pub(crate) fn compute_budgeted<E>(
    shapes: &[Row],
    mut charge: impl FnMut(usize) -> Result<(), E>,
) -> Result<Vec<RecipeRow>, ComputeError<E>> {
    let per_shape = size_of::<State>()
        + 2 * size_of::<TypeRef>()
        + size_of::<Option<RecipeRow>>()
        + size_of::<RecipeRow>()
        + 16;
    let base = shapes.len().checked_mul(per_shape).unwrap_or(usize::MAX);
    charge(base).map_err(ComputeError::Budget)?;
    let mut state = vec![State::Todo; shapes.len()];
    let mut order = Vec::with_capacity(shapes.len());
    let mut stack = Vec::new();
    for i in 0..shapes.len() {
        visit(
            shapes,
            TypeRef(i as u32),
            &mut state,
            &mut order,
            &mut stack,
        )
        .map_err(ComputeError::Layout)?;
    }
    let mut out = Computed {
        rows: vec![None; shapes.len()],
        effects: Default::default(),
    };
    for t in order {
        charge(size_of::<Recipe>()).map_err(ComputeError::Budget)?;
        let row = recipe(shapes, t, &out).map_err(ComputeError::Layout)?;
        charge(recipe_heap_bytes(&row)).map_err(ComputeError::Budget)?;
        out.rows[t.index()] = Some(RecipeRow::new(row));
    }
    Ok(out
        .rows
        .into_iter()
        .map(|row| row.expect("visited"))
        .collect())
}

fn recipe_heap_bytes(recipe: &Recipe) -> usize {
    let layout = match &recipe.layout {
        Layout::Fixed(fixed) => {
            fixed.offsets.len() * size_of::<Vec<u64>>()
                + fixed
                    .offsets
                    .iter()
                    .map(|row| row.len() * size_of::<u64>())
                    .sum::<usize>()
        }
        Layout::Compact(set) => set
            .at
            .iter()
            .map(|c| {
                c.fields.len() * size_of::<Vec<CField>>()
                    + c.fields
                        .iter()
                        .map(|row| row.len() * size_of::<CField>())
                        .sum::<usize>()
            })
            .sum(),
    };
    let drop = recipe.drop.as_ref().map_or(0, |d| {
        d.fields.len() * size_of::<Vec<FieldDrop>>()
            + d.fields
                .iter()
                .map(|row| row.len() * size_of::<FieldDrop>())
                .sum::<usize>()
    });
    layout.saturating_add(drop)
}

//! Stage the completed library walks in canonical identity order.
use super::*;
use crate::instances::{InstanceSet, InstanceStop};
use hirsel_core_layout::Target;
use hirsel_core_materialize::Resolver;

struct Row {
    children: Result<Vec<Identity>, InstanceStop>,
    held: bool,
    place_boundary: bool,
    has_body: bool,
    unit: Option<StagedStdUnit>,
    weight: usize,
}

pub(super) fn units(
    product: &CheckProduct,
    target: Target,
    plain: Vec<Identity>,
    store: &Store,
    packed_library: bool,
) -> Result<(SideUnits<StagedStdUnit>, Vec<ModuleRoots>), NativeStop> {
    let spool = super::super::object_product::Spool::new(store);
    let image = product.image.as_ref().expect("prebuild of an image");
    let definitions: Vec<_> = image.directory()?.definitions.keys().cloned().collect();
    let map = product.native_sources(&definitions)?;
    let files = super::super::recipe_build::source_rows(&map)?;
    let positions = map.positions();
    let mut reader = product.prebuild_batch(image);
    let mut resolver = Resolver::default();
    let mut rows = BTreeMap::<Identity, Row>::new();
    let mut selected = BTreeSet::new();
    let mut roots = Vec::new();
    for root in plain {
        let mut failed = None;
        let walk = crate::instance_walk::collect_instances(
            [root.clone()],
            crate::InstanceLimit::fixed(SIDE_INSTANCE_LIMIT),
            |id| {
                if let Some(row) = rows.get(id) {
                    return row.children.clone();
                }
                if rows.len().is_multiple_of(64) {
                    reader = product.prebuild_batch(image);
                }
                let mut set = InstanceSet::compact().for_target(Some(target));
                let children = reader.instance_step(
                    id,
                    crate::InstanceLimit::fixed(SIDE_INSTANCE_LIMIT),
                    &mut set,
                    None,
                    &mut resolver,
                );
                let mut row = Row {
                    children: children.clone(),
                    held: false,
                    place_boundary: false,
                    has_body: false,
                    unit: None,
                    weight: 0,
                };
                if children.is_ok() {
                    let instance = set.get(id);
                    let prepared = (|| -> io::Result<_> {
                        let ir = instance.transient_ir()?;
                        row.held = held::root(&ir, instance.function);
                        row.has_body = ir.functions[instance.function.index()].body.is_some();
                        row.place_boundary = packed_library
                            && ir
                                .functions
                                .iter()
                                .any(|f| f.pack_export && f.body.is_some());
                        row.weight = ir
                            .functions
                            .iter()
                            .filter_map(|f| f.body.as_ref())
                            .map(|b| b.insts.len())
                            .sum();
                        super::super::recipe_build::prepare_std_unit(instance, &positions, &spool)
                    })();
                    match prepared {
                        Ok(unit) => row.unit = Some(unit),
                        Err(error) => {
                            failed = Some(error);
                            return Err(InstanceStop::OutsideReached(id.definition.clone()));
                        }
                    }
                }
                rows.insert(id.clone(), row);
                children
            },
        );
        if let Some(error) = failed {
            return Err(error.into());
        }
        // Incomplete or unsupported walks have no fixed code. A program
        // that actually reaches one checks its own full closure.
        if let Ok(reached) = walk
            && !rows[&root].held
            && (!packed_library || reached.iter().all(|id| !rows[id].place_boundary))
        {
            selected.extend(reached);
            roots.push(root);
        }
    }
    rows.retain(|id, _| selected.contains(id));
    drop(selected);
    let (modules, edges) = partition(&roots, &rows, packed_library, LEND_LIMIT, (25_000, 60_000))?;
    let units: BTreeMap<_, _> = rows
        .into_iter()
        .map(|(id, row)| (id, row.unit.expect("completed root walk")))
        .collect();
    let files = named_rows(units.values().flat_map(|u| &u.files), &files)?;
    Ok((
        SideUnits {
            roots,
            units,
            files,
            dependencies: packed_library.then_some(edges),
        },
        modules,
    ))
}

#[derive(Deserialize)]
struct Chunk {
    lends: bool,
    shared: bool,
    roots: Vec<usize>,
    reached: Vec<usize>,
}

fn partition(
    roots: &[Identity],
    rows: &BTreeMap<Identity, Row>,
    packed: bool,
    lend_limit: usize,
    (lending, deferred): (usize, usize),
) -> io::Result<(Vec<ModuleRoots>, Vec<Vec<u32>>)> {
    use hirsel_core_ids::encoding;
    let ids: Vec<_> = rows.keys().collect();
    let ordinals: BTreeMap<_, _> = rows
        .keys()
        .enumerate()
        .map(|(i, id)| (id, u32::try_from(i).expect("bounded release instances")))
        .collect();
    let fixed: BTreeSet<_> = roots.iter().collect();
    let mut packages = BTreeMap::new();
    let mut edges = Vec::with_capacity(rows.len());
    for row in rows.values() {
        let mut children: Vec<_> = row
            .children
            .as_ref()
            .expect("completed root walk")
            .iter()
            .map(|id| ordinals[id])
            .collect();
        children.sort_unstable();
        children.dedup();
        edges.push(children);
    }
    let facts: Vec<_> = rows
        .iter()
        .zip(&edges)
        .map(|((id, row), children)| {
            let next = packages.len();
            let package = *packages.entry(&id.definition.0.package).or_insert(next);
            (
                package,
                row.weight,
                fixed.contains(id),
                row.held,
                row.has_body,
                children,
            )
        })
        .collect();
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.std-partition.v1",
        include_bytes!(concat!("../../std-partition.", "ir")),
        include_bytes!(concat!("../../std-partition.", "digest")),
        encoding::encode_fixed(&(packed, lend_limit, lending, deferred, facts))?,
    )
    .map_err(io::Error::other)?;
    let identity = |i: usize| ids[i].clone();
    let modules = encoding::read_fixed::<Vec<Chunk>>(&reply)?
        .into_iter()
        .map(|chunk| {
            let mut module = ModuleRoots {
                lends: chunk.lends,
                reached: chunk.reached.into_iter().map(identity).collect(),
                ..Default::default()
            };
            let roots = if chunk.shared {
                &mut module.shared
            } else {
                &mut module.roots
            };
            roots.extend(chunk.roots.into_iter().map(identity));
            module
        })
        .collect();
    Ok((modules, edges))
}

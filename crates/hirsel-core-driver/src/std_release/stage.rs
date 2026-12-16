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

#[cfg(test)]
mod partition_laws {
    use super::*;

    fn id(full: &str) -> Identity {
        Identity::plain(DefPath::from_full(full).unwrap())
    }

    fn row(full: &str, children: &[&str], weight: usize) -> (Identity, Row) {
        (
            id(full),
            Row {
                children: Ok(children.iter().map(|c| id(c)).collect()),
                held: false,
                place_boundary: false,
                has_body: true,
                unit: None,
                weight,
            },
        )
    }

    #[test]
    fn plain_chunks_share_one_dependency_ordinal_and_keep_equal_weight_order() {
        let helper = "std@1/math/helper";
        let names: Vec<_> = (0..130)
            .map(|i| format!("std@1/math/root_{i:03}"))
            .collect();
        let mut roots: Vec<_> = names.iter().rev().map(|name| id(name)).collect();
        roots.push(roots[0].clone());
        let rows = names
            .iter()
            .map(|name| row(name, &[helper, helper], 1))
            .chain([row(helper, &[helper], 1)])
            .collect();
        let (modules, edges) = partition(&roots, &rows, false, 0, (65, 1)).unwrap();
        assert_eq!(edges, vec![vec![0]; 131]);
        assert_eq!(modules.len(), 3);
        for (module, expected) in modules.iter().zip(names.chunks(64)) {
            assert!(module.lends && module.shared.is_empty());
            assert_eq!(
                module.roots,
                expected.iter().map(|name| id(name)).collect::<Vec<_>>()
            );
            assert_eq!(
                module.reached,
                module.roots.iter().cloned().chain([id(helper)]).collect()
            );
        }
    }

    #[test]
    fn deferred_packed_partition_promotes_shared_internal_helpers_once() {
        let rows = vec![
            row("core@1/base/len", &["core@1/base/shared_leaf"], 10),
            row("runner@1/mod/r1", &["runner@1/mod/priv_a"], 60),
            row("runner@1/mod/r2", &["runner@1/mod/priv_b"], 60),
            row("store@1/mod/s1", &["store@1/mod/priv_c"], 60),
            row("runner@1/mod/priv_a", &["core@1/base/shared_entry"], 20),
            row("runner@1/mod/priv_b", &["core@1/base/shared_entry"], 20),
            row("store@1/mod/priv_c", &["core@1/base/shared_leaf"], 20),
            row("core@1/base/shared_entry", &["core@1/base/shared_leaf"], 30),
            row("core@1/base/shared_leaf", &[], 15),
        ];
        let rows = rows.into_iter().collect();
        let roots = vec![
            id("core@1/base/len"),
            id("runner@1/mod/r1"),
            id("runner@1/mod/r2"),
            id("store@1/mod/s1"),
        ];
        let modules = partition(&roots, &rows, true, 50, (100, 100)).unwrap().0;
        let lending: Vec<_> = modules.iter().filter(|m| m.lends).collect();
        let deferred: Vec<_> = modules.iter().filter(|m| !m.lends).collect();
        assert_eq!(lending.len(), 1);
        assert!(lending[0].shared.is_empty());
        assert_eq!(lending[0].roots, vec![id("core@1/base/len")]);

        let mut counts = BTreeMap::<Identity, usize>::new();
        let mut promoted = BTreeSet::new();
        for module in &deferred {
            promoted.extend(module.shared.iter().cloned());
            for item in &module.reached {
                *counts.entry(item.clone()).or_default() += 1;
            }
        }
        assert!(promoted.contains(&id("core@1/base/shared_entry")));
        assert!(promoted.contains(&id("core@1/base/shared_leaf")));
        assert!(!promoted.contains(&id("runner@1/mod/priv_a")));
        assert!(!promoted.contains(&id("runner@1/mod/priv_b")));
        assert!(!promoted.contains(&id("store@1/mod/priv_c")));
        for (item, count) in counts {
            assert_eq!(
                count, 1,
                "deferred helper {} was duplicated across {count} modules",
                item.definition
            );
        }
    }

    #[test]
    fn partition_depends_on_the_fixed_identities_not_their_order() {
        let shape = |rows: Vec<(Identity, Row)>, roots: Vec<Identity>| {
            let rows = rows.into_iter().collect();
            let modules = partition(&roots, &rows, true, 10, (100, 100)).unwrap().0;
            modules
                .into_iter()
                .map(|m| (m.roots, m.shared, m.reached, m.lends))
                .collect::<Vec<_>>()
        };
        let rows = || {
            vec![
                row("runner@1/mod/a", &["runner@1/mod/x", "runner@1/mod/y"], 30),
                row("runner@1/mod/b", &["runner@1/mod/y"], 60),
                row("runner@1/mod/c", &["runner@1/mod/x"], 30),
                row("runner@1/mod/x", &[], 5),
                row("runner@1/mod/y", &[], 5),
            ]
        };
        let roots = vec![
            id("runner@1/mod/a"),
            id("runner@1/mod/b"),
            id("runner@1/mod/c"),
        ];
        let forward = shape(rows(), roots.clone());
        let mut reversed = rows();
        reversed.reverse();
        for (_, row) in &mut reversed {
            if let Ok(children) = &mut row.children {
                children.reverse();
            }
        }
        let backward = shape(reversed, roots.into_iter().rev().collect());
        assert_eq!(forward, backward);
    }
}

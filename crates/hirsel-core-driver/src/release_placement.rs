//! The private activation is checked CoreIR. It and the specialized Runner
//! functions it calls are published with the ordinary Serve closure.
use super::*;
use crate::program_exports::PlaceSelection;
use hirsel_core_ir::release_recipe::{MemberBinding, Placement};

pub(crate) trait ReleasePlacementProduct {
    fn placement_binding(
        &self,
        selection: &PlaceSelection,
        serve: &BTreeMap<Identity, ContentHash>,
    ) -> Result<Placement, NativeStop>;

    /// Whether the entry hosts a Place, and what a `Place(binding)` executable's
    /// entry activates and enters (PACK-17).
    fn place(
        &self,
        instances: &[Identity],
        reached: &crate::reachability::Reachable<'_>,
        options: &NativeOptions,
    ) -> Result<(bool, Option<crate::native_entry::Activation>), NativeStop>;
}

fn checked_place<'a>(
    product: &'a CheckProduct,
    selection: &PlaceSelection,
) -> Result<
    (
        &'a crate::program_exports::PackExportDecl,
        &'a crate::program_exports::PackExportDecl,
    ),
    NativeStop,
> {
    let activation = product
        .pack_exports
        .get(&selection.registration)
        .filter(|decl| decl.activation.is_some())
        .ok_or_else(|| NativeStop::Entry("missing checked Place activation".into()))?;
    let factory = product
        .pack_exports
        .get(&selection.factory)
        .filter(|decl| {
            decl.is_callable()
                && product
                    .export_declarations
                    .get(&decl.path)
                    .is_some_and(|entry| {
                        entry.capability_kinds
                            & hirsel_core_ir::normal::ExportDeclaration::SERVING_ENTRY
                            != 0
                            && entry.adapter == decl.signature
                    })
        })
        .ok_or_else(|| NativeStop::Entry("missing checked serving factory".into()))?;
    Ok((activation, factory))
}

impl ReleasePlacementProduct for CheckProduct {
    fn placement_binding(
        &self,
        selection: &PlaceSelection,
        serve: &BTreeMap<Identity, ContentHash>,
    ) -> Result<Placement, NativeStop> {
        let (activation, factory) = checked_place(self, selection)?;
        let module = &activation.module;
        let id = |func: FuncId| module.identity(module.functions[func.index()].instance);
        let private = id(activation.adapter);
        let binding = |identity: Identity| -> Result<MemberBinding, NativeStop> {
            let address = serve.get(&identity).copied().ok_or_else(|| {
                NativeStop::Entry(format!(
                    "Serve does not reach its checked member {}",
                    identity.definition
                ))
            })?;
            Ok(MemberBinding { identity, address })
        };
        let schema = &self
            .pack_schema
            .as_ref()
            .expect("checked placement schema")
            .0
            .identity;
        Ok(Placement {
            registration: binding(id(activation.root))?,
            factory: binding(Identity::plain(factory.path.clone()))?,
            schema: binding(schema.clone())?,
            activation: binding(private)?,
        })
    }

    fn place(
        &self,
        instances: &[Identity],
        reached: &crate::reachability::Reachable<'_>,
        options: &NativeOptions,
    ) -> Result<(bool, Option<crate::native_entry::Activation>), NativeStop> {
        let place = self.reaches_place(instances);
        let Some(selection) = self
            .serving_selection
            .as_ref()
            .filter(|_| options.output_kind == hirsel_core_layout::OutputKind::Executable)
        else {
            return Ok((place, None));
        };
        let (activation, factory) = checked_place(self, selection)?;
        let module = &activation.module;
        let function = &module.functions[activation.adapter.index()];
        // A build its reach record answers was checked when it was drafted.
        if !reached.reach.as_ref().is_some_and(|reach| reach.hit) {
            let materialized = &reached.materialized;
            let handoff_ids = instances.iter().filter(|id| {
                crate::native::module::activation::is_handoff(&id.definition, |package| {
                    self.index.supplied_by_toolchain(package)
                })
            });
            // A record hit or a reach-table expansion leaves its body unmade;
            // admission reads the handoff's own IR, so make it here, with the
            // closures the reach walk resolved for its arguments.
            let unmade: Vec<Identity> = handoff_ids
                .clone()
                .filter(|id| materialized.get_opt(id).is_none())
                .cloned()
                .collect();
            let mut made = crate::instances::InstanceSet::for_reach()
                .for_target(Some(crate::native::reached::build_target(options)?))
                .resolving_from(materialized);
            if !unmade.is_empty() {
                self.instances_into(unmade, options.instances(), &mut made)
                    .map_err(|stop| NativeStop::Entry(stop.to_string()))?;
            }
            let handoffs = handoff_ids
                .map(|id| {
                    materialized
                        .get_opt(id)
                        .unwrap_or_else(|| made.get(id))
                        .transient_ir()
                })
                .collect::<Result<Vec<_>, _>>()?;
            crate::native::module::activation::admit_handoff(
                module,
                activation.adapter,
                handoffs.iter().map(|handoff| handoff.as_ref()),
            )?;
        }
        crate::native_entry::Activation::of(
            module,
            activation.adapter,
            module.identity(function.instance).symbol(),
            Identity::plain(factory.path.clone()).symbol(),
        )
        .map(|activation| (place, Some(activation)))
        .map_err(NativeStop::Entry)
    }
}

impl Publication {
    pub(super) fn entered(&self, options: &NativeOptions) -> Vec<Identity> {
        let mut entered = Vec::new();
        if let Some(placement) = self.placement(options) {
            entered.push(placement.activation.identity.clone());
            entered.push(placement.factory.identity.clone());
        }
        if options.store_teardown {
            let verifier = Identity::plain(
                DefPath::from_full(hirsel_core_ir::law::STORE_VERIFY_TEARDOWN).unwrap(),
            );
            if self.addresses.contains_key(&verifier) {
                entered.push(verifier);
            }
        }
        // FFI-16: a contained module's guest enters each import target
        // through its table, which no body calls.
        let targets = (self.recipe.foreign_modules.iter()).filter_map(|leaf| leaf.imports());
        entered.extend(
            targets
                .flat_map(|table| &table.rows)
                .map(|row| row.target.identity.clone()),
        );
        entered
    }

    fn placement(&self, options: &NativeOptions) -> Option<&Placement> {
        let serve = self.recipe.serve().expect("a checked recipe has main");
        let Role::Serve(wire::Serve::Place(placement)) = &serve.role else {
            return None;
        };
        (options.output_kind == hirsel_core_layout::OutputKind::Executable).then_some(placement)
    }

    /// PACK-17: a Place executable's entry activates its registration and
    /// enters its factory, so both are entered from outside the image.
    pub(super) fn place_entry(
        &self,
        options: &NativeOptions,
    ) -> Result<Option<crate::native_entry::Activation>, NativeStop> {
        let Some(placement) = self.placement(options) else {
            return Ok(None);
        };
        let (activation, factory) = (&placement.activation.identity, &placement.factory.identity);
        let module = match (self.units.get(activation), self.memos.get(activation)) {
            (Some(unit), _) => unit.unbound(),
            (None, Some((_, memo))) => std::borrow::Cow::Owned(
                self.index
                    .as_ref()
                    .expect("a memo has a publication index")
                    .module(activation, memo)?,
            ),
            (None, None) => {
                return Err(NativeStop::Entry(
                    "a Place executable lacks its activation".into(),
                ));
            }
        };
        let entry = crate::native_entry::Activation::of(
            &module,
            FuncId(0),
            activation.symbol(),
            factory.symbol(),
        )
        .map_err(NativeStop::Entry)?;
        let handoffs = (self.units.keys())
            .chain(self.memos.keys())
            .filter(|id| {
                crate::native::module::activation::is_handoff(&id.definition, |package| {
                    self.recipe.toolchain.binary_search(package).is_ok()
                })
            })
            .map(
                |identity| match (self.units.get(identity), self.memos.get(identity)) {
                    (Some(unit), _) => Ok(unit.unbound()),
                    (_, memo) => Ok(std::borrow::Cow::Owned(
                        self.index
                            .as_ref()
                            .expect("a memo has a publication index")
                            .module(identity, &memo.expect("a listed unit").1)?,
                    )),
                },
            )
            .collect::<Result<Vec<_>, NativeStop>>()?;
        crate::native::module::activation::admit_handoff(
            &module,
            FuncId(0),
            handoffs.iter().map(|handoff| handoff.as_ref()),
        )?;
        Ok(Some(entry))
    }
}

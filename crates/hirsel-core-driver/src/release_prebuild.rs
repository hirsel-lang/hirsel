//! Prebuilt recipe objects an installation emits for a library image.
use super::*;

pub(crate) trait ReleasePrebuildProduct {
    /// Emit the recipe object of every plain instance in `instances` (each
    /// materialized in `materialized`) under `options` into `store`, as a
    /// development build of a program reaching it emits it. A store only
    /// adds what it lacks; the number of objects emitted now.
    fn prebuild_recipe_objects(
        &self,
        instances: &[Identity],
        materialized: &crate::instances::InstanceSet,
        options: &NativeOptions,
        store: &Store,
    ) -> Result<usize, NativeStop>;
}

impl ReleasePrebuildProduct for CheckProduct {
    fn prebuild_recipe_objects(
        &self,
        instances: &[Identity],
        materialized: &crate::instances::InstanceSet,
        options: &NativeOptions,
        store: &Store,
    ) -> Result<usize, NativeStop> {
        let items = instances
            .iter()
            .map(|i| materialized.get(i).ir().map(anchored_items))
            .collect::<io::Result<Vec<_>>>()?
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        let sources = self.native_sources(&items)?;
        let rows = source_rows(&sources)?;
        let positions = sources.positions();
        let mut units = BTreeMap::new();
        for identity in instances {
            let instance = materialized.get(identity);
            units.insert(
                identity.clone(),
                prepare_unit(instance.ir()?, instance.function, &positions),
            );
        }
        let (memos, points) = (BTreeMap::new(), BTreeMap::new());
        bind_annexes(&mut units, &memos, &points, &rows, true, None)?;
        let target = hirsel_core_layout::Target::from_triple(&options.target)
            .filter(|_| options.backend.supports_target(&options.target))
            .ok_or_else(|| {
                NativeStop::Entry(format!("unsupported prebuild target {}", options.target))
            })?;
        let (tools, _) = crate::tool_inputs::native_toolchain(options)?;
        let emitter = emitter(options, tools.runtime, &target)?;
        store.begin_derived_reads()?;
        let mut compiled = 0;
        for (identity, unit) in units {
            let UnitModule::Decoded(mut module) = unit.module else {
                unreachable!("prepare_unit decodes each checked library instance");
            };
            let views = self
                .view_imports(&module, target.into(), options.instances())
                .map_err(NativeStop::Instances)?;
            let key = unit_object_key(emitter, &identity, &module, &unit.builtins, &views.imports)?;
            let object = object(
                store,
                options,
                key,
                emitter,
                &identity,
                &views.imports,
                || {
                    // Authority comes from this checked library walk. The
                    // normal form reconstructed by prepare_unit carries none.
                    module.toolchain_cursors = true;
                    Ok(Cow::Owned(*module))
                },
            )?;
            compiled += usize::from(object.compiled);
        }
        Ok(compiled)
    }
}

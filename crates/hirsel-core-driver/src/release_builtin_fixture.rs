use super::*;

impl Publication {
    /// Install a second version of the inline widening operation without changing
    /// the serialized body, only the version binding and emitted constant.
    pub(crate) fn bump_inline_builtin(&mut self, store: &CodeStore) {
        let unit = self
            .units
            .get_mut(
                &self
                    .recipe
                    .serve()
                    .expect("a checked recipe has main")
                    .identity,
            )
            .unwrap();
        let UnitModule::Decoded(module) = &mut unit.module else {
            unreachable!("the entry is prepared during publication");
        };
        let builtin = module.functions[0]
            .body
            .as_ref()
            .unwrap()
            .insts
            .iter()
            .filter_map(|instruction| match instruction {
                hirsel_core_ir::Inst::BuiltinUse { definition } => Some(definition),
                _ => None,
            })
            .position(|definition| definition.is_core("float.widen"))
            .unwrap();
        let mut old = 0;
        for instruction in module.functions[0].body.as_mut().unwrap().insts.iter_mut() {
            if let hirsel_core_ir::Inst::Const { bits, .. } = instruction
                && *bits == 7.0f32.to_bits() as u64
            {
                *bits = 8.0f32.to_bits() as u64;
                old += 1;
            }
        }
        assert_eq!(old, 1, "B4 modifies the designated inline input");
        assert_eq!(self.recipe.total_groups(), 1);
        let group_hash = if let Some(inline) = self.recipe.inline_groups.get_mut(0) {
            let Binding::Builtin(number) = &mut inline.slots[builtin] else {
                panic!("B4 expects the inline widening builtin");
            };
            assert_eq!(*number, unit.builtins[builtin]);
            *number += 1;
            unit.builtins[builtin] = *number;
            let hash = Group::hash(&inline.to_group().encode());
            inline.hash = hash;
            hash
        } else {
            let frame = crate::code_admission::read_stored_object(
                store,
                ObjectKind::Group,
                &self.recipe.groups[0],
                // unbounded-ok: the test hook is mutating a group it just published.
                &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
            )
            .unwrap();
            let mut group = Group::decode(
                &frame,
                // unbounded-ok: the test hook is mutating a group it just published.
                &hirsel_core_ir::decode::DecodeBudget::fixture().debit(),
            )
            .unwrap();
            assert_eq!(group.members.len(), 1);
            let Binding::Builtin(number) = &mut group.members[0].slots[builtin] else {
                panic!("B4 expects the inline widening builtin");
            };
            assert_eq!(*number, unit.builtins[builtin]);
            *number += 1;
            unit.builtins[builtin] = *number;
            let group = store.put(ObjectKind::Group, &group.encode()).unwrap();
            self.recipe.groups[0] = group;
            group.hash
        };
        let main = &mut self.recipe.exports[0];
        main.address = Group::member_address(group_hash, 0);
        Arc::make_mut(&mut self.addresses).insert(main.identity.clone(), main.address);
        let recipe = store
            .put(ObjectKind::Recipe, &self.recipe.encode())
            .unwrap();
        (self.root, self.recipe_len) = (recipe.hash, recipe.len);
    }
}

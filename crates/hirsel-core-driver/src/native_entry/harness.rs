use super::*;

pub fn can_share_test_image(
    product: &crate::CheckProduct,
    instances: &[hirsel_core_ir::Identity],
) -> bool {
    !product.reaches_place(instances)
        && !accepts_place_links(instances.iter().map(|id| &id.definition))
}

pub fn test_selector(index: usize) -> Result<String> {
    let index = u32::try_from(index).map_err(|_| error("native test selector overflow"))?;
    Ok(format!("{index:08x}"))
}

impl<'a> Plan<'a> {
    pub(crate) fn with_tests(
        mut self,
        tests: &'a [(hirsel_core_ir::Identity, EntryAbi, Option<String>)],
        launch: &'a hirsel_core_net::LaunchPlan,
        options: &'a NativeOptions,
    ) -> std::result::Result<Self, NativeStop> {
        for (identity, abi, cleanup) in tests {
            let name = identity.definition.to_string();
            if launch_plan(&name, &abi.parameters, options)? != *launch {
                return Err(NativeStop::Entry(format!(
                    "{name}: incompatible test launch"
                )));
            }
            self.tests.push(Self::new(
                identity.symbol(),
                name,
                abi,
                cleanup.clone(),
                false,
                launch,
                options,
            )?);
        }
        if !tests.is_empty() {
            self.launch_digest_unused = false;
        }
        Ok(self)
    }

    pub(super) fn emit_entries(
        &self,
        object: &mut ObjectModule,
        unwind: &mut Unwind,
    ) -> Result<Vec<FuncId>> {
        let signature = signature(object, &[I64, I64, I64], Some(I8));
        std::iter::once(self)
            .chain(&self.tests)
            .enumerate()
            .map(|(index, plan)| {
                let name = if index == 0 {
                    "__hirsel_entry".to_owned()
                } else {
                    format!("__hirsel_test_{index}")
                };
                let entry = object
                    .declare_function(&name, Linkage::Local, &signature)
                    .map_err(error)?;
                adapter::emit(
                    object,
                    unwind,
                    plan,
                    entry,
                    signature.clone(),
                    adapter::Entry::Program,
                )?;
                Ok(entry)
            })
            .collect()
    }
}

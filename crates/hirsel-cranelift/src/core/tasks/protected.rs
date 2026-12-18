use super::*;

impl Function<'_, '_, '_> {
    pub(super) fn protected(
        &mut self,
        inputs: u8,
        args: &[Value],
        site: Value,
        call: &CallSite,
        outputs: &mut [Value; 8],
    ) -> Result<usize> {
        let keys = self.own_slot(32);
        for (i, &key) in args[2..6].iter().enumerate() {
            self.b
                .ins()
                .store(MemFlagsData::trusted(), key, keys, 8 * i as i32);
        }
        let count = self.b.ins().iconst(types::I64, i64::from(inputs));
        let ctx = self.ctx();
        let binding = c::wf::private_kernel::imported_call(self.input, self.body, call);
        let row = if binding.is_some() {
            self.b.ins().iconst(types::I64, 0)
        } else {
            args[0]
        };
        let params = &[P, P, P, U, U, P, P, U, P, P, P, U];
        let results = &[U, K, W, U, K];
        let operands = &[
            ctx, row, keys, count, args[6], args[7], args[8], args[9], args[10], args[11],
            args[12], site,
        ];
        let results = if let Some(name) = binding {
            self.calls
                .bound_call(self.object, &mut self.b, &name, params, results, operands)?
        } else {
            self.c_call(hirsel_core_protected_invoke, params, results, operands)?
        };
        self.call_failure(results[4], call.fail)?;
        for i in 0..4 {
            outputs[i] = results[i];
        }
        Ok(4)
    }
}

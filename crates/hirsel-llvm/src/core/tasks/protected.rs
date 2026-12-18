use super::*;

impl FunctionEmitter<'_> {
    pub(super) fn protected_invoke(
        &mut self,
        call: &CallSite,
        inputs: u8,
        args: &[Value],
        at: Value,
    ) -> Vec<Value> {
        let p = |v: &Value| ptr(v.clone());
        let u = |v: &Value| word(v.clone());
        let keys = self.temp(Type::bytes(32));
        for (i, key) in args[2..6].iter().enumerate() {
            let addr = self.offset(&keys, 8 * i as u64);
            self.store(&Type::I64, key, &addr, 8);
        }
        let binding =
            hirsel_core_ir::wf::private_kernel::imported_call(self.module, self.body, call);
        let operands = [
            ptr(CONTEXT),
            if binding.is_some() {
                ptr(Value::Null)
            } else {
                p(&args[0])
            },
            ptr(keys),
            word(int(inputs)),
            u(&args[6]),
            p(&args[7]),
            p(&args[8]),
            u(&args[9]),
            p(&args[10]),
            p(&args[11]),
            p(&args[12]),
            word(at),
        ];
        self.call_c_symbol(
            binding
                .as_deref()
                .unwrap_or(hirsel_core_protected_invoke.name()),
            &[U, K, W, U, K],
            &operands,
        )
    }
}

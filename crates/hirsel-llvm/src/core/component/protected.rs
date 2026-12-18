use super::*;

impl Runtime<'_> {
    pub(super) fn protected_entry(
        &self,
        component: &Component<'_>,
        sink: &mut dyn Sink,
        items: &mut Items,
    ) -> Result<()> {
        let root = &self.module.functions[component.root.index()];
        let core = &self.module.signatures[root.signature.index()];
        let public = abi::Return::for_signature(self.target, core, self.layouts, true);
        let (expected, _) = public.parameters(core, self.layouts, false, |_| 0);
        if root.body.is_none()
            || public.indirect
            || public.fields != [U8]
            || expected.len() != core.params.len() + 2
            || expected[..expected.len() - 1]
                .iter()
                .any(|p| p.ty != Type::Ptr)
            || self.target.c_abi().context_argument(false).operand != 0
        {
            return Err(refusal("invalid protected component kernel ABI".into()));
        }
        let params = [Local::Param(0)];
        let signature = FnSig::plain(Type::I8, [Type::Ptr]);
        sink.begin_function(component.entry, &signature, &params, &FnAttrs::default());
        let body = Body::default();
        let mut e = self.emitter(
            &body,
            abi::Return::on_target(self.target, &[U8]),
            false,
            sink,
            items,
        );
        let f = e.temp(Type::bytes(frame::FRAME_BYTES));
        for at in (0..frame::FRAME_BYTES).step_by(8) {
            e.put(&Type::I64, &int(0), &f, at);
        }
        let top = e.intrinsic("llvm.stacksave.p0", Type::Ptr, &[]);
        let sp = e.cast(Cast::PtrToInt, &Type::Ptr, &top, &Type::I64);
        let budget = int(frame::STACK_BUDGET);
        let low = e.cmp(Predicate::Ult, &Type::I64, &sp, &budget);
        let limit = e.bin(Binary::Sub, &Type::I64, &sp, &budget);
        let limit = e.select(&Type::I64, &low, &int(0), &limit);
        e.put(&Type::I64, &limit, &f, frame::STACK_LIMIT);
        let views = Value::Local(params[0]);
        let mut args = vec![ptr(f.clone())];
        for i in 0..core.params.len() {
            args.push(ptr(e.offset(&views, i as u64 * LIST_BYTES)));
        }
        args.push(word(int(0)));
        let callee = Value::global(e.items.function_symbol(component.root).to_owned());
        let results = e.invoke(&public, &callee, args, &CallAttrs::default());
        let sticky = e.word(&Type::I8, &f, frame::STATUS);
        let stopped = e.bin(Binary::Or, &Type::I8, &results[0], &sticky);
        e.ret(&Type::I8, &stopped);
        drop(e);
        sink.end_function();
        Ok(())
    }
}

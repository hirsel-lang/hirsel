use super::*;

impl Service {
    /// Compile the exact Publish member from a live hold acquired by the caller.
    /// This worker receives only the bundle and the selected row, in private scratch.
    pub fn compile_publication(
        &self,
        request: &PublishRequest,
        bundle: &[u8],
    ) -> Result<Built, Refusal> {
        let mut input = InputBudget(self.caps.input_bytes);
        input.charge(bundle.len())?;
        input.charge(1)?;
        serde_json::to_writer(&mut input, request).map_err(|_| Refusal::Limit(Limit::Input))?;
        let reply = worker::run_module(
            self,
            self.caps.input_bytes - input.0,
            &std::sync::atomic::AtomicBool::new(false),
            PUBLICATION_WORKER,
            self.caps,
            self.caps.diagnostics_bytes,
            |input| {
                serde_json::to_writer(&mut *input, request)?;
                input.write_all(b"\n")?;
                input.write_all(bundle)
            },
        )?;
        if !reply.status.success() {
            let diagnostics = String::from_utf8_lossy(&reply.diagnostics).into_owned();
            let refusal = if reply.status.code() == Some(PUBLICATION_UNSUPPORTED_EXIT) {
                Refusal::Unsupported(diagnostics)
            } else {
                Refusal::ToolRefusal(diagnostics)
            };
            return Err(refusal);
        }
        let bytes = reply.bytes;
        let module = Module::parse(&bytes).map_err(|error| unavailable(format!("{error:?}")))?;
        if module.header.coreir != request.module_root()
            || module.header.policy != 0
            || module.header.abi != hirsel_mod::abi()
        {
            return Err(unavailable(
                "the worker's module is for another publication request",
            ));
        }
        Ok(Built {
            key: module.header.key(),
            digest: hirsel_mod::digest(&bytes),
            bytes,
        })
    }
}

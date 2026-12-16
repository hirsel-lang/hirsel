use super::*;

pub(super) fn fixture_body(object: &ObjectModule, function: cranelift_module::FuncId) -> bool {
    const SUFFIXES: [&str; 3] = [".body", ".ok", ".ok-only"];
    let decls = object.declarations();
    let decl = decls.get_function_decl(function);
    decl.name.as_deref().is_some_and(|name| {
        SUFFIXES.iter().any(|s| name.ends_with(s))
            || (decl.linkage == Linkage::Preemptible
                && SUFFIXES
                    .iter()
                    .all(|s| decls.get_name(&format!("{name}{s}")).is_none()))
    })
}

#[derive(Default)]
pub(super) struct Code {
    pub(super) bytes: RefCell<Vec<u8>>,
    pub(super) clif: RefCell<String>,
    pub(super) assembly: RefCell<String>,
}

impl profile::Observer for Code {
    type Span = ();
    fn enter(&self, _: &'static str) {}
    fn compile(
        &self,
        object: &ObjectModule,
        function: cranelift_module::FuncId,
        isa: &dyn cranelift_codegen::isa::TargetIsa,
        context: &mut cranelift_codegen::Context,
    ) -> cranelift_codegen::CodegenResult<()> {
        let body = fixture_body(object, function);
        context.set_disasm(body);
        if body {
            *self.clif.borrow_mut() = context.func.display().to_string();
        }
        profile::Observer::compile(&(), object, function, isa, context)?;
        if body {
            let code = context.compiled_code().unwrap();
            *self.bytes.borrow_mut() = code.code_buffer().to_vec();
            *self.assembly.borrow_mut() = code.vcode.clone().unwrap();
        }
        Ok(())
    }
}

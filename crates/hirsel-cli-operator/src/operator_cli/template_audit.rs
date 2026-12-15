use super::Upload;
use crate::operator::{ClassRoom, Code, Registration};
use hirsel_cli_launcher::toolchain::TemplatePreflight;
use hirsel_cli_output::Failure;
use hirsel_core_ids::ContentHash;

pub(super) enum TemplateAudit<'a> {
    Deploy(&'a mut TemplatePreflight),
    Decision,
}

impl TemplateAudit<'_> {
    pub(super) fn check(
        mut self,
        registration: &Registration,
        upload: Option<&Upload>,
    ) -> Result<(), Failure> {
        for class in &registration.classes {
            let Code::Pinned(recipe) = class.code else {
                continue;
            };
            let proof = upload.ok_or_else(|| {
                Failure::input("template", "a Pinned class requires an attested code store")
            })?;
            let refused = |why: String| {
                Failure::input("template", format!("Places `{}`: {why}", class.param))
            };
            let template = hirsel_core_driver::code_admission::read_stored_recipe(
                &proof.store,
                ContentHash(recipe),
                &proof.limits,
            )
            .map_err(|why| refused(why.to_string()))?;
            let pooled = class.process_reason().is_none()
                && !matches!(class.room, Some(ClassRoom::Process))
                && registration.record.is_none();
            if let Self::Deploy(preflight) = &mut self
                && pooled
            {
                preflight
                    .pack7(
                        &proof.store,
                        ContentHash(recipe),
                        &template.launch,
                        &proof.limits,
                    )
                    .map_err(refused)?;
            }
        }
        Ok(())
    }
}

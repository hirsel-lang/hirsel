use super::Upload;
use crate::operator::{ClassRoom, Code, Registration};
use hirsel_cli_launcher::toolchain::{OfflinePreflight, TemplatePreflight};
use hirsel_cli_output::Failure;
use hirsel_core_ids::ContentHash;

pub(super) enum TemplateAudit<'a> {
    Deploy(&'a mut TemplatePreflight),
    Offline(&'a mut OfflinePreflight),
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
            if pooled {
                let root = ContentHash(recipe);
                match &mut self {
                    Self::Deploy(check) => {
                        check.pack7(&proof.store, root, &template.launch, &proof.limits)
                    }
                    Self::Offline(check) => {
                        check.pack7(&proof.store, root, &template.launch, &proof.limits)
                    }
                    Self::Decision => continue,
                }
                .map_err(refused)?;
            }
        }
        Ok(())
    }
}

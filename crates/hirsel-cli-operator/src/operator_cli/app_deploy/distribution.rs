use super::{Bindings, Envelope, Failure, Inputs, bind, config, refusal};
use hirsel_cli_package::apps;
use hirsel_core_driver::app::{Command, Evaluator, Selection};
use hirsel_core_ids::{CompilerIdentity, hex};
use serde_json::json;
use std::path::Path;

pub(in crate::operator_cli) struct Install<'a> {
    pub alias: &'a str,
    pub update: bool,
    pub reference: &'a str,
    pub pin: Option<&'a str>,
    pub cache: Option<&'a Path>,
    pub offline: bool,
    pub context: Option<&'a str>,
    pub request: Option<String>,
    pub recipes: &'a Bindings,
}

impl Install<'_> {
    pub(in crate::operator_cli) fn review(
        self,
        compiler: CompilerIdentity,
        mut inputs: Inputs,
        env: &mut Envelope,
    ) -> Result<(), Failure> {
        let bad = |why: String| Failure::input("app", why);
        let store = hirsel_config_schema::user_config::compiler_store().map_err(Failure::io)?;
        let mut evaluator = Evaluator::new(compiler, &store).map_err(Failure::io)?;
        let selection = Selection {
            command: Command::Deploy,
            offline: self.offline,
            ..Default::default()
        };
        let resolved = apps::resolve(
            &mut evaluator,
            self.reference,
            self.pin,
            &selection,
            self.cache,
            self.offline,
        )
        .map_err(|e| bad(e.to_string()))?;
        let (sites, settings): (Vec<_>, Vec<_>) = inputs.settings.into_iter().partition(|s| {
            ["deploy.origin.", "deploy.suffix.", "deploy.region."]
                .iter()
                .any(|prefix| s.starts_with(prefix))
        });
        inputs.settings = settings;
        let guard = inputs
            .settings
            .iter()
            .find_map(|s| s.strip_prefix("deploy.stack.previous="))
            .map(|s| hex::decode_lower_32(s).ok_or_else(|| bad("invalid previous revision".into())))
            .transpose()?;
        let (bindings, mut report) = resolved
            .review(self.alias, self.update, None, guard, &sites)
            .map_err(bad)?;
        let capture = evaluator.revalidate(&resolved.app.plan).map_err(refusal)?;
        let mut plan = evaluator
            .check_at(&capture, &selection, &bindings)
            .map_err(refusal)?;
        bind(&mut plan, self.recipes)?;
        config::settle(&mut plan).map_err(bad)?;
        inputs.manifest = plan.workspace.clone();
        inputs.recipes = plan
            .release
            .recipes
            .iter()
            .filter_map(|(key, value)| Some((key.clone(), value.clone()?)))
            .collect();
        report["unresolved"] = json!(plan.unresolved);
        report["requested_grants"] = json!(plan.requested_grants);
        report["effective_grants"] = json!(plan.effective_grants);
        report["configuration"] = json!(plan.release.configuration);
        report["classes"] = json!(plan.class_ceilings);
        report["limits"] = json!(plan.root_limits);
        report["reviewable"] = false.into();
        let operation =
            super::super::request_id(self.request).map_err(|e| Failure::input("request-id", e))?;
        report["operation"] = hex::encode(&operation).into();
        env.text.push(format!(
            "{} {} {} ({})",
            if self.update { "Update" } else { "Deploy" },
            self.alias,
            report["root"],
            resolved.provenance
        ));
        if plan.unresolved.iter().any(|s| s.starts_with("deploy.")) {
            env.text
                .push(format!("Unresolved site bindings {}", report["unresolved"]));
            env.set_result(json!({"distribution":report}));
            return Ok(());
        }
        let declaration = config::Declaration::from_plan(&plan, &capture, &inputs.settings)
            .map_err(|why| Failure::input("manifest", why))?;
        super::super::offline::offline_plan(compiler, inputs, declaration, None, env)?;
        env.result_mut()["distribution"] = report;
        Ok(())
    }
}

//! Deploy of an `app.hirsel` release. The compiler checks the composition once into a
//! [`CheckedPlan`]; the operator binds its recipe slots and review to that same value and
//! reopens the reviewed inputs immediately before any effect.
use super::{
    config,
    context::Target,
    decision::DeployApprove,
    finite::{Envelope, Failure},
    receipt::Inputs,
    wait::Wait,
};
use hirsel_code_admission::app::{CheckedPlan, Diagnostic};
use hirsel_code_admission::parse_root;
pub(super) use hirsel_core_driver::app::Evaluator;
use std::collections::BTreeMap;
use std::path::Path;

/// The operator's `--recipe` arguments, over one namespace of roots, jobs and templates.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Bindings {
    #[default]
    Absent,
    /// A bare `--recipe HASH`: unambiguous only for a release with one recipe slot.
    Single(String),
    Keyed(BTreeMap<String, String>),
}

/// Split `MEMBER=HASH` and check the hash.
pub(super) fn member_binding(text: &str) -> Result<(&str, &str), String> {
    let (name, hash) = text
        .split_once('=')
        .filter(|(name, _)| !name.is_empty())
        .ok_or("--recipe requires MEMBER=HASH")?;
    parse_root(hash).map_err(|why| format!("--recipe {name}: {why}"))?;
    Ok((name, hash))
}

impl Bindings {
    pub fn parse(values: &[String]) -> Result<Self, Failure> {
        let bad = |why: String| Failure::input("recipe", why);
        let mut keyed = BTreeMap::new();
        let mut single = None;
        for value in values {
            if value.contains('=') {
                let (name, hash) = member_binding(value).map_err(bad)?;
                if keyed.insert(name.to_owned(), hash.to_owned()).is_some() {
                    return Err(bad(format!("duplicate --recipe binding for {name}")));
                }
            } else {
                parse_root(value).map_err(|why| bad(format!("--recipe: {why}")))?;
                if single.replace(value.clone()).is_some() {
                    return Err(bad(
                        "a bare --recipe HASH names one recipe; bind several as --recipe MEMBER=HASH"
                            .into(),
                    ));
                }
            }
        }
        match (single, keyed.is_empty()) {
            (None, true) => Ok(Self::Absent),
            (Some(hash), true) => Ok(Self::Single(hash)),
            (None, false) => Ok(Self::Keyed(keyed)),
            (Some(_), false) => Err(bad(
                "combine no bare --recipe HASH with --recipe MEMBER=HASH".into(),
            )),
        }
    }

    pub fn is_absent(&self) -> bool {
        matches!(self, Self::Absent)
    }
}

fn refusal(d: Diagnostic) -> Failure {
    Failure::input("app", d)
}

/// The host a live release goes to and how the operator asked for it.
pub(super) struct Live<'a> {
    pub target: Target,
    pub request: Vec<u8>,
    pub plan: bool,
    pub approve: Option<&'a DeployApprove>,
    pub wait: Option<&'a Wait>,
}

/// One reviewed release: the checked plan with the operator's bindings and decision on it.
pub(super) struct Review {
    compiler: hirsel_core_ids::CompilerIdentity,
    evaluator: Evaluator,
    pub plan: CheckedPlan,
}

impl Review {
    /// `None` when the target names no composition: a `*.hcfg` file, or a directory
    /// without `app.hirsel`, deploys as a standalone package.
    pub(super) fn open(
        compiler: hirsel_core_ids::CompilerIdentity,
        store: &Path,
        target: &Path,
        offline: bool,
        package_store: Option<&Path>,
        bindings: &Bindings,
        settings: &[String],
    ) -> Result<Option<Self>, Failure> {
        let Some((evaluator, mut plan)) =
            config::open_release(compiler, store, target, offline, package_store)
                .map_err(refusal)?
        else {
            return Ok(None);
        };
        let mut assignments = settings.to_vec();
        bind_fronts(&mut plan, &mut assignments)?;
        bind(&mut plan, bindings)?;
        config::settle(&mut plan).map_err(|why| Failure::input("grants", why))?;
        let mut reviewed = settings.to_vec();
        reviewed.sort();
        plan.operator_decision_digest = Some(plan.decision_digest(reviewed.join("\n").as_bytes()));
        Ok(Some(Self {
            compiler,
            evaluator,
            plan,
        }))
    }

    pub(super) fn declaration(&self, settings: &[String]) -> Result<config::Declaration, Failure> {
        let capture = self.evaluator.revalidate(&self.plan).map_err(refusal)?;
        let assignments = settings
            .iter()
            .filter(|s| !s.starts_with(FRONT))
            .cloned()
            .collect::<Vec<_>>();
        config::Declaration::from_plan(&self.plan, &capture, &assignments)
            .map_err(|why| Failure::input("manifest", why))
    }

    /// Reopen the reviewed inputs, then plan or perform the release. A changed lock, asset,
    /// package or composition since [`Review::open`] refuses before anything is written.
    pub(super) fn deliver(
        mut self,
        mut inputs: Inputs,
        live: Option<Live<'_>>,
        env: &mut Envelope,
    ) -> Result<(), Failure> {
        inputs.recipes = self
            .plan
            .release
            .recipes
            .iter()
            .filter_map(|(k, v)| Some((k.clone(), v.clone()?)))
            .collect();
        let Some(live) = live else {
            let declaration = self.declaration(&inputs.settings)?;
            super::offline::offline_plan(self.compiler, inputs, declaration, None, env)?;
            let review = self.plan.inspect_json().map_err(Failure::damaged)?;
            env.result_mut()["app"] = review;
            return Ok(());
        };
        live.wait.map(Wait::restart).transpose()?;
        let authority = live.target.authority()?;
        let bounds = live
            .target
            .bounds(authority, live.wait.map(Wait::observer))
            .map_err(|e| super::receipt::fleet::catalog(e, super::finite::Effect::None))?;
        let mut verified = Vec::new();
        for (key, recipe) in &inputs.recipes {
            let (_, upload, _, _) = inputs.attested_submission(recipe, &[], &bounds)?;
            if upload.is_some_and(|u| u.recipe.launch.target != bounds.target) {
                return Err(Failure::input(
                    "target",
                    format!(
                        "NoEligibleTarget: recipe {key}: attested recipe cannot run on the selected host"
                    ),
                ));
            }
            verified.push(key.clone());
        }
        self.plan
            .verify_recipes(&verified)
            .map_err(|why| Failure::input("recipe", why))?;
        if !self.plan.unresolved.is_empty() {
            return Err(Failure::input(
                "recipe",
                format!(
                    "the release is unresolved: {}; bind each slot with --recipe MEMBER=HASH",
                    self.plan.unresolved.join(", ")
                ),
            ));
        }
        let declaration = self.declaration(&inputs.settings)?;
        let revision = self.plan.key.clone();
        super::revision::submit(
            self.compiler,
            inputs,
            declaration,
            revision,
            &live.target,
            &live.request,
            live.plan,
            live.approve,
            live.wait,
            env,
            &|| {
                self.evaluator.revalidate(&self.plan).map_err(refusal)?;
                live.wait.map(Wait::restart).transpose().map(drop)
            },
        )
    }
}

/// Fill required recipe slots. A supplied hash stays unverified until its object is checked.
fn bind(plan: &mut CheckedPlan, bindings: &Bindings) -> Result<(), Failure> {
    let slots = plan.release.recipes.keys().cloned().collect::<Vec<_>>();
    let pairs = match bindings {
        Bindings::Absent => return Ok(()),
        Bindings::Single(hash) => match slots.as_slice() {
            [only] => vec![(only.clone(), hash.clone())],
            _ => {
                return Err(Failure::input(
                    "recipe",
                    format!(
                        "a bare --recipe HASH is ambiguous across recipe slots {}; pass --recipe MEMBER=HASH",
                        slots.join(", ")
                    ),
                ));
            }
        },
        Bindings::Keyed(keyed) => keyed.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
    };
    plan.bind_recipes(&pairs).map_err(|why| {
        Failure::input(
            "recipe",
            format!("{why}; recipe slots: {}", slots.join(", ")),
        )
    })
}

pub(super) mod distribution;

pub(super) const FRONT: &str = "deploy.front.";

fn bind_fronts(plan: &mut CheckedPlan, settings: &mut Vec<String>) -> Result<(), Failure> {
    let bad = |why: &str| Failure::input("front", why.to_owned());
    for text in settings.iter().filter_map(|s| s.strip_prefix(FRONT)) {
        let (key, value) = text
            .split_once('=')
            .ok_or_else(|| bad("expected class Front assignment"))?;
        let (manager, param) = key
            .rsplit_once('.')
            .ok_or_else(|| bad("expected manager and class parameter"))?;
        let mut fields = value.split(',');
        let suffix = fields.next().unwrap_or_default();
        let mode = fields.next();
        let access = match mode {
            Some("private") if fields.next().is_none() => None,
            Some("wake" | "no-wake") => {
                let mut origins = fields.map(str::to_owned).collect::<Vec<_>>();
                origins.sort();
                Some((origins, mode == Some("wake")))
            }
            _ => {
                return Err(bad(
                    "expected suffix,private or suffix,wake|no-wake,ORIGIN[,ORIGIN...]",
                ));
            }
        };
        plan.bind_front_access(manager, param, suffix, access)
            .map_err(|why| bad(&why))?;
    }
    settings.retain(|s| !s.starts_with(FRONT));
    Ok(())
}

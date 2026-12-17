use super::inventory::{digest, identity, ship};
use super::sink::Decision;
use super::{
    Binding, Capture, CheckedPlan, ClassPolicies, Connect, Diagnostic, Evaluator, FrontDecision,
    Kind, Own, Release, Selection, Ship,
};
use hirsel_core_ids::launch::ClassFront;
use hirsel_pkg::package_dir::path_rule;
use std::collections::{BTreeMap, BTreeSet};

impl Evaluator {
    fn fingerprint(
        &self,
        capture: &Capture,
        packages: &BTreeMap<String, super::inventory::Package>,
        assets: &BTreeMap<String, super::inventory::Inventory>,
    ) -> Result<(String, BTreeMap<String, String>), Diagnostic> {
        let compiler = self.compiler.0.to_string();
        let std = crate::PackageProduct::bundled_std_digest().to_string();
        let ids = packages
            .iter()
            .map(|(name, p)| {
                (
                    name.clone(),
                    identity(
                        "hirsel.app.package.v1",
                        &(&p.id, &p.files, &p.pins, &compiler, &std),
                    ),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let root = capture
            .resolution
            .workspace
            .root_manifest()
            .map_err(|e| capture.source.sites[0].error("APP-PACKAGE", e.to_string()))?;
        let fingerprint = identity(
            "hirsel.app.capture.v1",
            &(
                &capture.path,
                capture.explicit,
                digest(&capture.bytes),
                digest(root),
                capture.lock.as_deref().map(digest),
                &ids,
                assets,
                &compiler,
                &std,
            ),
        );
        Ok((fingerprint, ids))
    }

    /// Reopen only the reviewed inputs. Never evaluate a replacement composition.
    /// Use the returned snapshot for compilation immediately before performing effects.
    pub fn revalidate(&self, plan: &CheckedPlan) -> Result<Box<Capture>, Diagnostic> {
        let at = super::Span {
            source: plan.source.clone(),
            line: 1,
            column: 1,
            start: 0,
            end: 0,
        };
        let stale = |why: String| at.error("APP-STALE", format!("reviewed inputs changed: {why}"));
        let selected = if plan.explicit {
            &plan.source
        } else {
            plan.source
                .parent()
                .ok_or_else(|| stale("invalid source".into()))?
        };
        let super::Discovery::Composition(mut capture) =
            super::discover_with_sources(&plan.workspace, selected, plan.sources.0.clone())
                .map_err(|e| stale(e.to_string()))?
        else {
            return Err(stale("missing composition".into()));
        };
        let mut packages = capture.packages().map_err(stale)?;
        let mut assets = BTreeMap::new();
        for (r, _) in &plan.provenance {
            if r.kind == Kind::Class && !packages.contains_key(&r.selector) {
                let package = capture
                    .ceiling(&r.selector, &mut Vec::new())
                    .map_err(stale)?;
                let manifest = package
                    .files
                    .values()
                    .next()
                    .ok_or_else(|| stale("missing ceiling manifest".into()))?;
                capture
                    .ceilings
                    .insert(r.selector.clone(), manifest.digest.clone());
                packages.insert(r.selector.clone(), package);
            }
            if matches!(r.kind, Kind::Assets | Kind::PlaceAssets) && !assets.contains_key(&r.value)
            {
                assets.insert(r.value.clone(), capture.assets(&r.value).map_err(stale)?);
            }
        }
        if capture.root() != plan.workspace
            || self.fingerprint(&capture, &packages, &assets)?.0 != plan.capture_digest
        {
            return Err(stale("capture fingerprint mismatch".into()));
        }
        Ok(capture)
    }

    pub fn check(
        &mut self,
        capture: &Capture,
        selection: &Selection,
    ) -> Result<CheckedPlan, Diagnostic> {
        self.check_at(capture, selection, &Default::default())
    }

    pub fn check_at(
        &mut self,
        capture: &Capture,
        selection: &Selection,
        bindings: &super::distribution::SiteBindings,
    ) -> Result<CheckedPlan, Diagnostic> {
        let result = self.evaluate(&capture.source, selection, capture.helpers()?, bindings)?;
        let site = &capture.source.sites[0];
        let mut packages = capture
            .packages()
            .map_err(|e| site.error("APP-PACKAGE", e))?;
        let mut plan = CheckedPlan {
            key: result.key,
            explicit: capture.explicit,
            workspace: capture.root().to_path_buf(),
            source: capture.path.clone(),
            selection: selection.clone(),
            selected: result.selected,
            ship: Ship::default(),
            connect: Connect::default(),
            own: Own::default(),
            release: Release::default(),
            capture_digest: String::new(),
            desired_state_digest: String::new(),
            operator_decision_digest: None,
            provenance: Vec::new(),
            requested_grants: BTreeMap::new(),
            class_ceilings: BTreeMap::new(),
            effective_grants: BTreeMap::new(),
            root_limits: BTreeMap::new(),
            unresolved: Vec::new(),
            sources: super::StoredSources(capture.resolution.store.clone()),
        };
        for (slot, (row, _, _)) in result.sites.into_iter().zip(&result.rows) {
            if let Some((key, kind)) = slot {
                bindings
                    .register(&mut plan.release.sites, key, kind, row)
                    .map_err(|why| site.error("APP-SITE", why))?;
            }
        }
        bindings
            .check(&plan.release.sites, &mut plan.unresolved)
            .map_err(|why| site.error("APP-SITE", why))?;
        plan.selected.sort();
        plan.selected.dedup();
        let workspace_packages = packages.keys().cloned().collect::<BTreeSet<_>>();
        let mut assets = BTreeMap::new();
        let mut roots = BTreeMap::new();
        let mut class_templates = BTreeSet::new();
        let mut bundle_edges: BTreeMap<&str, Vec<(&super::Fact, &super::Span)>> = BTreeMap::new();
        let mut destinations = BTreeSet::new();
        let mut narrowed_grants: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let functions = result
            .rows
            .iter()
            .filter(|(r, _, _)| {
                matches!(
                    r.kind,
                    Kind::Entry | Kind::LocalProgram | Kind::Host | Kind::Local | Kind::Job
                )
            })
            .map(|(r, _, _)| (&r.key, r.value.as_str()))
            .collect::<BTreeMap<_, _>>();
        for (r, origin, front) in &result.rows {
            let span = capture.source.sites.get(*origin).unwrap_or(site);
            let fail = |e: String| {
                let mut d = span.error("APP-INPUT", e);
                d.key = r.key.clone();
                d.slot = r.slot.clone();
                d
            };
            plan.provenance.push((r.clone(), span.clone()));
            if r.kind == Kind::Class && !packages.contains_key(&r.selector) && !r.required {
                packages.insert(
                    r.selector.clone(),
                    capture
                        .ceiling(&r.selector, &mut plan.unresolved)
                        .map_err(fail)?,
                );
            }
            if matches!(r.kind, Kind::Class | Kind::Tool | Kind::RouteTool) {
                if (r.kind != Kind::Class || r.required)
                    && !workspace_packages.contains(&r.selector)
                {
                    return Err(fail("missing runnable template or tool package".into()));
                }
                roots.insert(r.peer.clone(), r.selector.clone());
                if r.kind == Kind::Class {
                    if let Some(ClassFront::BrowserAssets { surface, .. }) = front {
                        packages[&r.selector]
                            .check_browser_root(surface)
                            .map_err(fail)?;
                    }
                    class_templates.insert(r.peer.clone());
                }
            }
            if matches!(
                r.kind,
                Kind::Sdk | Kind::TemplateSdk | Kind::ProtocolSdk | Kind::Workdir
            ) {
                path_rule(&r.value, "").map_err(fail)?;
                let mut path = capture.root().to_owned();
                for component in r.value.split('/') {
                    path.push(component);
                    if path.is_symlink() {
                        return Err(fail("output or workdir crosses a symbolic link".into()));
                    }
                }
                if r.kind == Kind::Workdir && !path.is_dir() {
                    return Err(fail("missing workdir".into()));
                }
                let sdk_source = if r.selector.is_empty() {
                    &r.package
                } else {
                    &r.selector
                };
                if r.kind == Kind::TemplateSdk && !workspace_packages.contains(sdk_source) {
                    return Err(fail("unknown template SDK source".into()));
                }
                if matches!(r.kind, Kind::TemplateSdk | Kind::ProtocolSdk) {
                    continue;
                }
            }
            if r.kind == Kind::RootLimit && r.value == "template" {
                hirsel_config_schema::launch::BUILD_ROOT
                    .check(r.amount)
                    .map_err(fail)?;
                plan.root_limits.insert(r.key.clone(), r.amount);
                continue;
            }
            if !workspace_packages.contains(&r.package) {
                return Err(fail("unknown member package".into()));
            }
            let owner = packages
                .get(&r.package)
                .ok_or_else(|| fail(format!("unknown package selector {}", r.package)))?;
            if matches!(
                r.kind,
                Kind::Entry | Kind::Host | Kind::Local | Kind::LocalProgram | Kind::Job
            ) {
                roots.insert(r.key.clone(), r.package.clone());
            }
            if r.kind == Kind::Bundle {
                if !workspace_packages.contains(&r.value) || r.package == r.value {
                    return Err(fail("unknown or circular bundle package".into()));
                }
                bundle_edges
                    .entry(r.package.as_str())
                    .or_default()
                    .push((r, span));
            }
            if r.kind == Kind::Argument && r.amount == 0 {
                return Err(fail("invalid argument position".into()));
            }
            if r.kind == Kind::RootLimit {
                hirsel_config_schema::launch::BUILD_ROOT
                    .check(r.amount)
                    .map_err(fail)?;
                plan.root_limits.insert(r.key.clone(), r.amount);
            }
            if r.kind == Kind::Grants {
                let narrowed: Vec<String> = if r.amount == 0 {
                    if !r.value.is_empty() {
                        return Err(fail("invalid grant ceiling".into()));
                    }
                    Vec::new()
                } else {
                    let items: Vec<String> = r.value.split('\n').map(str::to_owned).collect();
                    if items.len() as u64 != r.amount || items.iter().any(|g| g.is_empty()) {
                        return Err(fail("invalid grant ceiling".into()));
                    }
                    items
                };
                let declared = owner.requested();
                let mut deduped = Vec::with_capacity(narrowed.len());
                for grant in &narrowed {
                    if !declared.contains(grant) {
                        return Err(fail(format!(
                            "grant {grant:?} widens declared ceiling for {}",
                            r.key
                        )));
                    }
                    if !deduped.contains(grant) {
                        deduped.push(grant.clone());
                    }
                }
                narrowed_grants.insert(r.key.clone(), deduped);
            }
            owner
                .check(
                    r,
                    functions.get(&r.key).copied().unwrap_or(""),
                    selection.command == super::Command::Dev && plan.selected.contains(&r.key),
                )
                .map_err(fail)?;
            if matches!(
                r.kind,
                Kind::Bundle
                    | Kind::Assets
                    | Kind::PlaceAssets
                    | Kind::Link
                    | Kind::Argument
                    | Kind::PrivateEnv
                    | Kind::ProgramInput
                    | Kind::Class
                    | Kind::Export
                    | Kind::ProgramExport
            ) {
                path_rule(&r.slot, "").map_err(fail)?;
                if r.slot.contains('/') {
                    return Err(fail("invalid destination name".into()));
                }
            }
            if matches!(r.kind, Kind::Assets | Kind::PlaceAssets) && !assets.contains_key(&r.value)
            {
                assets.insert(r.value.clone(), capture.assets(&r.value).map_err(fail)?);
            }
        }
        check_bundle_cycles(&bundle_edges)?;
        let (fingerprint, ids) = self.fingerprint(capture, &packages, &assets)?;
        plan.capture_digest = fingerprint;
        for (key, selector) in &roots {
            plan.requested_grants
                .insert(key.clone(), packages[selector].requested());
            if class_templates.contains(key) {
                plan.class_ceilings
                    .insert(key.clone(), packages[selector].class_ceiling());
            }
        }
        for (key, narrowed) in narrowed_grants {
            if let Some(ceiling) = plan.class_ceilings.get(&key) {
                for grant in &narrowed {
                    if !ceiling.contains(grant) {
                        return Err(site.error(
                            "APP-INPUT",
                            format!("grant {grant:?} widens class ceiling for {key}"),
                        ));
                    }
                }
            }
            plan.requested_grants.insert(key, narrowed);
        }
        for (index, decision) in result.choices {
            let r = &result.rows[index].0;
            if let Some(ceiling) = &result.rows[index].2 {
                let Some(super::ClassOrigin::Suffix(origin)) =
                    r.class_policy.as_ref().and_then(|p| p.origin.as_ref())
                else {
                    return Err(plan.provenance[index]
                        .1
                        .error("APP-INPUT", "missing class Front origin"));
                };
                let policy = super::FrontPolicy {
                    origin: origin.clone(),
                    ceiling: ceiling.clone(),
                    decision: FrontDecision::Pending,
                };
                let previous = plan
                    .class_fronts_mut()
                    .entry(r.key.clone())
                    .or_default()
                    .insert(r.slot.clone(), policy);
                if previous.is_none() {
                    plan.unresolved.push(front_decision(&r.key, &r.slot));
                }
            }
            match decision {
                Decision::Ship => {
                    plan.ship.slots.push(r.clone());
                    let files = match r.kind {
                        Kind::Bundle => &packages[&r.value].files,
                        Kind::Assets | Kind::PlaceAssets => &assets[&r.value],
                        _ => &packages[&r.package].files,
                    };
                    ship(&mut plan.ship.files, r, files);
                }
                Decision::Absent => plan
                    .connect
                    .bindings
                    .push(super::EndpointValue::new(r, Binding::Absent)),
                Decision::External => plan
                    .connect
                    .bindings
                    .push(super::EndpointValue::new(r, Binding::External)),
                Decision::Session => plan
                    .connect
                    .bindings
                    .push(super::EndpointValue::new(r, Binding::Session)),
                Decision::Contract => plan
                    .connect
                    .bindings
                    .push(super::EndpointValue::new(r, Binding::Contract)),
                Decision::Route => plan.connect.exports.push(r.clone()),
                Decision::Foreground => plan.own.foreground = Some(r.key.clone()),
                Decision::Provider => plan.own.providers.push(r.key.clone()),
                Decision::Attached => plan.own.attached.push(r.peer.clone()),
                Decision::DeveloperTool => plan.own.tools.push(r.clone()),
                Decision::Ready => plan.own.readiness.push(r.clone()),
                Decision::Hosted => {
                    if r.kind == Kind::Job {
                        plan.release.jobs.push(r.key.clone())
                    } else {
                        plan.release.roots.push(r.key.clone())
                    }
                    plan.release
                        .packages
                        .insert(r.key.clone(), ids[&r.package].clone());
                    plan.release.recipes.insert(r.key.clone(), None);
                }
                Decision::Recipe | Decision::OptionalRecipe => {
                    plan.release.templates.push(r.peer.clone());
                    plan.release
                        .packages
                        .insert(r.peer.clone(), ids[&r.selector].clone());
                    plan.release.configuration.push(r.clone());
                    if matches!(decision, Decision::Recipe) {
                        plan.release.recipes.insert(r.peer.clone(), None);
                    }
                }
                Decision::Configuration
                    if matches!(
                        r.kind,
                        Kind::Sdk
                            | Kind::Workdir
                            | Kind::TemplateSdk
                            | Kind::ProtocolSdk
                            | Kind::Class
                    ) || r.kind == Kind::Limits && selection.command == super::Command::Dev =>
                {
                    plan.own.configuration.push(r.clone())
                }
                Decision::Configuration => plan.release.configuration.push(r.clone()),
            }
        }
        plan.ship.slots.sort();
        plan.ship.files.sort();
        plan.connect.bindings.sort();
        plan.connect.exports.sort();
        plan.own.providers.sort();
        plan.own.tools.sort();
        plan.own.attached.sort();
        plan.own.attached.dedup();
        plan.own.readiness.sort();
        plan.own.configuration.sort();
        plan.release.roots.sort();
        plan.release.jobs.sort();
        plan.release.templates.sort();
        plan.release.templates.dedup();
        plan.release.configuration.sort_by(|a, b| {
            (
                &a.key,
                a.kind,
                (a.kind == Kind::Argument).then_some(a.amount),
                a,
            )
                .cmp(&(
                    &b.key,
                    b.kind,
                    (b.kind == Kind::Argument).then_some(b.amount),
                    b,
                ))
        });
        for f in &plan.ship.files {
            if !destinations.insert((&f.owner, &f.destination)) {
                return Err(site.error("APP-DESTINATION", "duplicate file destination"));
            }
        }
        for key in &plan.selected {
            let files = plan
                .ship
                .files
                .iter()
                .filter(|f| &f.owner == key)
                .collect::<Vec<_>>();
            let mut pins = vec![&ids[&roots[key]]];
            let slots = plan
                .ship
                .slots
                .iter()
                .filter(|r| &r.key == key)
                .collect::<Vec<_>>();
            for (r, _, _) in &result.rows {
                if r.key == *key && r.kind == Kind::Bundle {
                    pins.push(&ids[&r.value])
                }
            }
            pins.sort();
            plan.ship.input_digest.insert(
                key.clone(),
                identity("hirsel.app.input.v1", &(files, pins, slots)),
            );
            plan.unresolved.push(format!("effective grants {key}"));
        }
        for key in plan.release.recipes.keys() {
            plan.unresolved
                .push(format!("missing required recipe {key}"));
        }
        plan.release.permissions = self
            .permissions(capture, &plan)
            .map_err(|why| site.error("APP-PERMISSION", why))?;
        plan.unresolved.sort();
        plan.desired_state_digest = plan.desired_digest();
        Ok(plan)
    }
}

fn front_decision(manager: &str, param: &str) -> String {
    format!("class Front {manager:?} {param:?}")
}

impl CheckedPlan {
    fn class_fronts_mut(&mut self) -> &mut ClassPolicies {
        if self.selection.command == super::Command::Dev {
            &mut self.own.class_fronts
        } else {
            &mut self.release.class_fronts
        }
    }

    /// Approve exactly the declared surface, optionally reducing wake and Origins.
    pub fn bind_front_access(
        &mut self,
        manager: &str,
        param: &str,
        origin: &str,
        access: Option<(Vec<String>, bool)>,
    ) -> Result<(), String> {
        let policy = self
            .class_fronts_mut()
            .get(manager)
            .and_then(|classes| classes.get(param))
            .ok_or("unknown or private class Front")?;
        let requested = access.map(|(origins, wake)| policy.ceiling.with_access(origins, wake));
        self.bind_class_front(manager, param, origin, requested)
    }

    /// Bind one verified operator decision. A declaration alone never authorizes a route.
    pub fn bind_class_front(
        &mut self,
        manager: &str,
        param: &str,
        origin: &str,
        approved: Option<ClassFront>,
    ) -> Result<(), String> {
        let policy = self
            .class_fronts_mut()
            .get_mut(manager)
            .and_then(|classes| classes.get_mut(param))
            .ok_or("unknown or private class Front")?;
        if policy.origin != origin {
            return Err("unapproved class Front origin suffix".into());
        }
        if !matches!(policy.decision, FrontDecision::Pending) {
            return Err("duplicate class Front decision".into());
        }
        policy.decision = match approved {
            Some(front) => {
                policy.ceiling.check_narrowing(&front)?;
                FrontDecision::Approved(front)
            }
            None => FrontDecision::Private,
        };
        let pending = front_decision(manager, param);
        self.unresolved.retain(|e| e != &pending);
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    pub fn approved_class_front(
        &self,
        manager: &str,
        param: &str,
    ) -> Result<Option<&ClassFront>, &'static str> {
        let policies = if self.selection.command == super::Command::Dev {
            &self.own.class_fronts
        } else {
            &self.release.class_fronts
        };
        match policies
            .get(manager)
            .and_then(|classes| classes.get(param))
            .map(|p| &p.decision)
        {
            None | Some(FrontDecision::Private) => Ok(None),
            Some(FrontDecision::Pending) => Err("class Front is not approved"),
            Some(FrontDecision::Approved(front)) => Ok(Some(front)),
        }
    }

    pub fn check_class_front(
        &self,
        manager: &str,
        param: &str,
        origin: &str,
        requested: &ClassFront,
    ) -> Result<(), String> {
        let policies = if self.selection.command == super::Command::Dev {
            &self.own.class_fronts
        } else {
            &self.release.class_fronts
        };
        let policy = policies
            .get(manager)
            .and_then(|classes| classes.get(param))
            .ok_or("unknown or private class Front")?;
        if policy.origin != origin {
            return Err("unapproved class Front origin suffix".into());
        }
        let FrontDecision::Approved(approved) = &policy.decision else {
            return Err("class Front is not approved".into());
        };
        approved.check_narrowing(requested).map_err(String::from)
    }

    fn desired_digest(&self) -> String {
        hirsel_core_ids::ContentHash::of_parts(
            "hirsel.app.desired.v1",
            [self.desired_bytes().as_slice()],
        )
        .to_string()
    }

    /// The canonical desired-state bytes a host registration carries. Their identity under
    /// `hirsel.app.desired.v1` is `desired_state_digest`. Workspace paths never enter them.
    pub fn desired_bytes(&self) -> Vec<u8> {
        let hosted_files = self
            .ship
            .files
            .iter()
            .filter(|f| self.release.packages.contains_key(&f.owner))
            .collect::<Vec<_>>();
        let hosted_grants = self
            .effective_grants
            .iter()
            .filter(|(k, _)| self.release.packages.contains_key(*k))
            .collect::<BTreeMap<_, _>>();
        let hosted = (&self.key, &self.release, hosted_files, hosted_grants);
        if self.own.class_fronts.is_empty() {
            serde_json::to_vec(&hosted)
        } else {
            serde_json::to_vec(&(hosted, &self.own.class_fronts))
        }
        .expect("serializable app facts")
    }

    /// Populate effective grants only from verified operator settings/attestation,
    /// monotonically bounded by `requested_grants`.
    pub fn bind_effective_grants(
        &mut self,
        bindings: &BTreeMap<String, Vec<String>>,
    ) -> Result<(), String> {
        for (key, grants) in bindings {
            let requested = self
                .requested_grants
                .get(key)
                .ok_or_else(|| format!("unknown effective grants key {key}"))?;
            if self.effective_grants.contains_key(key) {
                return Err(format!("duplicate effective grants {key}"));
            }
            for grant in grants {
                if !requested.contains(grant) {
                    return Err(format!(
                        "effective grant {grant:?} outside requested grants for {key}"
                    ));
                }
            }
        }
        for (key, grants) in bindings {
            self.effective_grants.insert(key.clone(), grants.clone());
            self.unresolved
                .retain(|e| e != &format!("effective grants {key}"));
        }
        self.unresolved.sort();
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    /// Mark already-bound recipes as verified after operator object/target verification.
    pub fn verify_recipes(&mut self, verified: &[String]) -> Result<(), String> {
        for key in verified {
            match self.release.recipes.get(key) {
                Some(Some(_)) => {}
                Some(None) => return Err(format!("recipe {key} is not bound")),
                None => return Err(format!("unknown recipe key {key}")),
            }
        }
        for key in verified {
            self.unresolved
                .retain(|e| e != &format!("unverified recipe {key}"));
        }
        self.unresolved.sort();
        Ok(())
    }

    /// Keep a supplied hash unresolved until the operator verifies its object and target.
    pub fn bind_recipes(&mut self, bindings: &[(String, String)]) -> Result<(), String> {
        let mut slots = self.release.recipes.clone();
        for (key, hash) in bindings {
            let slot = slots
                .get_mut(key)
                .ok_or_else(|| format!("unknown recipe key {key}"))?;
            if slot.is_some() {
                return Err(format!("duplicate recipe {key}"));
            }
            let hex = hash.strip_prefix("sha256:").unwrap_or(hash);
            hirsel_core_ids::hex::decode_lower_32(hex)
                .ok_or_else(|| format!("invalid recipe {key}"))?;
            *slot = Some(hex.to_string());
        }
        for (key, _) in bindings {
            self.unresolved
                .retain(|e| e != &format!("missing required recipe {key}"));
            self.unresolved.push(format!("unverified recipe {key}"));
        }
        self.unresolved.sort();
        self.release.recipes = slots;
        self.desired_state_digest = self.desired_digest();
        self.operator_decision_digest = None;
        Ok(())
    }

    pub fn decision_digest(&self, reviewed_inputs: &[u8]) -> String {
        identity(
            "hirsel.app.decision.v1",
            &(&self.desired_state_digest, digest(reviewed_inputs)),
        )
    }

    pub fn inspect_json(&self) -> serde_json::Result<serde_json::Value> {
        serde_json::to_value(self)
    }
}

fn check_bundle_cycles(
    edges: &BTreeMap<&str, Vec<(&super::Fact, &super::Span)>>,
) -> Result<(), Diagnostic> {
    fn visit<'a>(
        node: &'a str,
        edges: &BTreeMap<&'a str, Vec<(&'a super::Fact, &'a super::Span)>>,
        state: &mut BTreeMap<&'a str, u8>,
        stack: &mut Vec<&'a str>,
    ) -> Result<(), Diagnostic> {
        state.insert(node, 1);
        stack.push(node);
        if let Some(outgoing) = edges.get(node) {
            for &(fact, span) in outgoing {
                let target = fact.value.as_str();
                match state.get(target).copied().unwrap_or(0) {
                    1 => {
                        let start = stack.iter().position(|&n| n == target).unwrap_or(0);
                        let cycle = stack[start..]
                            .iter()
                            .copied()
                            .chain(std::iter::once(target))
                            .collect::<Vec<_>>()
                            .join(" -> ");
                        let mut d =
                            span.error("APP-INPUT", format!("circular bundle package: {cycle}"));
                        d.key = fact.key.clone();
                        d.slot = fact.slot.clone();
                        return Err(d);
                    }
                    0 => visit(target, edges, state, stack)?,
                    _ => {}
                }
            }
        }
        stack.pop();
        state.insert(node, 2);
        Ok(())
    }

    let mut state = BTreeMap::new();
    let mut stack = Vec::new();
    for &node in edges.keys() {
        if state.get(node).copied().unwrap_or(0) == 0 {
            visit(node, edges, &mut state, &mut stack)?;
        }
    }
    Ok(())
}

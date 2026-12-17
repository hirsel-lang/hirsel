use super::*;

impl VerifiedRelease {
    pub(crate) fn startup_export(
        &mut self,
        frames: Option<&mut DevFrames>,
        target: impl Fn(&Identity) -> bool,
    ) -> Result<ExportClosure<()>, AdmissionError> {
        let serve = self
            .recipe
            .exports
            .iter()
            .position(|e| e.is_serve())
            .expect("verified Serve");
        // unbounded-ok: at most one reference per admitted root instance and one hash per admitted body.
        let budget = limits::local_budget();
        let debit = budget.debit();
        // The root names the configuration and activation directly. Keep every
        // specialization of those definitions. The descriptor checks use full identities.
        let instances = &self.serve_entry.0.module.instances;
        let mut direct = Vec::new();
        debit.reserve(&mut direct, instances.len())?;
        direct.extend(instances.iter().map(|instance| &instance.definition));
        direct.sort_unstable();
        direct.dedup();

        // Admission matched each slot to its bound identity, including internal
        // edges. Keep whole groups so the ordinary projection resolves cycles.
        let mut selected = Vec::new();
        for (code, body) in self.recipe.bodies.iter().zip(&self.bodies) {
            if body.has_pack_exports
                || target(&body.identity)
                || body.slots.iter().any(|slot| target(&slot.identity))
                || direct
                    .binary_search_by(|path| (*path).cmp(&body.identity.definition))
                    .is_ok()
            {
                debit.reserve(&mut selected, 1)?;
                selected.push(code.body.hash);
            }
        }
        // Recipe bodies are strictly ordered by hash.
        self.export_groups[serve].retain(|&index| {
            self.groups[index]
                .members
                .iter()
                .any(|member| selected.binary_search(&member.body).is_ok())
        });
        Ok(self.serving(true, frames.map(DevFrames::startup_projection), |_| ()))
    }
}

/// Admission facts and serving projection retained within one compiler session.
#[derive(Default)]
pub struct DevFrames {
    compiler: Option<CompilerIdentity>,
    frames: hirsel_code_admission::DevFrames,
    prepared: Option<super::prepared::CachedPrepared>,
    order: Vec<ContentHash>,
    projection: ProjectionRows,
}

impl DevFrames {
    pub(crate) fn startup_projection(&mut self) -> (&mut Vec<ContentHash>, &mut ProjectionRows) {
        (&mut self.order, &mut self.projection)
    }

    /// Verify a serving closure using this session's previous facts.
    /// The serving verifier still refuses foreign input before resolving it.
    pub fn admit_serving(
        &mut self,
        compiler: CompilerIdentity,
        store: &CodeStore,
        root: ContentHash,
        limits: &super::AdmissionLimits,
    ) -> Result<VerifiedRelease, AdmissionError> {
        self.checked_by(compiler);
        let verified = super::prepared::admit_local_with_verifier_cached::<false>(
            store,
            root,
            limits,
            &NativeSemantics,
            HostInstallation::Current(compiler),
            VerifyCore::Dev {
                frames: &mut self.frames,
                reread: !store.is_cache(),
                hold: false,
            },
            Some(&mut self.prepared),
        );
        self.compiler = Some(compiler);
        verified
    }

    fn checked_by(&mut self, compiler: CompilerIdentity) {
        if self.compiler != Some(compiler) {
            *self = Self {
                compiler: Some(compiler),
                ..Self::default()
            };
        }
    }

    pub(crate) fn admit(
        &mut self,
        compiler: CompilerIdentity,
        store: &CodeStore,
        root: ContentHash,
    ) -> Result<VerifiedRelease, AdmissionError> {
        self.checked_by(compiler);
        let verified = super::prepared::admit_local_with_verifier_cached::<true>(
            store,
            root,
            &limits::local_admission_limits(),
            &NativeSemantics,
            HostInstallation::Current(compiler),
            VerifyCore::Dev {
                frames: &mut self.frames,
                reread: !store.is_cache(),
                hold: true,
            },
            Some(&mut self.prepared),
        );
        self.compiler = Some(compiler);
        verified
    }

    #[cfg(test)]
    pub(crate) fn admit_installed(
        &mut self,
        compiler: CompilerIdentity,
        installed: &crate::installation::Installed,
        store: &CodeStore,
        root: ContentHash,
        limits: &super::AdmissionLimits,
    ) -> Result<VerifiedRelease, AdmissionError> {
        self.checked_by(compiler);
        let verified = super::prepared::admit_local_with_verifier_cached::<true>(
            store,
            root,
            limits,
            &NativeSemantics,
            HostInstallation::Selected(installed, compiler),
            VerifyCore::Dev {
                frames: &mut self.frames,
                reread: !store.is_cache(),
                hold: false,
            },
            Some(&mut self.prepared),
        );
        self.compiler = Some(compiler);
        verified
    }
}

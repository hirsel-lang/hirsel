use super::*;

impl PackedSlot {
    pub fn stage_candidate(
        &self,
        worker: &mut ContainedWorker,
        head: &HeadCheckout,
        image: &PackedImage,
        root_limit: u64,
        n_place: u64,
        scope: Arc<Scope>,
    ) -> Result<StagedPlace, PackedError> {
        if !self.slot.owns(&head.checkout)
            || image.dev_constructor().is_none()
            || !scope.belongs_to(hirsel_core_ids::ContentHash(image.identity.digest))
            || !scope.begin_registration(&head.execution, head.version(), n_place, &image.bindings)
        {
            return Err(PackedError::Entry(Refusal::Mismatch("candidate scope")));
        }
        StagedRegistration::can_stage(&head.execution)?;
        self.register(
            worker,
            head.checkout.version(),
            image,
            root_limit,
            n_place,
            Registration::Replacement(&head.execution, Some(scope)),
        )
    }
}

impl HeadCheckout {
    pub fn candidate_owner(
        &self,
        image: &PackedImage,
        n_place: u64,
        expected: hirsel_mod::DevBinding,
        supplier: Box<dyn Supplier>,
    ) -> Result<Owner, PackedError> {
        let digest = hirsel_core_ids::ContentHash(image.identity.digest);
        let owner = Owner::new(supplier, digest, expected.output);
        let mismatch = || PackedError::Entry(Refusal::Mismatch("candidate scope"));
        let current = self.routes.upgrade().ok_or_else(mismatch)?;
        if current.n_place != n_place
            || current.image.schema() != image.bindings.schema()
            || current.image.registration() != image.registration()
            || image.bindings.image().digest() != digest
            || !image
                .dev_constructor()
                .is_some_and(|(dev, _)| dev == expected)
        {
            return Err(mismatch());
        }
        // SAFETY: this exact installation pins the checked private adapter and
        // the launcher supplies its authorized input and closed result types.
        unsafe {
            owner.for_candidate(
                &self.execution,
                self.version(),
                n_place,
                image.bindings.clone(),
            )
        }
        .ok_or_else(mismatch)
    }

    pub fn registration_handle(&self) -> Option<u64> {
        hirsel_rt_host::runner_bindings::leases::current_handle(&self.execution)
    }

    pub fn bind_current(&self, scope: Arc<Scope>) -> bool {
        let Some(routes) = self.routes.upgrade() else {
            return false;
        };
        routes
            .image
            .handoff()
            .is_some_and(|h| scope.matches(routes.image.image().digest(), h.output))
            && hirsel_rt_host::runner_bindings::leases::bind_current(&self.execution, scope)
    }

    pub fn version(&self) -> u64 {
        self.checkout.version()
    }
}

impl Instance {
    pub(super) fn install_factory(
        &mut self,
        worker: &mut ContainedWorker,
        routes: &Arc<Routes>,
    ) -> Result<(), PackedError> {
        if let Some(transfer) = routes.image.handoff() {
            let (activation, captures) = self.wake(worker, routes)?;
            let directory = ServingDirectory {
                candidate: None,
                routes: routes.clone(),
                captures: std::mem::take(captures),
                table: activation.storage.table() as usize,
                transfer,
            };
            // SAFETY: the activation holds the table and image through retirement.
            activation.lease = Some(unsafe {
                RegistrationLease::install(&activation.execution, Arc::new(directory))
            }?);
        }
        Ok(())
    }
}

use super::*;

impl Registry {
    pub fn cell_words(&self, grant: u64, held: u64) -> CellWords {
        CellWords {
            grants: self.run.designations.weak(),
            owned: self.owned.weak(),
            grant,
            held,
        }
    }
    pub fn grant(&self, provider: Provider, handle: u64) -> u64 {
        let word = self.grant_with_terminal(provider, handle, Terminal::No);
        crate::port::track_derived_word(&provider, handle, &mut || self.cell_words(word, 0));
        word
    }
    /// Grant an `Env` or `Cred` word whose handle is the run's own grant,
    /// noting its kind so a value that carries it can snapshot it.
    pub fn host_grant(&self, provider: Provider, handle: u64, _kind: u8) -> u64 {
        let word = self.grant(provider, handle);
        #[cfg(feature = "record")]
        self.run
            .host_grants
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(word, _kind);
        word
    }
    pub fn grant_with_terminal(&self, provider: Provider, handle: u64, terminal: Terminal) -> u64 {
        self.designate(provider, handle, terminal, None)
    }
    pub(crate) fn dir_grant(&self, provider: Provider, handle: u64, rights: DirRights) -> u64 {
        let word = self.designate(provider, handle, Terminal::No, Some(rights));
        crate::port::track_derived_word(&provider, handle, &mut || self.cell_words(word, 0));
        word
    }
    fn designate(
        &self,
        provider: Provider,
        handle: u64,
        terminal: Terminal,
        dir_subset: Option<DirRights>,
    ) -> u64 {
        if let Err(stop) =
            hirsel_rt_kernel::worker_fault::room(hirsel_rt_kernel::worker_fault::RUNTIME_ROOM)
        {
            hirsel_rt_kernel::run_stop::raise(stop);
        }
        install_grant_lookup();
        let mut registry = self.run.designations.publish();
        let id = match next_id(&mut registry.next) {
            Ok(id) => DYNAMIC_GRANT | id,
            Err(stop) => {
                drop(registry);
                hirsel_rt_kernel::run_stop::raise(stop);
            }
        };
        registry.grants.insert(
            id,
            Arc::new(DynamicGrant {
                provider,
                handle,
                terminal,
                dir_subset,
            }),
        );
        id
    }
    pub fn resolve_grant(&self, handle: u64) -> ResolvedGrant {
        let designations = self.run.designations.existing();
        let grant = designations.as_ref().and_then(|d| d.grants.get(&handle));
        #[cfg(feature = "record")]
        if let Some(&(provider, handle)) = self.unit_grants.get(&handle) {
            return ResolvedGrant {
                provider: provider as *const Provider,
                handle,
                terminal: grant.map(|grant| grant.terminal),
                dir_subset: None,
            };
        }
        let Some(grant) = grant else {
            return RETIRED_GRANT;
        };
        // A cell's grant resolves to its slot's provider, so a withdrawal can
        // forget the grant while a wait still holds the provider. Other
        // grants stay pinned until teardown.
        ResolvedGrant {
            provider: crate::port::pinned(&grant.provider).unwrap_or(&raw const grant.provider),
            handle: grant.handle,
            terminal: Some(grant.terminal),
            dir_subset: grant.dir_subset,
        }
    }
}

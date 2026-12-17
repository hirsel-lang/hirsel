use super::*;

impl<'a> Frames<'a> {
    pub(super) fn reusable_installed(
        &self,
        pair: &BodyRef,
        prepared: Option<PreparedEvidence<'_>>,
        budget: &Debit<'_>,
    ) -> Option<&'a Arc<CachedInstalledBody>> {
        let prepared = prepared?;
        let prior = self.previous?;
        let pair_key = (key(&pair.body), key(&pair.annex));
        let hit = prior.installed_bodies.get(&pair_key)?;
        (prepared.member(pair) == Some(&hit.member)
            && budget.limit_depth() >= hit.member.debits.depth as usize)
            .then_some(hit)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn replay_installed(
        &mut self,
        root: ContentHash,
        pair: &BodyRef,
        hit: &Arc<CachedInstalledBody>,
        recipe: &Recipe,
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
    ) -> Result<BodySummary, AdmissionError> {
        let ctx = |e: AdmissionError| {
            e.with_limit_context(Some(root), Some(ObjectKind::Body), Some(pair.body.hash))
        };
        let debits = hit.member.debits;
        let debit = |n: u64| usize::try_from(n).unwrap_or(usize::MAX);
        budget
            .charge_members(debit(debits.members))
            .map_err(|e| ctx(e.into()))?;
        budget
            .charge_slots(debit(debits.slots))
            .map_err(|e| ctx(e.into()))?;
        budget
            .charge_bytes(debit(debits.bytes))
            .map_err(|e| ctx(e.into()))?;
        self.requirements(
            &hit.member,
            &hit.summary.identity,
            recipe,
            budget,
            supports_tag,
            seen_tags,
            first_engine_err,
        )?;
        let summary = hit.summary.clone();
        self.next
            .installed_bodies
            .insert((key(&pair.body), key(&pair.annex)), Arc::clone(hit));
        self.installed_pairs += 1;
        hirsel_meter::trace::count("admission installed pairs", 1);
        Ok(summary)
    }

    /// The summary of a pair an installed library covers, replaying the
    /// member's recorded debits and engine requirements instead of decoding
    /// its body.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn installed_body(
        &mut self,
        root: ContentHash,
        pair: &BodyRef,
        recipe: &Recipe,
        budget: &Debit<'_>,
        prepared: Option<PreparedEvidence<'_>>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
    ) -> Result<Option<BodySummary>, AdmissionError> {
        if let Some(hit) = self.reusable_installed(pair, prepared, budget) {
            return self
                .replay_installed(
                    root,
                    pair,
                    hit,
                    recipe,
                    budget,
                    supports_tag,
                    seen_tags,
                    first_engine_err,
                )
                .map(Some);
        }
        let Some(prepared) = prepared else {
            return Ok(None);
        };
        let ctx = |e: AdmissionError| {
            e.with_limit_context(Some(root), Some(ObjectKind::Body), Some(pair.body.hash))
        };
        let pair_key = (key(&pair.body), key(&pair.annex));
        let Some(installed) = prepared.installed(pair, budget).map_err(ctx)? else {
            return Ok(None);
        };
        let member = installed.member;
        let abi = installed.abi;
        self.requirements(
            member,
            &abi.identity,
            recipe,
            budget,
            supports_tag,
            seen_tags,
            first_engine_err,
        )?;
        let summary = BodySummary {
            identity: Arc::new(abi.identity),
            signature: abi.signature,
            slots: abi.slots.into(),
            constant_slots: member
                .constants
                .iter()
                .map(|c| c.path.clone())
                .collect::<Vec<_>>()
                .into(),
            pack_export: abi.pack_export,
            has_pack_exports: abi.has_pack_exports,
            function_count: abi.function_count,
            has_entry_params: false,
            has_error_desc: abi.has_error_desc,
            export_decl: abi.export_decl.map(Arc::new),
            values: Vec::new(),
            installed: (!member.constants.is_empty()).then(|| {
                member
                    .constants
                    .iter()
                    .map(|c| (c.value, c.object))
                    .collect()
            }),
        };
        if self.previous.is_some() {
            self.next.installed_bodies.insert(
                pair_key,
                Arc::new(CachedInstalledBody {
                    member: member.clone(),
                    summary: summary.clone(),
                    ids: OnceLock::new(),
                }),
            );
        }
        self.installed_pairs += 1;
        hirsel_meter::trace::count("admission installed pairs", 1);
        Ok(Some(summary))
    }

    #[allow(clippy::too_many_arguments)]
    fn requirements(
        &mut self,
        member: &crate::prepared::Member,
        identity: &Identity,
        recipe: &Recipe,
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
    ) -> Result<(), AdmissionError> {
        let mut row = self.requirements.as_ref().map(|_| [0; engine::ROW]);
        for &code in &member.requirements {
            let req = engine::Requirement::from_code(code)?;
            if let Some(row) = row.as_mut() {
                req.insert(row);
            }
            check_requirement(
                req,
                identity,
                recipe,
                budget,
                supports_tag,
                seen_tags,
                first_engine_err,
            )?;
        }
        if let (Some(rows), Some(row)) = (&mut self.requirements, row) {
            rows.push(row);
        }
        Ok(())
    }
}

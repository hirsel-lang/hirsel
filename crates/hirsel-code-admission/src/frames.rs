use super::*;
use hirsel_core_ir::release_recipe::BodyRef;
use std::borrow::Cow;
use std::sync::Arc;

#[derive(Default)]
pub(super) struct Frames {
    pub(super) installed_pairs: u64,
    pub(super) unpacked_bodies: u64,
    // Speculative workers must not prime the runtime cache for a serial fallback.
    pub(super) deferred: Option<Vec<crate::verify_core::Verdict>>,
    /// The requirements of each member of a private runtime pack, in order.
    pub(super) requirements: Option<Vec<[u8; engine::ROW]>>,
}

impl Frames {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stream_body(
        &mut self,
        root: ContentHash,
        idx: usize,
        pair: &BodyRef,
        recipe: &Recipe,
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        verify_core: &VerifyCore<'_>,
        prepared: Option<PreparedEvidence<'_>>,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
        first_wf_err: &mut Option<AdmissionError>,
        entry_candidate: &mut Option<(usize, DecodedBody, Arc<Annex>)>,
        mut load: impl FnMut(ObjectKind, &ObjectRef, &Debit<'_>) -> Result<Vec<u8>, AdmissionError>,
    ) -> Result<BodySummary, AdmissionError> {
        if let Some(summary) = self.installed_body(
            root,
            pair,
            recipe,
            budget,
            prepared,
            supports_tag,
            seen_tags,
            first_engine_err,
        )? {
            return Ok(summary);
        }
        crate::trace::count("admission pairs decoded", 1);

        let wire_scratch = budget.scratch();
        let bytes = load(ObjectKind::Body, &pair.body, &wire_scratch).map_err(|e| {
            e.with_limit_context(Some(root), Some(ObjectKind::Body), Some(pair.body.hash))
        })?;
        let annex_bytes = load(ObjectKind::Annex, &pair.annex, &wire_scratch).map_err(|e| {
            e.with_limit_context(Some(root), Some(ObjectKind::Annex), Some(pair.annex.hash))
        })?;
        self.verify_body_payload(
            root,
            idx,
            pair,
            bytes,
            Cow::Owned(annex_bytes),
            wire_scratch,
            recipe,
            budget,
            supports_tag,
            verify_core,
            seen_tags,
            first_engine_err,
            first_wf_err,
            entry_candidate,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn stream_packed_body(
        &mut self,
        root: ContentHash,
        idx: usize,
        pair: &BodyRef,
        pack: &hirsel_core_ir::normal::PackedClosure,
        pack_entry: usize,
        recipe: &Recipe,
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        verify_core: &VerifyCore<'_>,
        prepared: Option<PreparedEvidence<'_>>,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
        first_wf_err: &mut Option<AdmissionError>,
        entry_candidate: &mut Option<(usize, DecodedBody, Arc<Annex>)>,
    ) -> Result<BodySummary, AdmissionError> {
        let annex_bytes = pack.annex_bytes(pack_entry);
        if annex_bytes.len() as u64 != pair.annex.len {
            return Err(AdmissionError::Hash(pair.annex.hash));
        }
        check_hash(ObjectKind::Annex.hash(annex_bytes), pair.annex.hash)?;
        if let Some(summary) = self.installed_body(
            root,
            pair,
            recipe,
            budget,
            prepared,
            supports_tag,
            seen_tags,
            first_engine_err,
        )? {
            return Ok(summary);
        }
        let wire_scratch = budget.scratch();
        let body_bytes =
            packed::unpack_verified_body(root, pack, pack_entry, &pair.body, &wire_scratch)?;
        self.unpacked_bodies += 1;
        self.verify_body_payload(
            root,
            idx,
            pair,
            body_bytes,
            Cow::Borrowed(annex_bytes),
            wire_scratch,
            recipe,
            budget,
            supports_tag,
            verify_core,
            seen_tags,
            first_engine_err,
            first_wf_err,
            entry_candidate,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn verify_body_payload(
        &mut self,
        root: ContentHash,
        idx: usize,
        pair: &BodyRef,
        bytes: Vec<u8>,
        annex_bytes: Cow<'_, [u8]>,
        wire_scratch: Debit<'_>,
        recipe: &Recipe,
        budget: &Debit<'_>,
        supports_tag: &mut impl FnMut(EngineTag) -> bool,
        verify_core: &VerifyCore<'_>,
        seen_tags: &mut [u8; engine::ROW],
        first_engine_err: &mut Option<AdmissionError>,
        first_wf_err: &mut Option<AdmissionError>,
        entry_candidate: &mut Option<(usize, DecodedBody, Arc<Annex>)>,
    ) -> Result<BodySummary, AdmissionError> {
        let mut check_requirement =
            |req: engine::Requirement,
             identity: &Identity,
             seen_tags: &mut [u8; engine::ROW],
             first_engine_err: &mut Option<AdmissionError>| {
                check_requirement(
                    req,
                    identity,
                    recipe,
                    budget,
                    supports_tag,
                    seen_tags,
                    first_engine_err,
                )
            };

        let body_scratch = budget.scratch();
        let mut decoded = normal::decode(&bytes, &body_scratch).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Body),
                Some(pair.body.hash),
            )
        })?;

        let identity = decoded.identity(FuncId(0), budget).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Body),
                Some(pair.body.hash),
            )
        })?;
        let signature = decoded.signature(FuncId(0), budget).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Body),
                Some(pair.body.hash),
            )
        })?;
        let slots = SlotContract::read_all(&mut decoded, budget).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Body),
                Some(pair.body.hash),
            )
        })?;
        if !decoded.constant_slots.is_empty() {
            budget
                .allocation::<hirsel_core_ids::DefPath>(decoded.constant_slots.len())
                .map_err(|e| {
                    AdmissionError::from(e).with_limit_context(
                        Some(root),
                        Some(ObjectKind::Body),
                        Some(pair.body.hash),
                    )
                })?;
        }
        let constant_slots = decoded.constant_slots.clone();
        let annex = Annex::decode(&annex_bytes, &decoded.module, &body_scratch).map_err(|e| {
            AdmissionError::from(e).with_limit_context(
                Some(root),
                Some(ObjectKind::Annex),
                Some(pair.annex.hash),
            )
        })?;
        drop((bytes, annex_bytes, wire_scratch));

        let has_entry_params = annex.1.is_some();
        let normal::MemberAbi {
            identity,
            signature,
            slots,
            pack_export,
            has_pack_exports,
            function_count,
            has_error_desc,
            export_decl,
        } = normal::MemberAbi::from_decoded(&decoded, &annex, identity, signature, slots);
        let slots: Arc<[SlotContract]> = slots.into();

        let mut engine_row = [0u8; engine::ROW];
        let collect_row = self.requirements.is_some();
        engine::visit(&decoded.module, |req| {
            if collect_row {
                req.insert(&mut engine_row);
            }
            check_requirement(req, &identity, seen_tags, first_engine_err)
        })
        .map_err(|e| {
            e.with_limit_context(Some(root), Some(ObjectKind::Body), Some(pair.body.hash))
        })?;

        if let Some(rows) = &mut self.requirements {
            rows.push(engine_row);
        }
        if constant_slots.is_empty() {
            let wf_scratch = budget.scratch();
            match verify_core.check(pair, &decoded, None, &wf_scratch, self.deferred.as_mut()) {
                Ok(()) => {}
                Err(err @ AdmissionError::Limit(..)) => {
                    return Err(err.with_limit_context(
                        Some(root),
                        Some(ObjectKind::Body),
                        Some(pair.body.hash),
                    ));
                }
                Err(err) => {
                    first_wf_err.get_or_insert(err);
                }
            }
            drop(wf_scratch);
        }

        if has_entry_params && entry_candidate.is_none() {
            budget.absorb(body_scratch);
            let annex = Arc::new(annex);
            *entry_candidate = Some((idx, decoded, annex));
        } else {
            drop((decoded, annex, body_scratch));
        }

        let identity = Arc::new(identity);
        let constant_slots: Arc<[hirsel_core_ids::DefPath]> = constant_slots.into();
        let export_decl = export_decl.map(Arc::new);

        Ok(BodySummary {
            identity,
            signature,
            slots,
            constant_slots,
            pack_export,
            has_pack_exports,
            function_count,
            has_entry_params,
            has_error_desc,
            export_decl,
            values: Vec::new(),
            installed: None,
        })
    }

    /// The summary of a pair an installed library covers, replaying the
    /// member's recorded debits and engine requirements instead of decoding
    /// its body.
    #[allow(clippy::too_many_arguments)]
    fn installed_body(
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
        let Some(prepared) = prepared else {
            return Ok(None);
        };
        let ctx = |e: AdmissionError| {
            e.with_limit_context(Some(root), Some(ObjectKind::Body), Some(pair.body.hash))
        };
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
        self.installed_pairs += 1;
        crate::trace::count("admission installed pairs", 1);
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
pub(super) fn check_requirement(
    req: engine::Requirement,
    identity: &Identity,
    recipe: &Recipe,
    budget: &Debit<'_>,
    supports_tag: &mut impl FnMut(EngineTag) -> bool,
    seen_tags: &mut [u8; engine::ROW],
    first_engine_err: &mut Option<AdmissionError>,
) -> Result<(), AdmissionError> {
    budget.check()?;
    if let engine::Requirement::Tag(_) = req
        && !engine::insert_tag(seen_tags, req)
    {
        return Ok(());
    }
    if first_engine_err.is_none()
        && let Err(err) = req.check(identity, recipe, supports_tag)
    {
        *first_engine_err = Some(err);
    }
    Ok(())
}

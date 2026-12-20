//! Offline checks share one private admission session.
//! Neither proofs nor exact fallback verdicts can enter a submitter's cache.
use super::{Flavour, NativeStop, packed_place, require_target_installation, template_pack7};
use crate::packed_writer;
use hirsel_code_admission::AdmissionLimits;
use hirsel_code_admission::NativeSemantics;
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::{exchange::ControlConnection, exchange::send_release_until};
use hirsel_core_driver::{code_admission::AdmissionStore, code_admission::Verdicts};
use hirsel_core_ids::{CompilerIdentity, ContentHash};
use hirsel_core_ir::release_recipe::{Backend, Launch};
use hirsel_meter::trace;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

pub struct OfflinePreflight {
    identity: CompilerIdentity,
    exact: packed_writer::Session,
    passes: Verdicts,
    verdicts: std::collections::HashMap<ContentHash, Verdict>,
}

struct Verdict {
    launch: Launch,
    limits: AdmissionLimits,
    result: Result<bool, String>,
}

impl OfflinePreflight {
    pub fn new(identity: CompilerIdentity) -> Self {
        Self {
            identity,
            exact: Default::default(),
            passes: Verdicts::private_session(identity),
            verdicts: Default::default(),
        }
    }

    pub fn pack7(
        &mut self,
        store: &CodeStore,
        root: ContentHash,
        launch: &Launch,
        limits: &AdmissionLimits,
    ) -> Result<bool, String> {
        if let Some(verdict) = self.verdicts.get(&root)
            && verdict.limits == *limits
            && verdict.launch == *launch
        {
            return verdict.result.clone();
        }
        let tracing = trace::enabled();
        if tracing {
            trace::begin();
        }
        let result = self
            .check(store, root, launch, limits)
            .unwrap_or_else(|_| self.exact(store, root, launch, limits));
        if tracing {
            trace::finish();
        }
        self.verdicts.insert(
            root,
            Verdict {
                launch: launch.clone(),
                limits: *limits,
                result: result.clone(),
            },
        );
        result
    }

    fn exact(
        &mut self,
        store: &CodeStore,
        root: ContentHash,
        launch: &Launch,
        limits: &AdmissionLimits,
    ) -> Result<bool, String> {
        trace::count("exact template preflights", 1);
        template_pack7(self.identity, &mut self.exact, store, root, launch, limits)
    }

    fn check(
        &mut self,
        store: &CodeStore,
        root: ContentHash,
        launch: &Launch,
        limits: &AdmissionLimits,
    ) -> Result<Result<bool, String>, NativeStop> {
        if launch.target != hirsel_code::TARGET.triple() || launch.backend != Backend::Llvm {
            return Ok(self.exact(store, root, launch, limits));
        }
        let installed =
            require_target_installation("template audit", &launch.target, Flavour::PLAIN)
                .map_err(NativeStop::Entry)?;
        let timeout = Duration::from_millis(hirsel_config_schema::host_v1::DEFAULT_ADMISSION_MS);
        let until = Instant::now() + limits.timeout.map_or(timeout, |d| d.min(timeout));
        let control = packed_writer::offline_limits(root, limits, until)?;
        let staging = tempfile::tempdir()?;
        let receiver = AdmissionStore::open(staging.path(), control.object_bytes)?;
        let (mut client, server) = UnixStream::pair()?;
        let admitted = std::thread::scope(|scope| {
            let sender =
                scope.spawn(move || send_release_until(&mut client, store, root, limits, until));
            let received = receiver.admit_for_runtime(
                &mut ControlConnection::local(server),
                &control,
                until,
                &NativeSemantics,
                false,
                None,
                None,
                Some(root),
                None,
                &self.passes,
            );
            sender.join().unwrap()?;
            received
        })?;
        let (release, lease) = admitted.into_parts();
        if release.recipe().launch != *launch {
            return Ok(self.exact(store, root, launch, limits));
        }
        if !packed_place::is_packed_serving_release(&release).map_err(NativeStop::Entry)? {
            return Ok(Ok(false));
        }
        let toolchain = packed_place::packed_toolchain(self.identity, &launch.target, &installed)
            .map_err(NativeStop::Entry)?;
        let (request, frame) = packed_place::request_from_admitted(
            self.identity,
            toolchain,
            &release,
            &lease,
            &control,
        )?;
        match packed_place::assemble_packed_with_frame(&request, Some(&frame), true) {
            Ok(packed_place::PackedReply::Proved(reply_tc))
                if ContentHash::from(reply_tc) == toolchain =>
            {
                trace::count("offline PACK-7 proofs", 1);
                Ok(Ok(true))
            }
            Ok(packed_place::PackedReply::Unassembled(_, why)) => Err(NativeStop::Entry(why)),
            Ok(_) => Err(NativeStop::Entry(
                "unexpected offline packed-place reply".into(),
            )),
            Err(why) => Err(NativeStop::Entry(why)),
        }
    }
}

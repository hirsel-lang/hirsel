use super::*;
use hirsel_core_driver::native::recipe_build::ServingExecutor;

pub(super) fn recording_room(approvals: &Approvals) -> Result<(), Failure> {
    use crate::operator::ClassRoom;
    match (&approvals.room, approvals.recording) {
        (Some(ClassRoom::Pool(_) | ClassRoom::ScopedPool(_)), true) => {
            Err(Failure::Denied("recording requires room: Process".into()))
        }
        _ => Ok(()),
    }
}

pub(super) fn approved_executor(
    approvals: &Approvals,
    plan: ServingExecutor,
) -> Result<ServingExecutor, Failure> {
    use crate::operator::ClassRoom;
    let executor = if approvals.recording {
        ServingExecutor::Dedicated("recording")
    } else {
        plan
    };
    match (&approvals.room, executor) {
        (
            Some(ClassRoom::Pool(_) | ClassRoom::ScopedPool(_)),
            ServingExecutor::Dedicated(reason),
        ) => Err(Failure::Denied(format!("{reason} requires room: Process"))),
        (Some(ClassRoom::Process), ServingExecutor::Packed) => {
            Ok(ServingExecutor::Dedicated("approved Room"))
        }
        (_, allowed) => Ok(allowed),
    }
}

fn beside_publication<T: Send>(
    publish: impl FnOnce() -> Result<(), Failure> + Send,
    work: impl FnOnce() -> T,
) -> Result<T, Failure> {
    std::thread::scope(|scope| {
        let publishing = std::thread::Builder::new()
            .name("hirsel-publish".into())
            .spawn_scoped(scope, publish)
            .map_err(|e| Failure::Unassembled(format!("could not start publication: {e}")))?;
        let done = work();
        match publishing.join() {
            Ok(published) => published.map(|()| done),
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

fn cached_assembly<T>(
    publish: &Mutex<()>,
    lookup: impl FnOnce() -> io::Result<Option<T>>,
) -> io::Result<Option<(T, std::sync::MutexGuard<'_, ()>)>> {
    let guard = publish.lock().unwrap_or_else(|e| e.into_inner());
    let Some(record) = lookup()? else {
        return Ok(None);
    };
    Ok(Some((record, guard)))
}

#[cfg(test)]
#[path = "assembly_collection_law.rs"]
mod collection_law;

fn check_image_bytes(
    executor: ServingExecutor,
    actual: u64,
    allowed: u64,
    mut diagnostic: impl Write,
) -> Result<(), Failure> {
    if actual <= allowed {
        return Ok(());
    }
    let stage = match executor {
        ServingExecutor::Packed => "packed module",
        ServingExecutor::Dedicated(_) => "dedicated executable",
    };
    let _ = writeln!(
        diagnostic,
        "hirsel launcher: publication refused during {stage} assembly (ImageBytes, actual {actual} bytes, allowed {allowed} bytes by host.places.image_bytes)"
    );
    Err(Failure::ImageFull(allowed))
}

#[expect(
    clippy::too_many_arguments,
    reason = "post-link executable commit context"
)]
fn commit_assembled_executable<'a>(
    ad: &'a Admission,
    record: &AssemblyRecord,
    executable: &Path,
    deadline: Instant,
    sample: &impl Fn(&'static str, u64),
    inspect: impl FnOnce() -> Result<(Option<open_publish::Image>, Option<Vec<u8>>), Failure>,
    release_lease: impl FnOnce(),
    note: impl FnOnce(
        &AssemblyRecord,
        Option<open_publish::Image>,
        Option<Vec<u8>>,
    ) -> Result<Note, Failure>,
) -> Result<(Note, std::sync::MutexGuard<'a, ()>), Failure> {
    use super::super::objects::AssembledArtifact;

    let within_deadline = || {
        if Instant::now() >= deadline {
            return Err(Failure::Invalid(
                "the admission deadline passed during assembly".into(),
            ));
        }
        Ok(())
    };
    let unassembled = |e: &dyn std::fmt::Display| Failure::Unassembled(e.to_string());
    let staged_bytes = fs::metadata(executable).map_err(|e| unassembled(&e))?.len();
    sample("post-link", staged_bytes);
    sample("describe", staged_bytes);
    let (hub_image, description) = inspect()?;
    sample("publish-lock", staged_bytes);
    let guard = ad.publish.lock().unwrap_or_else(|e| e.into_inner());
    within_deadline()?;
    sample("put-assembly", staged_bytes);
    ad.records
        .put_assembly(record, AssembledArtifact::ExecutableFile(executable))
        .map_err(|e| unassembled(&e))?;
    within_deadline()?;
    release_lease();
    sample("note", staged_bytes);
    let result = note(record, hub_image, description)?;
    sample("assembled", staged_bytes);
    Ok((result, guard))
}

fn native_assembly_failure(error: NativeStop) -> Failure {
    match error {
        NativeStop::Pack7 { row, symbol, class } => Failure::Pack7 {
            row,
            symbol: symbol.to_owned(),
            class: class.to_owned(),
        },
        other => Failure::Unassembled(crate::toolchain::diagnostic(&other)),
    }
}

#[expect(clippy::too_many_arguments, reason = "assembly authority and deadline")]
pub(super) fn assemble<'a>(
    ad: &'a Admission,
    admitted: AdmittedRelease<'_, RuntimeRelease>,
    recording: bool,
    executor: hirsel_core_driver::native::recipe_build::ServingExecutor,
    source_store: Option<PathBuf>,
    hub: Option<open_publish::Hub<'_>>,
    deadline: Instant,
    recovery: Option<&super::super::recovery::Verified>,
    cancel: &AtomicBool,
    describe: bool,
    note: impl FnOnce(
        &AssemblyRecord,
        Option<open_publish::Image>,
        Option<Vec<u8>>,
    ) -> Result<Note, Failure>,
) -> Result<(Note, std::sync::MutexGuard<'a, ()>), Failure> {
    use super::super::objects::AssembledArtifact;
    use hirsel_core_driver::native::recipe_build::ServingExecutor;

    let memory = hirsel_core_driver::assembly_memory::Probe::enabled();
    let sample = |phase: &'static str, bytes: u64| {
        if let Some(probe) = &memory {
            probe.sample(phase, 0, bytes);
        }
    };

    if let Some(proof) = recovery
        && let Release::Retained(record) = &proof.release
    {
        if record.packed != (executor == ServingExecutor::Packed) {
            return Err(Failure::Denied(
                "the retained artifact disagrees with its verified serving executor".into(),
            ));
        }
        let guard = ad.publish.lock().unwrap();
        return Ok((note(record, None, None)?, guard));
    }

    let within_deadline = || {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failure::Invalid("assembly was cancelled".into()));
        }
        if Instant::now() >= deadline {
            return Err(Failure::Invalid(
                "the admission deadline passed during assembly".into(),
            ));
        }
        Ok(())
    };
    within_deadline()?;
    let unassembled = |e: &dyn std::fmt::Display| Failure::Unassembled(e.to_string());
    let check = |record: &AssemblyRecord| {
        recovery
            .map(|proof| {
                proof
                    .check(record)
                    .map_err(|e| Failure::Denied(e.to_string()))
            })
            .transpose()
    };
    let (verified, lease) = admitted.into_parts();
    let root = verified.root();
    let recipe_bytes = verified.recipe_bytes().len() as u64;
    let launch_target = verified.recipe().launch.target.clone();
    let launch_backend = verified.recipe().launch.backend;
    let launch_allowance = verified.recipe().launch.n_place;
    let flavour = hirsel_core_driver::installation::Flavour {
        record: recording,
        ..hirsel_core_driver::installation::Flavour::PLAIN
    };
    let staging = tempfile::tempdir_in(ad.state.join("assemble")).map_err(|e| unassembled(&e))?;
    let (installed, mut native) = crate::toolchain::assembly_options(
        ad.identity,
        "launcher assembly",
        &launch_target,
        launch_backend,
        recording,
        staging.path().join("image"),
    )
    .map_err(Failure::Unassembled)?;

    let wants_packed = executor == ServingExecutor::Packed;
    installed
        .check_registered_runtime(&launch_target, flavour)
        .map_err(|e| unassembled(&e))?;
    let publish = || -> Result<(), Failure> {
        within_deadline()?;
        lease
            .publish(&ad.code, verified.recipe_bytes())
            .map_err(|e| unassembled(&e))
    };
    let publish_locked = || {
        let _publishing = ad.publish.lock().unwrap_or_else(|e| e.into_inner());
        publish()
    };
    if wants_packed {
        use hirsel_core_driver::native::recipe_build::packed_build_key;
        let toolchain = verified
            .packed_toolchain(&native)
            .map_err(native_assembly_failure)?;
        let key = packed_build_key(root, toolchain).map_err(native_assembly_failure)?;
        let cached = cached_assembly(&ad.publish, || {
            ad.records
                .cached_packed(root, toolchain, ad.limits.object_bytes)
        })
        .map_err(|e| unassembled(&e))?;
        let (file, module, record, mut guard) =
            if let Some(((record, file, module), guard)) = cached {
                if record.recipe_len != recipe_bytes {
                    return Err(Failure::Unassembled("packed recipe length mismatch".into()));
                }
                publish()?;
                (file, module, record, Some(guard))
            } else {
                within_deadline()?;
                let built = beside_publication(publish_locked, || {
                    let writer = ad
                        .writer
                        .as_ref()
                        .ok_or_else(|| io::Error::other("no installed packed compiler"))?;
                    crate::packed_writer::build(
                        writer.connect_for_source(source_store.as_deref())?,
                        root,
                        &ad.limits,
                        deadline,
                        cancel,
                        |stream| {
                            crate::packed_writer::send_lease(
                                stream, &ad.code, &verified, &lease, &ad.limits, deadline,
                            )
                        },
                    )
                })?;
                within_deadline()?;
                let product = built.map_err(native_assembly_failure)?.ok_or_else(|| {
                    Failure::Denied("the release has no packed serving image".into())
                })?;
                if product.meta.recipe != root
                    || product.meta.toolchain != toolchain
                    || product.meta.key != key
                {
                    return Err(Failure::Unassembled(
                        "packed compiler product identity mismatch".into(),
                    ));
                }
                hirsel_meter::trace::count("packed compiler builds", u64::from(product.meta.built));
                hirsel_meter::trace::count("packed compiler hits", u64::from(!product.meta.built));
                hirsel_meter::trace::record_work(product.meta.work);
                let module = crate::checked_file::ReadBytes::open(&product.file, product.meta.len)
                    .map_err(|e| unassembled(&e))?;
                let record = AssemblyRecord::new_packed(
                    hirsel_core_ir::release_recipe::ObjectRef {
                        hash: root,
                        len: recipe_bytes,
                    },
                    toolchain,
                    ad.limits.decoded_bytes as u64,
                    &module.bytes,
                );
                if record.digest != product.meta.digest {
                    return Err(Failure::Unassembled("packed module digest mismatch".into()));
                }
                (product.file, module, record, None)
            };
        let len = module.bytes.len() as u64;
        sample("post-link", len);
        verified
            .validate_packed_module(&native, &module.bytes, &ad.limits)
            .map_err(native_assembly_failure)?;
        check(&record)?;
        let content_sha256 = (guard.is_none() || hub.is_some() || describe).then(|| {
            let mut hasher = hirsel_core_ids::sha256::Sha256Writer::default();
            let _ = hasher.write_all(&module.bytes);
            ContentHash(hasher.finish())
        });
        drop(module);
        if hub.is_some() || describe {
            ad.release_memory();
        }
        within_deadline()?;
        let mut inspect = |hub: Option<&open_publish::Hub<'_>>| {
            drop(guard.take());
            describe_template(
                verified
                    .describe_view(&lease, &record, &file)
                    .map_err(native_assembly_failure)?,
                root,
                record.digest,
                launch_allowance,
                &installed.libexec("pack_host"),
                staging.path(),
                cancel,
                deadline,
                ad.diagnostics_bytes as usize,
                hub,
                ad.limits.decoded_bytes as u64,
            )
        };
        sample("describe", len);
        let hub_image = hub
            .as_ref()
            .map(|hub| {
                check_image_bytes(executor, len, hub.image_bytes, io::stderr())?;
                Ok((len, recipe_bytes, inspect(Some(hub))?))
            })
            .transpose()?;
        let description = describe.then(|| inspect(None)).transpose()?;
        let publish_module = guard.is_none();
        sample("publish-lock", len);
        let guard = guard.unwrap_or_else(|| ad.publish.lock().unwrap_or_else(|e| e.into_inner()));
        within_deadline()?;
        if publish_module {
            sample("put-assembly", len);
            let sha256 = content_sha256.expect("sha256 computed for unpublished packed module");
            ad.records
                .put_assembly(&record, AssembledArtifact::PackedFile(&file, sha256, len))
                .map_err(|e| unassembled(&e))?;
        }
        within_deadline()?;
        drop(lease);
        sample("note", len);
        let result = note(&record, hub_image, description)?;
        sample("assembled", len);
        return Ok((result, guard));
    }

    if let Some(store) = source_store {
        native.cas = store;
    }
    let executable = (hub.is_some() || describe)
        .then(|| verified.describe_executable(&lease))
        .transpose()
        .map_err(native_assembly_failure)?;
    let inspect = |image: &Path, digest| {
        let Some(bind) = executable else {
            return Ok((None, None));
        };
        let len = image.metadata().map_err(|why| unassembled(&why))?.len();
        if let Some(hub) = &hub {
            check_image_bytes(executor, len, hub.image_bytes, io::stderr())?;
        }
        let answer = describe_template(
            bind(digest),
            root,
            digest,
            launch_allowance,
            &installed.libexec("pack_host"),
            staging.path(),
            cancel,
            deadline,
            ad.diagnostics_bytes as usize,
            hub.as_ref(),
            ad.limits.decoded_bytes as u64,
        )?;
        if hub.is_some() {
            Ok((Some((len, recipe_bytes, answer)), None))
        } else {
            Ok((None, Some(answer)))
        }
    };
    publish_locked()?;
    within_deadline()?;
    let audit = hirsel_core_driver::foreign_archive::late_load::selected(verified.recipe())
        .map_err(|e| unassembled(&e))?;
    if let Some((toolchain, link_closure)) = verified
        .dedicated_assembly_key(&native)
        .map_err(native_assembly_failure)?
        && let Some((record, guard)) = cached_assembly(&ad.publish, || {
            ad.records
                .find_cached(root, toolchain, link_closure, recording, false)
        })
        .map_err(|e| unassembled(&e))?
    {
        check(&record)?;
        if let Some(audit) = audit {
            audit
                .require_p3(ad.identity, record.link_closure)
                .map_err(|e| unassembled(&e))?;
        }
        within_deadline()?;
        let (hub_image, description) =
            inspect(&ad.records.image_path(record.digest), record.digest)?;
        return Ok((note(&record, hub_image, description)?, guard));
    }
    let library = if native.codegen.optimized() {
        installed
            .product(ad.identity, "std")
            .map_err(|e| unassembled(&e))?
            .map(|image| image.store_root())
    } else {
        None
    };
    let publication = Publication::from_runtime(verified, &lease, ad.limits.decoded_bytes as u64)
        .map_err(|e| unassembled(&e))?;
    within_deadline()?;
    let outcome = publication.assemble_image_or_cached(
        &native,
        Default::default(),
        library.as_deref(),
        |toolchain, link_closure| {
            cached_assembly(&ad.publish, || {
                ad.records
                    .find_cached(root, toolchain, link_closure, recording, false)
            })
            .map_err(NativeStop::from)
        },
    );
    within_deadline()?;
    match outcome.map_err(native_assembly_failure)? {
        Ok((record, guard)) => {
            check(&record)?;
            if let Some(audit) = audit {
                audit
                    .require_p3(ad.identity, record.link_closure)
                    .map_err(|e| unassembled(&e))?;
            }
            within_deadline()?;
            let (hub_image, description) =
                inspect(&ad.records.image_path(record.digest), record.digest)?;
            Ok((note(&record, hub_image, description)?, guard))
        }
        Err(product) => {
            let record = product
                .assembly
                .ok_or_else(|| Failure::Unassembled("assembly returned no record".into()))?;
            check(&record)?;
            if let Some(audit) = audit {
                audit
                    .require_p3(ad.identity, record.link_closure)
                    .map_err(|e| unassembled(&e))?;
            }
            commit_assembled_executable(
                ad,
                &record,
                &product.executable,
                deadline,
                &sample,
                || inspect(&product.executable, record.digest),
                || drop(lease),
                note,
            )
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "packed Describe inspection context"
)]
fn describe_template(
    mut view: hirsel_core_driver::native::recipe_build::DescribeView,
    root: ContentHash,
    digest: ContentHash,
    n_place: u64,
    pack_host: &Path,
    scratch: &Path,
    cancel: &AtomicBool,
    deadline: Instant,
    diagnostics_bytes: usize,
    hub: Option<&open_publish::Hub<'_>>,
    decoded_bytes: u64,
) -> Result<Vec<u8>, Failure> {
    let _phase = hirsel_meter::trace::span("admitted Describe");
    let deadline = hub.map_or(deadline, |hub| deadline.min(hub.deadline));
    let checkpoint = || {
        if cancel.load(Ordering::Relaxed)
            || hub.is_some_and(|hub| hub.cancel.load(Ordering::Relaxed))
        {
            Err(io::Error::other("describe was cancelled"))
        } else if Instant::now() >= deadline {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the admission deadline passed during Describe",
            ))
        } else {
            Ok(())
        }
    };
    let failed = |e: &dyn std::fmt::Display| Failure::Invalid(format!("template describe: {e}"));
    let mut command = crate::child_env::command(pack_host, crate::child_env::Kind::Inspection);
    command.current_dir(scratch);
    let inspection = crate::describe::Inspection::new(&mut command, root, digest, decoded_bytes)
        .map_err(|why| failed(&why))?;
    let left = deadline.saturating_duration_since(Instant::now());
    let limits = hub.map_or_else(
        || PublishLimits {
            cpu_seconds: left.as_secs().saturating_add(1),
            memory_bytes: crate::packed_writer::process_memory_limit()
                .map_or(hirsel_guard::DEFAULT_LIMIT, |limit| {
                    limit.min(hirsel_guard::DEFAULT_LIMIT)
                }),
            wall_ms: u64::try_from(left.as_millis())
                .unwrap_or(u64::MAX)
                .saturating_add(1),
        },
        |hub| hub.limits,
    );
    let overhead = if hub.is_some() { 76 } else { 112 };
    let answer_cap = n_place.min(super::super::session::MAX_FRAME as u64 - overhead) as usize;
    let (result, served) = inspection
        .run(&mut view, checkpoint, move |input| {
            bounded::run(
                &mut command,
                Some(input),
                PublishChild::Describe,
                limits,
                cancel,
                deadline,
                Some(answer_cap),
                diagnostics_bytes,
                "describe template",
            )
        })
        .map_err(|why| failed(&why))?;
    let got = result.ok_or_else(|| {
        if hub.is_some() {
            Failure::GateLost("describe was cancelled".into())
        } else {
            Failure::Invalid("describe was cancelled".into())
        }
    })??;
    if !got.status.success() || got.stdout.is_empty() {
        let why = String::from_utf8_lossy(&got.stderr);
        let mut detail = format!(
            "template describe ended with {}: {}",
            got.status,
            why.trim_end()
        );
        bounded::truncate_diagnostic(&mut detail, diagnostics_bytes);
        return Err(Failure::Invalid(detail));
    }
    served.map_err(|why| failed(&why))?;
    let description = hirsel_sdk::Describe::read(&got.stdout).map_err(|why| failed(&why))?;
    if description.digest != digest.0 || description.n_place != n_place {
        return Err(Failure::Invalid(
            "Describe names a different packed assembly or allowance".into(),
        ));
    }
    Ok(got.stdout)
}

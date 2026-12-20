use super::*;
use hirsel_code_admission::serving_executor::ServingExecutor;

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

#[derive(Default)]
struct Inspected {
    hub_image: Option<open_publish::Image>,
    description: Option<Vec<u8>>,
    preparation: Option<(ContentHash, ContentHash, Vec<[u8; 32]>)>,
}

impl Inspected {
    fn commit(
        self,
        ad: &Admission,
        record: &AssemblyRecord,
        note: impl FnOnce(
            &AssemblyRecord,
            Option<open_publish::Image>,
            Option<Vec<u8>>,
        ) -> Result<Note, Failure>,
    ) -> Result<Note, Failure> {
        if let Some((binding, result, members)) = self.preparation {
            ad.records
                .put_preparation(record.identity, binding, result, &members)
                .map_err(|why| Failure::Unassembled(why.to_string()))?;
        }
        note(record, self.hub_image, self.description)
    }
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
    inspect: impl FnOnce() -> Result<Inspected, Failure>,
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
    let inspected = inspect()?;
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
    let result = inspected.commit(ad, record, note)?;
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
    approvals: &Approvals,
    executor: hirsel_code_admission::serving_executor::ServingExecutor,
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
    use hirsel_code_admission::serving_executor::ServingExecutor;

    let recording = approvals.recording;
    let trace = std::env::var_os("HIRSEL_TRACE_ASSEMBLY_MEMORY").is_some_and(|s| s == "1");
    let sample = |phase: &'static str, bytes: u64| {
        if trace {
            let stats = crate::host::assembly_memory_stats();
            let pss = |key: &str| {
                stats
                    .lines()
                    .find_map(|s| s.strip_prefix(key))?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()?
                    .checked_mul(1024)
            };
            eprintln!(
                "hirsel-assembly-memory {}",
                serde_json::json!({"phase":phase,"pid":std::process::id(),"active_partitions":0,"decoded_body_bytes_retained":bytes,"pss_anon_bytes":pss("Pss_Anon:"),"pss_file_bytes":pss("Pss_File:"),"vm_data_bytes":hirsel_guard::data_used()})
            );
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
    let launch_allowance = verified.recipe().launch.n_place;
    let flavour = hirsel_pkg::installed::registration::Flavour {
        record: recording,
        ..hirsel_pkg::installed::registration::Flavour::PLAIN
    };
    let staging = tempfile::tempdir_in(ad.state.join("assemble")).map_err(|e| unassembled(&e))?;
    let installed =
        crate::toolchain::require_target_installation("launcher assembly", &launch_target, flavour)
            .map_err(Failure::Unassembled)?;

    let wants_packed = executor == ServingExecutor::Packed;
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
        use hirsel_code_admission::packed_build_key;
        let toolchain = crate::toolchain::packed_place::packed_toolchain(
            ad.identity,
            &launch_target,
            &installed,
        )
        .map_err(Failure::Unassembled)?;
        let key =
            packed_build_key(root, toolchain).map_err(|e| native_assembly_failure(e.into()))?;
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
                hirsel_code_admission::trace::count(
                    "packed compiler builds",
                    u64::from(product.meta.built),
                );
                hirsel_code_admission::trace::count(
                    "packed compiler hits",
                    u64::from(!product.meta.built),
                );
                hirsel_code_admission::trace::record_work(product.meta.work);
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
        crate::toolchain::packed_place::validate_packed_module(
            ad.identity,
            &launch_target,
            &verified,
            &module.bytes,
            &ad.limits,
        )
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
        sample("describe", len);
        let inspected = if hub.is_some() || describe {
            if let Some(hub) = &hub {
                check_image_bytes(executor, len, hub.image_bytes, io::stderr())?;
            }
            drop(guard.take());
            describe_template(
                Some(&file),
                verified.recipe(),
                ad,
                &record,
                approvals,
                &launch_target,
                len,
                launch_allowance,
                &installed.libexec("pack_host"),
                staging.path(),
                cancel,
                deadline,
                hub.as_ref(),
            )?
        } else {
            Inspected::default()
        };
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
        let result = inspected.commit(ad, &record, note)?;
        sample("assembled", len);
        return Ok((result, guard));
    }

    let (runtime_path, link_recipe, toolchain_inputs) =
        crate::toolchain::dedicated_toolchain(ad.identity, &installed, &launch_target, flavour)
            .map_err(Failure::Unassembled)?;
    let mut dedicated_options = crate::toolchain::packed_place::DedicatedOptions::development(
        launch_target.clone(),
        crate::toolchain::packed_place::Backend::Direct,
        recording,
        crate::toolchain::packed_place::OutputKind::Executable,
        toolchain_inputs,
    );
    dedicated_options.place_allowance = verified.serves_place().then_some(launch_allowance);
    let (toolchain, link_closure) =
        crate::toolchain::packed_place::dedicated_cache_key(&dedicated_options)
            .map_err(Failure::Unassembled)?;
    let inspect = |image: &Path, record: &AssemblyRecord| {
        if hub.is_none() && !describe {
            return Ok(Inspected::default());
        };
        let len = image.metadata().map_err(|why| unassembled(&why))?.len();
        if let Some(hub) = &hub {
            check_image_bytes(executor, len, hub.image_bytes, io::stderr())?;
        }
        describe_template(
            None,
            verified.recipe(),
            ad,
            record,
            approvals,
            &launch_target,
            len,
            launch_allowance,
            &installed.libexec("pack_host"),
            staging.path(),
            cancel,
            deadline,
            hub.as_ref(),
        )
    };
    publish_locked()?;
    within_deadline()?;
    let check_closure = |record: &AssemblyRecord| {
        super::super::runtime_release::late_load(
            verified.recipe(),
            Some((ad.identity.reviewed_x86_closure(), record.link_closure)),
        )
        .map_err(Failure::Unassembled)
    };
    if let Some((record, guard)) = cached_assembly(&ad.publish, || {
        ad.records
            .find_cached(root, toolchain, link_closure, recording, false)
    })
    .map_err(|e| unassembled(&e))?
    {
        check(&record)?;
        check_closure(&record)?;
        within_deadline()?;
        let inspected = inspect(&ad.records.image_path(record.digest), &record)?;
        return Ok((inspected.commit(ad, &record, note)?, guard));
    }
    let reply = crate::toolchain::packed_place::assemble_dedicated_from_admitted(
        &verified,
        &lease,
        &ad.limits,
        dedicated_options,
    )
    .map_err(Failure::Unassembled)?;
    within_deadline()?;
    let (staged_path, record) = match reply {
        crate::toolchain::packed_place::DedicatedReply::Unexecutable(why) => {
            return Err(Failure::Unassembled(why));
        }
        crate::toolchain::packed_place::DedicatedReply::Executable(assembled) => {
            if ContentHash::from(assembled.key.recipe_root) != root
                || ContentHash::from(assembled.key.toolchain_fingerprint) != toolchain
                || ContentHash::from(assembled.key.link_closure) != link_closure
            {
                return Err(Failure::Unassembled(
                    "dedicated compiler product identity mismatch".into(),
                ));
            }
            crate::toolchain::packed_place::stage_assembled_executable(
                staging.path(),
                recipe_bytes,
                ad.limits.decoded_bytes as u64,
                &assembled,
            )
            .map_err(|e| unassembled(&e))?
        }
        crate::toolchain::packed_place::DedicatedReply::LinkObject(assembled) => {
            if ContentHash::from(assembled.key.recipe_root) != root
                || ContentHash::from(assembled.key.toolchain_fingerprint) != toolchain
                || ContentHash::from(assembled.key.link_closure) != link_closure
            {
                return Err(Failure::Unassembled(
                    "dedicated compiler product identity mismatch".into(),
                ));
            }
            crate::toolchain::packed_place::link_assembled_object(
                staging.path(),
                recipe_bytes,
                ad.limits.decoded_bytes as u64,
                &assembled,
                &link_recipe,
                &runtime_path,
            )
            .map_err(native_assembly_failure)?
        }
    };
    within_deadline()?;
    check(&record)?;
    check_closure(&record)?;
    commit_assembled_executable(
        ad,
        &record,
        &staged_path,
        deadline,
        &sample,
        || inspect(&staged_path, &record),
        || drop(lease),
        note,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "packed Describe inspection context"
)]
fn describe_template(
    module: Option<&File>,
    recipe: &Recipe,
    ad: &Admission,
    record: &AssemblyRecord,
    approvals: &Approvals,
    target: &str,
    image_bytes: u64,
    n_place: u64,
    pack_host: &Path,
    scratch: &Path,
    cancel: &AtomicBool,
    deadline: Instant,
    hub: Option<&open_publish::Hub<'_>>,
) -> Result<Inspected, Failure> {
    let diagnostics_bytes = ad.diagnostics_bytes as usize;
    let decoded_bytes = ad.limits.decoded_bytes as u64;
    let root = record.recipe;
    let digest = record.digest;
    let _phase = hirsel_code_admission::trace::span("admitted Describe");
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
    checkpoint().map_err(|why| failed(&why))?;
    let binding =
        inspection_binding(ad, record, target, approvals, hub).map_err(|why| failed(&why))?;
    let prepared = ad
        .records
        .preparation(record.identity, binding, ad.limits.members)
        .map_err(|why| failed(&why))?;
    let entry = recipe
        .serve()
        .ok_or_else(|| failed(&"missing Serve entry"))?
        .identity
        .digest()
        .0;
    let expected = match prepared {
        Some((pin, members)) if members.first() == Some(&entry) => Some(pin),
        Some(_) => return Err(failed(&"prepared Describe entry mismatch")),
        None => None,
    };
    let mut command = crate::child_env::command(pack_host, crate::child_env::Kind::Inspection);
    let kind = if module.is_some() {
        "packed"
    } else {
        "dedicated"
    };
    command
        .current_dir(scratch)
        .arg("--describe-admitted")
        .arg(std::path::absolute(ad.state.join("code")).map_err(|why| failed(&why))?)
        .arg(root.to_string())
        .arg(record.recipe_len.to_string())
        .arg(decoded_bytes.to_string())
        .arg(format!("{kind}:{digest}"))
        .arg(n_place.to_string());
    let input = module
        .map(|file| {
            use std::io::Seek;
            let mut f = file.try_clone()?;
            f.rewind()?;
            Ok::<_, io::Error>(f)
        })
        .transpose()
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
    let result = bounded::run(
        &mut command,
        input,
        PublishChild::Describe,
        limits,
        cancel,
        deadline,
        Some(answer_cap),
        diagnostics_bytes,
        "describe template",
    );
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
    let description = crate::launcher::place_description::Describe::read(&got.stdout)
        .map_err(|why| failed(&why))?;
    if description.digest != digest.0
        || description.n_place != n_place
        || description.target != target
    {
        return Err(Failure::Invalid(
            "Describe names a different assembly, allowance or target".into(),
        ));
    }
    let result = ContentHash::of_parts("hirsel.describe-result.v1", [got.stdout.as_slice()]);
    if expected.is_some_and(|expected| expected != result) {
        return Err(Failure::Invalid("prepared Describe result mismatch".into()));
    }
    checkpoint().map_err(|why| failed(&why))?;
    let preparation = expected.is_none().then(|| (binding, result, vec![entry]));
    let (hub_image, description) = if hub.is_some() {
        (Some((image_bytes, record.recipe_len, got.stdout)), None)
    } else {
        (None, Some(got.stdout))
    };
    Ok(Inspected {
        hub_image,
        description,
        preparation,
    })
}

fn inspection_binding(
    ad: &Admission,
    record: &AssemblyRecord,
    target: &str,
    approvals: &Approvals,
    hub: Option<&open_publish::Hub<'_>>,
) -> io::Result<ContentHash> {
    use crate::launcher::session::{Wire, Writer};
    let mut inputs = Writer::default();
    inputs.u32(hirsel_core_ids::launch::DESCRIBE_VERSION);
    inputs.bytes(&record.identity.0);
    inputs.bytes(&ad.identity.0.0);
    inputs.bytes(&ad.identity.checker().0.0);
    inputs.option(&ad.identity.reviewed_x86_closure(), |w, hash| {
        w.bytes(&hash.0)
    });
    inputs.bytes(target.as_bytes());
    inputs.u64(ad.limits.decoded_bytes as u64);
    approvals.put(&mut inputs);
    inputs.option(&*ad.dev_approval.lock().unwrap(), |w, hash| {
        w.bytes(&hash.0)
    });
    inputs.bool(hub.is_some());
    if let Some(hub) = hub {
        inputs.u64(hub.image_bytes);
        hub.limits.put(&mut inputs);
        inputs.bytes(&hub.evidence.encode().map_err(io::Error::other)?);
    }
    Ok(ContentHash::of_parts(
        "hirsel.describe-inputs.v1",
        [inputs.0.as_slice()],
    ))
}

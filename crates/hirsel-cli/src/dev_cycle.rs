use super::{
    Error, ImageRef, Sources, Supervisor, compiler, control, fallback_sources, image_ref_json,
    notifications, packed::UNREPORTED, source_state, sources, stopped, web_assets,
};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    time::Instant,
};

pub(super) enum Cycle {
    Unchanged,
    Settled,
    Superseded,
}

/// The image a build cycle tries to serve. `release` stays unknown until the
/// candidate exists, and for a module image until that generation reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Attempt {
    pub(super) generation: u64,
    pub(super) release: Option<[u8; 32]>,
}

/// An edit activates only when the serving image is exactly the attempted
/// generation and release. A predecessor that reopens after a failed or
/// uncertain install, a restarted older image, or an unreported release all
/// leave the edit unactivated, whatever generation number serves.
pub(super) fn activated(attempt: Option<Attempt>, serving: Option<ImageRef>) -> bool {
    matches!(
        (attempt, serving),
        (Some(attempt), Some(serving))
            if attempt.generation == serving.number
                && attempt.release == Some(serving.identity)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum InitialRequest {
    Module,
    Program,
    Probe(hirsel_core_ids::ContentHash),
}

pub(super) fn plan_request(
    active_key: Option<hirsel_core_ids::ContentHash>,
    active_packed: Option<bool>,
    dedicated: Option<&'static str>,
) -> (InitialRequest, Option<&'static str>) {
    match (active_key, active_packed, dedicated) {
        (Some(key), Some(false), None) => (InitialRequest::Probe(key), None),
        (_, active_packed, Some(why)) => {
            let announce = (active_packed != Some(false)).then_some(why);
            (InitialRequest::Program, announce)
        }
        _ => (InitialRequest::Module, None),
    }
}

pub(super) fn watch(
    dev: &mut Supervisor<'_>,
    discovery: Result<Sources, Error>,
) -> Result<(), Error> {
    use control::{Cause, Outcome};
    use hirsel_meter::trace;
    let tracing = trace::enabled();
    let fallback = fallback_sources(&dev.options.server);
    let mut inputs = discovery.map_err(|error| error.to_string());
    let mut files = inputs
        .as_ref()
        .map_or_else(|_| fallback.clone(), |s| s.files.clone());
    let sdk_dirs: Vec<PathBuf> = dev
        .options
        .sdk
        .iter()
        .map(|output| output.path().to_path_buf())
        .collect();
    let no_reload = dev.options.no_reload;
    let mut web_files = if no_reload {
        Vec::new()
    } else {
        web_assets(&dev.options.server, &sdk_dirs)
    };
    let mut seen_web = if no_reload {
        BTreeMap::new()
    } else {
        web_state(&web_files)
    };
    let watches = |files: &[PathBuf], web: &[PathBuf], missing| {
        notifications::Watch::open(files.iter().chain(web).chain(&fallback), missing)
    };
    let mut watcher = (!no_reload)
        .then(|| watches(&files, &web_files, inputs.is_err()))
        .transpose()?;
    let mut seen = source_state(&files);
    let mut build = true;
    let mut event = notifications::Wake::Timeout;
    let timing = dev.options.timing;
    let mut rescan = Instant::now() + timing.rescan;
    while !stopped() {
        dev.reap()?;
        dev.run_job();
        dev.prune_superseded();
        if build {
            build = false;
            dev.attempt = None;
            dev.cycle_started = Some(Instant::now());
            if tracing {
                trace::begin();
            }
            let edit = {
                let _phase = trace::span("capture");
                match &inputs {
                    Ok(_) => control::edit_state(&files, &seen),
                    Err(_) => control::edit(&fallback),
                }
            };
            let predecessor = dev.active.as_ref().map(|active| active.image.reference);
            let attempt = dev.control.begin(edit)?;
            if dev.options.json {
                let kind = if attempt == 1 {
                    hirsel_envelope::StreamKind::Snapshot
                } else {
                    hirsel_envelope::StreamKind::Event
                };
                control::record(
                    Some(&dev.options.name),
                    kind,
                    Some(attempt),
                    dev.control.snapshot(),
                )?;
            } else {
                dev.announce_build(attempt == 1);
            }
            let result = match &inputs {
                Ok(found) => dev.build(found, &|| !no_reload && source_state(&files) != seen),
                Err(error) => {
                    dev.broken("discovery failed", error);
                    Ok(Cycle::Settled)
                }
            };
            let serving = dev.active.as_ref().map(|active| active.image.reference);
            let advanced = result.is_ok() && activated(dev.attempt, serving);
            let superseded = predecessor.filter(|_| advanced).map(image_ref_json);
            let outcome = if stopped() {
                Outcome::Interrupted
            } else if matches!(result, Ok(Cycle::Superseded)) {
                seen = source_state(&files);
                build = true;
                Outcome::Superseded
            } else if matches!(result, Ok(Cycle::Unchanged)) {
                eprintln!("hirsel dev: unchanged");
                Outcome::Unchanged
            } else if advanced {
                Outcome::Activated
            } else {
                dev.control.failed(Cause::Failure {
                    summary: "edit did not activate",
                });
                Outcome::Failed
            };
            if dev.options.workspace && !dev.options.json {
                eprintln!("hirsel dev {}: {outcome:?}", dev.options.name);
            }
            if !dev.options.json
                && !no_reload
                && attempt == 1
                && outcome == Outcome::Failed
                && result.is_ok()
            {
                eprintln!(
                    "hirsel dev {}: watching for changes. Save a fix to try again.",
                    dev.options.name
                );
            }
            let (receipt, refusal) = dev.control.finish(outcome, superseded);
            if tracing {
                trace::finish();
            }
            if dev.options.json {
                control::record(
                    Some(&dev.options.name),
                    hirsel_envelope::StreamKind::Event,
                    Some(attempt),
                    receipt,
                )?;
                if let Some(refusal) = refusal {
                    control::record(
                        Some(&dev.options.name),
                        hirsel_envelope::StreamKind::Refusal,
                        Some(attempt),
                        serde_json::to_value(refusal)?,
                    )?;
                }
            }
            dev.prune_superseded();
            result?;
            if build {
                continue;
            }
            if !no_reload {
                let next_web = web_assets(&dev.options.server, &sdk_dirs);
                if next_web != web_files {
                    web_files = next_web;
                    watcher = Some(watches(&files, &web_files, inputs.is_err())?);
                }
                seen_web = web_state(&web_files);
            }
            dev.finish_build_cycle();
        }
        if no_reload {
            std::thread::sleep(timing.poll);
            continue;
        }
        let now = Instant::now();
        let periodic = now >= rescan;
        if periodic || event != notifications::Wake::Timeout {
            let mut changed = false;
            if periodic || event == notifications::Wake::Reconcile || inputs.is_err() {
                let found = sources(&dev.options.server).map_err(|e| e.to_string());
                changed = found != inputs;
                if changed || event == notifications::Wake::Reconcile {
                    if let Ok(found) = &found {
                        files.clone_from(&found.files);
                    }
                    web_files = web_assets(&dev.options.server, &sdk_dirs);
                    // Keep existing watches through a discovery failure. Register
                    // replacements before observing metadata for the next receipt.
                    watcher = Some(watches(&files, &web_files, found.is_err())?);
                }
                inputs = found;
                rescan = now + timing.rescan;
            }
            let current = source_state(&files);
            event = notifications::Wake::Timeout;
            if changed || current != seen {
                seen = current;
                build = true;
                continue;
            }
        }
        if check_web_changes(dev, &sdk_dirs, &mut web_files, &mut seen_web) {
            watcher = Some(watches(&files, &web_files, inputs.is_err())?);
        }
        let wake = rescan.min(now + timing.poll);
        event = watcher
            .as_mut()
            .expect("watcher active when reload is enabled")
            .wait(wake.saturating_duration_since(Instant::now()))?;
    }
    Ok(())
}

fn web_state(paths: &[PathBuf]) -> BTreeMap<PathBuf, super::directory::SourceStamp> {
    paths.iter().cloned().zip(source_state(paths)).collect()
}

fn check_web_changes(
    dev: &Supervisor<'_>,
    sdk_dirs: &[PathBuf],
    web_files: &mut Vec<PathBuf>,
    seen_web: &mut BTreeMap<PathBuf, super::directory::SourceStamp>,
) -> bool {
    let next_files = web_assets(&dev.options.server, sdk_dirs);
    let list_changed = next_files != *web_files;
    let next_state = web_state(&next_files);
    if next_state == *seen_web {
        if list_changed {
            *web_files = next_files;
        }
        return list_changed;
    }
    let mut changed_paths = Vec::new();
    for (path, stamp) in &next_state {
        if seen_web.get(path) != Some(stamp) {
            changed_paths.push(path.clone());
        }
    }
    for path in seen_web.keys() {
        if !next_state.contains_key(path) {
            changed_paths.push(path.clone());
        }
    }
    *web_files = next_files;
    *seen_web = next_state;
    if changed_paths.is_empty() || dev.active.is_none() {
        return list_changed;
    }
    let all_css = changed_paths.iter().all(|path| {
        path.extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("css"))
    });
    if all_css {
        let web_root = dev.options.server.join("web");
        let dist_root = web_root.join("dist");
        let rel: Vec<String> = changed_paths
            .iter()
            .map(|path| web_url_path(path, &dist_root, &web_root))
            .collect();
        dev.channel.emit_css(&rel);
    } else {
        let generation = dev.active.as_ref().map(|a| a.image.reference.number);
        dev.channel.emit_reload("asset", generation);
    }
    list_changed
}

fn web_url_path(path: &Path, dist_root: &Path, web_root: &Path) -> String {
    let rel = path
        .strip_prefix(dist_root)
        .or_else(|_| path.strip_prefix(web_root))
        .unwrap_or(path);
    format!("/{}", rel.to_string_lossy().replace('\\', "/"))
}

impl Supervisor<'_> {
    fn attempt(&mut self, generation: u64, release: [u8; 32]) {
        let release = (release != UNREPORTED).then_some(release);
        self.attempt = Some(Attempt {
            generation,
            release,
        });
        self.control.generation(generation);
        if let Some(release) = release {
            self.control.release(release);
        }
    }

    /// Learns the attempted module release from its own generation's report.
    pub(super) fn reported(&mut self, serving: ImageRef) {
        if let Some(attempt) = &mut self.attempt
            && attempt.generation == serving.number
            && attempt.release.is_none()
            && serving.identity != UNREPORTED
        {
            attempt.release = Some(serving.identity);
            self.control.release(serving.identity);
        }
    }

    fn build(&mut self, inputs: &Sources, changed: &dyn Fn() -> bool) -> Result<Cycle, Error> {
        use compiler::{RequestKind, ResultKind};
        if let Err(error) = self.directory.verify(&inputs.protected) {
            self.broken("store refused", error);
            return Ok(Cycle::Settled);
        }
        if let Some(pending) = self.locator.pending {
            self.attempt(pending.new.number, pending.new.identity);
            self.recover(pending, None)?;
            // A recovered generation may predate this edit, so it never answers
            // for it: once recovery settles, the edit gets its own attempt.
            if self.locator.pending.is_some() || stopped() {
                return Ok(Cycle::Settled);
            }
        }
        let root_limit = self
            .options
            .build_root
            .or(inputs.root_limit)
            .unwrap_or(crate::launch_settings::DEV_PLACE_ROOT);
        if let Some(bytes) = self.options.release_memory
            && root_limit > bytes
        {
            self.broken(
                "admission refused",
                format!(
                    "build.root_limit requests {root_limit} bytes, app.limits allows {bytes} bytes"
                ),
            );
            return Ok(Cycle::Settled);
        }
        let generation = self.directory.allocate()?;
        let number = generation.number();
        let path = generation.path().to_path_buf();
        self.attempt(number, UNREPORTED);
        let args = self.options.module_args(self.directory, &path, inputs)?;
        let program_args = self.options.build_args(self.directory, &path, inputs)?;
        self.executable_args =
            self.options
                .build_args(self.directory, &self.directory.executable(number), inputs)?;
        let active = self
            .active
            .as_ref()
            .and_then(|active| active.image.reference.build);
        let active_packed = self.active.as_ref().map(|s| s.image.packed.is_some());
        let (initial, announce) =
            plan_request(active, active_packed, self.options.dedicated_reason(inputs));
        if let Some(why) = announce {
            eprintln!("hirsel dev: the Place serves in its own process: {why}");
        }
        let resume = if self.active.is_none()
            && !self.announced
            && self.restart.is_none()
            && initial == InitialRequest::Module
            && !inputs.has_driver
        {
            self.locator.resume(root_limit)
        } else {
            None
        };
        let pins = self.check_pins()?;
        let mut answer = match initial {
            InitialRequest::Probe(key) => self.compile(&program_args, RequestKind::Probe(key)),
            InitialRequest::Program => self.compile(&program_args, RequestKind::Build(active)),
            InitialRequest::Module => {
                let key = active.or_else(|| resume.and_then(|(image, _)| image.build));
                self.compile(&args, RequestKind::Build(key))
            }
        };
        if stopped() {
            return Ok(Cycle::Settled);
        }
        if let Some(pins) = pins {
            if matches!(
                answer,
                Ok((ResultKind::Built(_) | ResultKind::Unchanged, _))
            ) && let Err(error) = pins.recv()?
            {
                self.broken("class admission refused", error);
                return Ok(Cycle::Settled);
            }
        } else {
            self.reap()?;
        }
        if matches!(answer, Ok((ResultKind::Changed, _)))
            || matches!(answer, Ok((ResultKind::Unchanged, _))) && self.active.is_none()
        {
            if changed() {
                return Ok(Cycle::Superseded);
            }
            if let Some((reference, digest)) = resume
                && matches!(answer, Ok((ResultKind::Unchanged, _)))
                && let Ok(bound) = crate::launcher::Image::dev_retained_module(
                    self.options.compiler,
                    self.directory.code(),
                    self.directory.image(reference.number),
                    digest,
                )
            {
                if stopped() || changed() {
                    return Ok(Cycle::Superseded);
                }
                let mut image = super::Image::packed(reference, bound);
                match self.open(&mut image, None, None) {
                    Ok(super::Open::Ready(child, proof)) => {
                        self.attempt(reference.number, reference.identity);
                        self.serve(image, child, proof, None)?;
                        return Ok(Cycle::Unchanged);
                    }
                    Ok(super::Open::Refused(super::HostReply::Refused(reason)))
                        if reason == "Held" =>
                    {
                        return Err(super::HeldStore.into());
                    }
                    _ => {}
                }
                if stopped() || changed() {
                    return Ok(Cycle::Superseded);
                }
            }
            // An executable probe miss reselects the serving mode. An image
            // that exited during capture can no longer answer Unchanged.
            let retry = match self.options.dedicated_reason(inputs) {
                Some(_) => &program_args,
                None => &args,
            };
            answer = self.compile(retry, RequestKind::Build(None));
            if stopped() {
                return Ok(Cycle::Settled);
            }
        }
        if answer.is_ok() && changed() {
            return Ok(Cycle::Superseded);
        }
        match answer {
            Ok((ResultKind::Built(build), admission)) => {
                use hirsel_meter::trace;
                let image = {
                    let _phase = trace::span("assemble/admit");
                    self.candidate(
                        number,
                        &path,
                        &program_args,
                        root_limit,
                        (build, admission),
                        self.options.exec_args(inputs),
                    )
                };
                if stopped() {
                    return Ok(Cycle::Settled);
                }
                if let Ok(candidate) = &image {
                    self.attempt(number, candidate.reference.identity);
                }
                match image {
                    Ok(_) if changed() => Ok(Cycle::Superseded),
                    Ok(candidate) => {
                        let _phase = trace::span("activate");
                        Ok(if self.activate(candidate, generation)? {
                            Cycle::Unchanged
                        } else {
                            Cycle::Settled
                        })
                    }
                    Err(error) => {
                        self.broken("identity refusal", error);
                        Ok(Cycle::Settled)
                    }
                }
            }
            Ok((ResultKind::Changed | ResultKind::Evaluated(_), _)) => {
                self.broken(
                    "build failed",
                    "the program built as neither module nor executable",
                );
                Ok(Cycle::Settled)
            }
            Ok((ResultKind::Unchanged, _)) => {
                self.channel.clear_error();
                self.publish_sdk()?;
                Ok(Cycle::Unchanged)
            }
            Ok((ResultKind::Failed(diagnostic), _)) => {
                if let Some(diagnostic) = diagnostic {
                    self.compiler_refused(diagnostic);
                } else {
                    self.channel.emit_error(
                        None,
                        "the compiler refused the package",
                        None,
                        None,
                        None,
                    );
                }
                self.broken("build failed", "the compiler refused the package");
                Ok(Cycle::Settled)
            }
            Err(error) => {
                self.broken("build failed", error);
                Ok(Cycle::Settled)
            }
        }
    }
}

#[cfg(test)]
#[path = "dev_cycle_tests.rs"]
mod tests;

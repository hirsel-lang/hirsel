use super::*;
use crate::launcher::pack_host::class_install::{REPLY_MAX, Request};
use hirsel_core_ids::ContentHash;
use layout::PackedInstall;

#[cfg_attr(
    test,
    expect(clippy::too_many_arguments, reason = "resources for a launcher child")
)]
pub(super) fn spawn(
    poll: &Readiness,
    cgroup_root: Option<&Path>,
    store_path: &Path,
    launch: &Launch,
    image: &Image,
    packed: &super::super::PackedRelease,
    pack_host: Option<&Path>,
    #[cfg(test)] stderr: Option<&File>,
) -> io::Result<(StartOutcome, PreparedChild)> {
    // The catalog already created this child's directory. Pin it and the
    // approved module before the helper receives any authority.
    use rustix::fs::{Mode as FileMode, OFlags, open};
    let store = open(
        store_path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        FileMode::empty(),
    )?;
    let module: OwnedFd = File::open(&packed.module)?.into();
    let program = match pack_host {
        Some(path) => path.to_path_buf(),
        None => crate::operator_cli::installed("pack_host")
            .map_err(|why| io::Error::other(format!("pack host helper: {why}")))?,
    };
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        command.env_remove(name);
    }
    command.arg("--class-install");
    let want_seed = image.services.places.is_some();
    let request = Request {
        parent: std::process::id(),
        launch: launch.clone(),
        code: std::path::absolute(&packed.code)?,
        root: packed.root,
        digest: ContentHash(image.digest),
        n_place: image.n_place,
        seed: want_seed,
    };
    let mut input = tempfile::tempfile()?;
    input.write_all(&request.encode())?;
    input.rewind()?;
    let output = tempfile::tempfile()?;
    let null = File::options().read(true).write(true).open("/dev/null")?;
    #[cfg(test)]
    let stderr = stderr.unwrap_or(&null);
    #[cfg(not(test))]
    let stderr = &null;
    let mut slots = vec![
        (input.into(), PackedInstall::Request),
        (module, PackedInstall::Module),
        (store, PackedInstall::Store),
        (
            above_launch_slots(output.as_raw_fd())?,
            PackedInstall::Answer,
        ),
        (above_launch_slots(null.as_raw_fd())?, PackedInstall::Stdin),
        (above_launch_slots(null.as_raw_fd())?, PackedInstall::Stdout),
        (
            above_launch_slots(stderr.as_raw_fd())?,
            PackedInstall::Stderr,
        ),
    ];
    let places = if want_seed {
        let (ours, theirs) = UnixStream::pair()?;
        slots.push((theirs.into(), PackedInstall::Seed));
        // No Places parameter can be exercised over this stream.
        Some(super::super::supervision::PlacesStream::new(
            Conn::new(poll, ours)?,
            Vec::new(),
        ))
    } else {
        None
    };
    let prepared = prepare(&command, FdTable::program(slots)?)?;
    let group = cgroup_root
        .map(|root| cgroup::Group::create(root, &launch.child()))
        .transpose()?;
    let outcome = (|| {
        let directory = group.as_ref().map(cgroup::Group::directory).transpose()?;
        platform::begin(&prepared, store_path, directory.as_ref(), false)
    })();
    match outcome {
        Ok(outcome) => Ok((
            outcome,
            PreparedChild {
                secret_delivery: None,
                reattach_front: false,
                opening: None,
                endpoint: None,
                front: None,
                answer: Some((output, REPLY_MAX as u64)),
                install_target: Some(0),
                triggers: None,
                cgroup: group,
                places,
                telemetry: None,
            },
        )),
        Err(error) => {
            if let Some(group) = group {
                cleanup_cgroup(group)?;
            }
            Err(error)
        }
    }
}

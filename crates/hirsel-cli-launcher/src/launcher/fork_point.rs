use super::super::{
    local_opener::{Broker, Lease},
    seat::Credentials,
    secret_rights::SecretDelivery,
    session::{Child, ForkPointRequest, Seat, Writer},
    spawn::layout::ForkReader,
};
use super::*;
use hirsel_core_driver::code_store::{CodeStore, ObjectKind};
use hirsel_core_ids::{ContentHash, hex};
use sha2::{Digest, Sha256};

pub(super) struct Reading {
    _grant: Lease,
    pub(super) delivery: Option<SecretDelivery>,
    pub(super) digest: [u8; 32],
}

fn closure(state: &Path, image: &[u8]) -> io::Result<Vec<String>> {
    let identity = ContentHash(
        image
            .try_into()
            .map_err(|_| malformed("fork source assembly"))?,
    );
    let record =
        super::super::objects::Records::read_only(&state.join("objects"))?.assembly(identity)?;
    let recipe = record.read_recipe(&CodeStore::new(state.join("code")))?;
    let mut keys = vec![format!("recipe/{}", hex::encode(&record.recipe.0))];
    for (kind, member) in super::super::code_job::members(&recipe) {
        let name = match kind {
            ObjectKind::Body => "body",
            ObjectKind::Group => "group",
            ObjectKind::Annex => "annex",
            ObjectKind::Value => "value",
            ObjectKind::ForeignArchive => "archive",
            ObjectKind::Recipe => "recipe",
        };
        keys.push(format!("{name}/{}", hex::encode(&member.hash.0)));
    }
    Ok(keys)
}

impl<I: super::super::Images> super::super::Launcher<I> {
    pub(in crate::launcher) fn drain_fork_reader(
        &mut self,
        source: Child,
        target: Group,
        attempt: Attempt,
        generation: u64,
    ) {
        if generation != 0
            && matches!(source.role, super::super::session::Role::Serving(_))
            && source.group.name != target.name
            && class_tag(&source.group).is_ok_and(|tag| class_tag(&target).ok() == Some(tag))
            && birth_attempt(&target) == attempt.bytes()
            && self.forks.running.is_none()
            && let Ok((_forks, _lease)) = worker_lease(&self.forks.state)
        {
            self.emit(Event::ForkReaped(source, target, attempt, generation));
        }
    }

    pub(in crate::launcher) fn read_fork_point(&mut self, job: ForkPointRequest) {
        if self.supervisor.serves_fork_source(&job.source, job.place)
            && job.source.group.name != job.target.name
            && class_tag(&job.source.group)
                .is_ok_and(|tag| class_tag(&job.target).ok() == Some(tag))
            && job.generation != 0
            && birth_attempt(&job.target) == job.attempt.bytes()
            && job.selection.starts_with(&job.attempt.bytes())
            && job.selection.get(16..24) == Some(job.target.incarnation.to_le_bytes().as_slice())
            && self.forks.running.is_none()
            && let Some(Credentials::Local {
                root,
                broker: Some(broker),
                ..
            }) = &self.supervisor.bucket
            && self
                .forks
                .start_reader(&self.poll, root, broker, &job)
                .is_ok()
        {
            return;
        }
        self.emit(Event::ForkPointRead(
            job.attempt,
            job.generation,
            Vec::new(),
        ));
    }
}

impl DirectoryForks {
    fn start_reader(
        &mut self,
        poll: &Readiness,
        root: &Seat,
        broker: &Broker,
        job: &ForkPointRequest,
    ) -> io::Result<()> {
        let custody = crate::operator_cli::store_custody::read_custody_record(&self.state)?;
        if custody.tenant != job.tenant {
            return Err(malformed("fork source custody tenant"));
        }
        let signer =
            hex::decode(&custody.signer).ok_or_else(|| malformed("fork checkpoint signer"))?;
        let keys = closure(&self.state, &job.image)?;
        let (_, lease) = worker_lease(&self.state)?;
        let (material, grant) = broker.source(root, job.place, &job.attempt.bytes(), &keys)?;
        let program = crate::operator_cli::installed("read_fork_point")
            .map_err(|e| io::Error::other(e.to_string()))?;
        let mut services = hirsel_launch::services(&program)?;
        let prefix = format!("{}place/{}/", root.prefix, job.place);
        let rights = super::super::seat::seat_records(
            [&root.endpoint, &root.region, &root.bucket, &prefix],
            "local_fork_reader",
            material,
            &mut services.resolver,
        )?;
        let mut command = super::super::seat_erasure::command(&program, &services)?;
        let mut header = Writer::default();
        for field in [
            signer.as_slice(),
            custody.deployment.as_bytes(),
            job.tenant.as_bytes(),
            format!("{}code/", root.prefix).as_bytes(),
        ] {
            header.bytes(field)
        }
        let mut input = tempfile::tempfile()?;
        input.write_all(&header.0)?;
        input.write_all(&job.selection)?;
        input.rewind()?;
        let out = tempfile::tempfile()?;
        let null = File::options().write(true).open("/dev/null")?;
        let mut slots = vec![
            (above_launch_slots(input.as_raw_fd())?, ForkReader::Stdin),
            (above_launch_slots(out.as_raw_fd())?, ForkReader::Stdout),
            (above_launch_slots(null.as_raw_fd())?, ForkReader::Stderr),
            (above_launch_slots(lease.as_raw_fd())?, ForkReader::Lease),
        ];
        if services.resolver.needed() {
            let channel = services.resolver.start(&mut command, None)?;
            slots.push((
                above_launch_slots(channel.as_raw_fd())?,
                ForkReader::Resolver,
            ));
        }
        let mut delivery =
            SecretDelivery::prepare(poll, &mut command, &mut slots, ForkReader::Secrets, &rights)?;
        delivery.watch.set(super::super::ready::WRITE)?;
        let child = spawn::start(&command, &self.state, slots, None, false)?;
        let exit = match poll.watch_exit(&child) {
            Ok(exit) => exit,
            Err(e) => {
                let _ = child.signal(libc::SIGKILL);
                let _ = wait_pid(child.pid());
                return Err(e);
            }
        };
        self.running = Some(Running {
            target: None,
            _lease: lease,
            child,
            exit,
            out,
            attempt: job.attempt,
            generation: job.generation,
            reading: Some(Reading {
                _grant: grant,
                delivery: Some(delivery),
                digest: Sha256::digest(&job.selection).into(),
            }),
        });
        Ok(())
    }
}

use super::super::{
    local_opener::{Broker, Lease},
    seat::Credentials,
    secret_rights::SecretDelivery,
    session::{BucketFounderRequest, Child, ForkPointRequest, Seat, Writer},
    spawn::layout::{BucketFounder, ForkReader},
};
use super::*;
use hirsel_core_driver::code_store::{CodeStore, ObjectKind};
use hirsel_core_ids::{ContentHash, hex};
use sha2::{Digest, Sha256};

pub(super) struct Reading {
    _grant: Lease,
    pub(super) delivery: Option<SecretDelivery>,
    pub(super) digest: [u8; 32],
    // A founder answers for this Place: 0 for the plan on the parent.
    pub(super) founding: Option<u64>,
}

// A host whose Bucket credential is not an enforcing per-key broker never hands a
// fork its shared credential: the dispatch digest alone is a terminal Unsupported.
// An empty answer (busy, not served here, a failed start) is retried.
fn unbrokered(dispatch: &[u8]) -> Vec<u8> {
    Sha256::digest(dispatch).to_vec()
}

// The first 24 bytes of runner.BucketFounderJob are the attempt and the job generation.
fn names_job(job: &[u8], attempt: &Attempt, target: &Group) -> bool {
    job.starts_with(&attempt.bytes())
        && job.get(16..24) == Some(target.incarnation.to_le_bytes().as_slice())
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
            && let Ok((forks, _lease)) = worker_lease(&self.forks.state)
            && remove_founder_scratch(&forks, &attempt).is_ok()
        {
            self.emit(Event::ForkReaped(source, target, attempt, generation));
        }
    }

    pub(in crate::launcher) fn found_bucket_fork(&mut self, job: BucketFounderRequest) {
        let scoped = matches!(job.source.role, super::super::session::Role::Serving(_))
            && job.source.group.name != job.target.name
            && class_tag(&job.source.group)
                .is_ok_and(|tag| class_tag(&job.target).ok() == Some(tag))
            && job.generation != 0
            && job.parent != 0
            && birth_attempt(&job.target) == job.attempt.bytes()
            && names_job(&job.job, &job.attempt, &job.target)
            && if job.place == 0 {
                job.keys.is_empty() && self.supervisor.serves_fork_source(&job.source, job.parent)
            } else {
                job.place != job.parent && !job.keys.is_empty()
            };
        let answer = match &self.supervisor.bucket {
            Some(Credentials::Local {
                root,
                broker: Some(broker),
                ..
            }) => {
                if scoped && self.forks.foreign_custody(&job.tenant) {
                    unbrokered(&job.job)
                } else if scoped
                    && self.forks.running.is_none()
                    && self
                        .forks
                        .start_founder(&self.poll, root, broker, &job)
                        .is_ok()
                {
                    return;
                } else {
                    Vec::new()
                }
            }
            _ if scoped => unbrokered(&job.job),
            _ => Vec::new(),
        };
        self.emit(Event::BucketForkFounded(
            job.attempt,
            job.generation,
            job.place,
            answer,
        ));
    }

    pub(in crate::launcher) fn read_fork_point(&mut self, job: ForkPointRequest) {
        let scoped = self.supervisor.serves_fork_source(&job.source, job.place)
            && job.source.group.name != job.target.name
            && class_tag(&job.source.group)
                .is_ok_and(|tag| class_tag(&job.target).ok() == Some(tag))
            && job.generation != 0
            && birth_attempt(&job.target) == job.attempt.bytes()
            && job.selection.starts_with(&job.attempt.bytes())
            && job.selection.get(16..24) == Some(job.target.incarnation.to_le_bytes().as_slice());
        let answer = match &self.supervisor.bucket {
            Some(Credentials::Local {
                root,
                broker: Some(broker),
                ..
            }) => {
                if scoped && self.forks.foreign_custody(&job.tenant) {
                    unbrokered(&job.selection)
                } else if scoped
                    && self.forks.running.is_none()
                    && self
                        .forks
                        .start_reader(&self.poll, root, broker, &job)
                        .is_ok()
                {
                    return;
                } else {
                    Vec::new()
                }
            }
            _ if scoped => unbrokered(&job.selection),
            _ => Vec::new(),
        };
        self.emit(Event::ForkPointRead(job.attempt, job.generation, answer));
    }
}

// The founder's scratch is attempt-private and never names a Place prefix.
fn remove_founder_scratch(forks: &File, attempt: &Attempt) -> io::Result<()> {
    use std::ffi::OsStr;
    let key = hex::encode(&attempt.bytes());
    super::super::group_dir::remove_entry(forks.as_fd(), OsStr::new(&format!("bucket-{key}")))?;
    forks.sync_all()
}

impl DirectoryForks {
    /// Whether this host's custody is another tenant's (G-103 C8): it can neither verify nor
    /// sign for the job's tenant, so the fork is terminally Unsupported here. An unreadable
    /// record is not an answer; the dispatch is retried.
    fn foreign_custody(&self, tenant: &str) -> bool {
        crate::operator_cli::store_custody::read_custody_record(&self.state)
            .is_ok_and(|custody| custody.tenant != tenant)
    }

    fn start_founder(
        &mut self,
        poll: &Readiness,
        root: &Seat,
        broker: &Broker,
        job: &BucketFounderRequest,
    ) -> io::Result<()> {
        let custody = crate::operator_cli::store_custody::read_custody_record(&self.state)?;
        if custody.tenant != job.tenant {
            return Err(malformed("fork founder custody tenant"));
        }
        let signer =
            hex::decode(&custody.signer).ok_or_else(|| malformed("fork checkpoint signer"))?;
        let (forks, lease) = worker_lease(&self.state)?;
        let key = hex::encode(&job.attempt.bytes());
        let scratch = private_child(&forks, &format!("bucket-{key}"))?;
        let program = crate::operator_cli::installed("found_fork_bucket")
            .map_err(|e| io::Error::other(e.to_string()))?;
        let mut services = hirsel_launch::services(&program)?;
        let parent = format!("{}place/{}/", root.prefix, job.parent);
        let coords = |prefix| [root.endpoint.as_str(), &root.region, &root.bucket, prefix];
        // The plan seats on the parent and reads with a source grant alone; the
        // found dispatch seats on the reserved child with create rights on its keys.
        let (rights, grant) = if job.place == 0 {
            let names = closure(&self.state, &job.image)?;
            let (material, grant) =
                broker.source(root, job.parent, &job.attempt.bytes(), &names)?;
            let reader = crate::operator_cli::store_process::bucket_right(
                hirsel_core_net::secret_rights::BUCKET_READER,
                material.clone(),
            );
            let mut rights = super::super::seat::seat_records(
                coords(&parent),
                "local_fork_founder",
                material,
                &mut services.resolver,
            )?;
            rights.push(reader);
            (rights, grant)
        } else {
            let (material, grant) =
                broker.founder(root, job.place, &job.attempt.bytes(), &job.keys)?;
            let child = format!("{}place/{}/", root.prefix, job.place);
            let rights = super::super::seat::seat_records(
                coords(&child),
                "local_fork_founder",
                material,
                &mut services.resolver,
            )?;
            (rights, grant)
        };
        let mut command = super::super::seat_erasure::command(&program, &services)?;
        let mut header = Writer::default();
        for field in [
            signer.as_slice(),
            custody.deployment.as_bytes(),
            job.tenant.as_bytes(),
            parent.as_bytes(),
            format!("{}code/", root.prefix).as_bytes(),
        ] {
            header.bytes(field)
        }
        let mut input = tempfile::tempfile()?;
        input.write_all(&header.0)?;
        input.write_all(&job.job)?;
        input.rewind()?;
        let out = tempfile::tempfile()?;
        let null = File::options().write(true).open("/dev/null")?;
        let mut slots = vec![
            (above_launch_slots(input.as_raw_fd())?, BucketFounder::Stdin),
            (above_launch_slots(out.as_raw_fd())?, BucketFounder::Stdout),
            (above_launch_slots(null.as_raw_fd())?, BucketFounder::Stderr),
            (
                above_launch_slots(scratch.as_raw_fd())?,
                BucketFounder::Scratch,
            ),
            (above_launch_slots(lease.as_raw_fd())?, BucketFounder::Lease),
        ];
        if services.resolver.needed() {
            let channel = services.resolver.start(&mut command, None)?;
            slots.push((
                above_launch_slots(channel.as_raw_fd())?,
                BucketFounder::Resolver,
            ));
        }
        let mut delivery = SecretDelivery::prepare(
            poll,
            &mut command,
            &mut slots,
            BucketFounder::Secrets,
            &rights,
        )?;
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
                digest: Sha256::digest(&job.job).into(),
                founding: Some(job.place),
            }),
        });
        Ok(())
    }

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
                founding: None,
            }),
        });
        Ok(())
    }
}

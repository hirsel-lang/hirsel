use super::*;

fn crashed(status: Status) -> bool {
    status != Status::Code(hirsel_rt_kernel::process::NOT_STARTED.into())
}

impl<'a> Supervisor<'a> {
    pub(super) fn reap(&mut self) -> Result<(), Error> {
        let (packed_end, children) = self
            .started(|packed, name| packed.reap(name))
            .transpose()?
            .unwrap_or_default();
        control::announce_children(self.options.json, &children)?;
        use crate::launcher::dev::ServingExit;
        let ended = match self.active.as_mut() {
            Some(super::Serving {
                child: Some(child), ..
            }) => child.exited()?.map(|status| ServingExit {
                status,
                store_error: None,
            }),
            Some(super::Serving { child: None, .. }) => packed_end,
            None => None,
        };
        if let Some(exit) = ended {
            let active = self.active.take().expect("exited Place");
            let (store, version) = active.store();
            drop(active.child);
            self.stop_place()?;
            self.current.lock().unwrap().unavailable();
            if self.ended(&exit, active.image.reference.number)? && !stopped() {
                self.schedule(
                    Restart {
                        image: active.image,
                        store,
                        version,
                        generation: None,
                    },
                    active.since.elapsed(),
                );
            }
        }
        if !stopped()
            && self
                .restart
                .as_ref()
                .is_some_and(|(due, _)| *due <= Instant::now())
        {
            let (_, restart) = self.restart.take().unwrap();
            if let Some(pending) = self.locator.pending
                && pending.installed.is_none()
                && pending.new.number == restart.image.reference.number
            {
                return self.recover(pending, None);
            }
            match self.reopen(restart)? {
                Ok(()) => {
                    self.lifecycle("Restarted", serde_json::json!({"pid": self.serving_pid()}))?
                }
                Err(error) => {
                    self.lifecycle("RestartFailed", serde_json::json!({"reason":error}))?
                }
            }
        }
        Ok(())
    }

    pub(super) fn schedule(&mut self, restart: Restart<'a>, ran: Duration) {
        let due = Instant::now() + self.backoff.delay(ran);
        self.restart = Some((due, restart));
    }

    fn reopen(&mut self, mut restart: Restart<'a>) -> Result<Result<(), String>, Error> {
        self.current.lock().unwrap().unavailable();
        let deadline = Instant::now() + self.options.timing.ready;
        let mut result = self.open(&mut restart.image, restart.store, restart.version);
        if let Ok(Open::Ready(None, Some(_))) = &result {
            let describe = restart.image.describe.as_ref().expect("opened Place");
            if let Err(error) = self.ready_after_reopen(&describe.digest, deadline) {
                let (exit, children) = self
                    .started(|packed, name| packed.reap(name))
                    .transpose()?
                    .unwrap_or_default();
                control::announce_children(self.options.json, &children)?;
                result = match exit {
                    Some(exit) => Ok(Open::Ended(exit)),
                    None => {
                        self.started(|packed, name| packed.stop(name)).transpose()?;
                        Err(error)
                    }
                };
            }
        }
        match result {
            Ok(Open::Ready(child, proof)) => {
                self.serve(restart.image, child, proof, restart.generation)?;
                Ok(Ok(()))
            }
            other => {
                if self.retry_open(&other, restart.image.reference.number)? {
                    self.schedule(restart, Duration::ZERO);
                }
                Ok(Err(open_problem(other)))
            }
        }
    }

    fn ready_after_reopen(&self, digest: &[u8], deadline: Instant) -> Result<(), Error> {
        use std::{io::Read, net::TcpStream};
        let timing = self.options.timing;
        let mut stream = TcpStream::connect_timeout(&self.listener.local_addr()?, timing.poll)?;
        stream.set_write_timeout(Some(timing.poll))?;
        stream.write_all(
            b"GET /hirsel/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        )?;
        let mut response = Vec::new();
        let mut buf = [0; 4096];
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || stopped() {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "no readiness proof after reopen",
                )
                .into());
            }
            if self
                .started(|packed, name| {
                    packed.turn()?;
                    Ok::<_, io::Error>(packed.pid(name))
                })
                .transpose()?
                == Some(0)
            {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "Place ended during readiness",
                )
                .into());
            }
            stream.set_read_timeout(Some(timing.poll.min(left)))?;
            match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => response.extend_from_slice(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                            | io::ErrorKind::Interrupted
                    ) =>
                {
                    continue;
                }
                Err(e) => return Err(e.into()),
            }
            if response.len() > crate::call::url::MESSAGE_LIMIT {
                return Err("oversized Place status".into());
            }
        }
        check_status(&response, digest, self.options.n_place)
    }

    pub(super) fn retry_open(
        &self,
        result: &Result<Open, Error>,
        generation: u64,
    ) -> Result<bool, Error> {
        if let Ok(Open::Ended(exit)) = result {
            return self.ended(exit, generation);
        }
        Ok(transient(result))
    }

    /// Reports a child's exit and returns whether dev restarts it. A startup
    /// refusal (`NOT_STARTED`) answers the session's inputs, so the same image
    /// would be refused again: dev waits for an input edit, whose cycle starts
    /// the Place once more. Any other exit is a crash.
    fn ended(
        &self,
        exit: &crate::launcher::dev::ServingExit,
        generation: u64,
    ) -> Result<bool, Error> {
        let status = exit.status;
        let reason = serde_json::json!({"reason": format!("{status:?}")});
        if !crashed(status) {
            self.lifecycle("NotStarted", reason)?;
            return Ok(false);
        }
        let crash =
            self.control
                .crashed(generation, format!("{status:?}"), exit.store_error.clone());
        self.lifecycle("PlaceCrashed", crash)?;
        Ok(true)
    }

    pub(super) fn try_reopen(
        &mut self,
        image: Image,
        store: Option<StoreId>,
        version: Option<u64>,
    ) -> Result<Result<(), String>, Error> {
        self.reopen(Restart {
            image,
            store,
            version,
            generation: None,
        })
    }

    pub(super) fn recover(
        &mut self,
        pending: Pending,
        refusal: Option<&InstallRefusal>,
    ) -> Result<(), Error> {
        self.restart = None;
        let mut detail = String::new();
        if refusal.is_none() {
            let result = match self.retained(pending.new) {
                Ok(image) => self.try_reopen(image, Some(pending.store), pending.installed)?,
                Err(error) => Err(error.to_string()),
            };
            match result {
                Ok(()) => return Ok(()),
                Err(error) => detail = format!("NEW: {error}"),
            }
            if pending.installed.is_some() || self.restart.is_some() {
                self.broken("start failed", &detail);
                self.pending(pending, detail);
                return Ok(());
            }
        }
        if let Some(refusal) = refusal {
            self.control.failed(control::Cause::InstallRefused {
                reason: refusal.clone(),
            });
            detail = format!("migration refused: {refusal:?}");
        }
        if let Some(old) = pending.old {
            let result = match self.retained(old) {
                Ok(image) => self.try_reopen(image, Some(pending.store), None)?,
                Err(error) => Err(error.to_string()),
            };
            match result {
                Ok(()) => {
                    self.broken("migration failed; OLD reopened", detail);
                    return Ok(());
                }
                Err(error) => detail.push_str(&format!("; OLD: {error}")),
            }
        }
        self.pending(pending, detail);
        Ok(())
    }
}

fn check_status(response: &[u8], digest: &[u8], allowance: u64) -> Result<(), Error> {
    let (head, body) = std::str::from_utf8(response)?
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::new(io::ErrorKind::UnexpectedEof, "incomplete Place status"))?;
    if !head.starts_with("HTTP/1.1 200 ") {
        return Err(io::Error::new(
            io::ErrorKind::WouldBlock,
            "the reopened Place is unavailable",
        )
        .into());
    }
    let status: serde_json::Value = serde_json::from_str(body)?;
    if status["digest"] != hirsel_core_ids::hex::encode(digest) || status["n_place"] != allowance {
        return Err("reopened Place status disagrees with the executable or allowance".into());
    }
    if status["phase"] != "ready" {
        return Err(
            io::Error::new(io::ErrorKind::WouldBlock, "the reopened Place is not ready").into(),
        );
    }
    Ok(())
}

pub(super) fn open_problem(result: Result<Open, Error>) -> String {
    match result {
        Ok(Open::Ended(exit)) => format!("place ended: {:?}", exit.status),
        Ok(Open::Unproved(detail)) => detail,
        Ok(Open::FrontRefused(launcher::AttachFailure::Unavailable(reason))) => reason.to_owned(),
        Ok(Open::FrontRefused(launcher::AttachFailure::Capacity {
            requested,
            available,
        })) => format!("Front capacity: {requested} bytes requested, {available} available"),
        Ok(Open::Refused(reply)) => format!("{reply:?}"),
        Ok(Open::Ready(..)) => unreachable!("ready result is handled at its caller"),
        Err(error) => error.to_string(),
    }
}

fn transient(result: &Result<Open, Error>) -> bool {
    match result {
        Err(error) => error.downcast_ref::<io::Error>().is_some_and(|e| {
            matches!(
                e.kind(),
                io::ErrorKind::WouldBlock
                    | io::ErrorKind::TimedOut
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionRefused
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::UnexpectedEof
            )
        }),
        Ok(Open::Refused(HostReply::Refused(reason))) => {
            reason.starts_with("Io(")
                || reason.starts_with("Poisoned(")
                || reason.starts_with("place: store: a bucket operation failed: ")
                || reason.starts_with("place: store: JournalStopped(")
                || reason == "place: store: the object store head write has an unknown outcome"
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ready_with_the_original_executable_and_allowance_serves() {
        let reply = |phase: &str| {
            format!(
                r#"HTTP/1.1 200 OK{}{{"phase":"{phase}","digest":"abcd","n_place":4096}}"#,
                "\r\n\r\n"
            )
        };
        let ready = reply("ready");
        assert!(check_status(ready.as_bytes(), &[0xab, 0xcd], 4096).is_ok());
        assert!(check_status(ready.as_bytes(), &[0xab, 0xcc], 4096).is_err());
        assert!(check_status(ready.as_bytes(), &[0xab, 0xcd], 4095).is_err());
        assert!(check_status(reply("paused").as_bytes(), &[0xab, 0xcd], 4096).is_err());
    }

    #[test]
    fn only_crashes_and_transient_open_failures_retry() {
        assert!(!crashed(Status::Code(103)));
        assert!(crashed(Status::Code(1)));
        assert!(crashed(Status::Signal(15)));
        let refused = |why: &str| Ok(Open::Refused(HostReply::Refused(why.into())));
        for why in [
            "Identity",
            "Held",
            "Corrupt",
            "Foreign",
            "Schema",
            "NoSeat",
            "StartupConfig",
            "StartupLimit",
            "Decode",
        ] {
            assert!(!transient(&refused(why)), "{why}");
        }
        assert!(!transient(&Ok(Open::Refused(HostReply::StoreMismatch(
            1, 2, 1, 3
        )))));
        assert!(!transient(&Ok(Open::Unproved(
            "opened another activation".into()
        ))));
        for why in [
            "Io(Read)",
            "Poisoned(Write)",
            "place: store: a bucket operation failed: timeout",
            "place: store: the object store head write has an unknown outcome",
        ] {
            assert!(transient(&refused(why)), "{why}");
        }
        assert!(transient(&Err(
            io::Error::from(io::ErrorKind::TimedOut).into()
        )));
    }
}

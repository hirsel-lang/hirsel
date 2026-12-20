use super::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[path = "dev_stage.rs"]
mod stage;

/// The history laws drive the launcher directly with Catalog replies.
struct Packed {
    launcher: Launcher<DevImages>,
    history: BTreeMap<String, history::History>,
    members: BTreeMap<String, Serving>,
    ended: BTreeMap<String, Status>,
    timing: DevTiming,
    approval: approval::ClassApproval,
}

/// One member's serving state.
#[derive(Default)]
struct Serving {
    /// The serving child, once a start of it opened.
    child: Option<Child>,
    // The history fixture has no Desk client.
    desk: Option<std::convert::Infallible>,
    history: Option<Box<history::Route>>,
}

impl Packed {
    fn serving(&mut self, member: &str) -> io::Result<&mut Serving> {
        self.members.get_mut(member).ok_or_else(|| {
            io::Error::other(format!("{member} is not a registered package dev member"))
        })
    }

    /// The member `child` serves, if any.
    fn member_of(&self, child: &Child) -> Option<String> {
        self.members
            .iter()
            .find(|(_, s)| s.child.as_ref() == Some(child))
            .map(|(member, _)| member.clone())
    }

    fn events(&mut self) -> Vec<Event> {
        let events = self
            .launcher
            .dev
            .as_mut()
            .expect("package dev Catalog")
            .take_events();
        let mut kept = Vec::new();
        for event in events {
            match event {
                Event::Placed(child, HostReply::History(ask, body)) => {
                    if let Some(serving) = self.members.get_mut(&child.group.name)
                        && serving.child.as_ref() == Some(&child)
                        && let Some(route) = &mut serving.history
                    {
                        route.answer(ask, &body);
                    }
                }
                Event::Placed(child, reply @ (HostReply::Staged(..) | HostReply::Published)) => {
                    if let Some(serving) = self.members.get_mut(&child.group.name)
                        && serving.child.as_ref() == Some(&child)
                        && let Some(route) = &mut serving.history
                    {
                        route.replacement(&reply);
                    }
                    kept.push(Event::Placed(child, reply));
                }
                Event::Launched(..) => {}
                Event::Ended(child, end) => {
                    if let Some(member) = self.member_of(&child) {
                        if let Some(mut old) =
                            self.members.insert(member.clone(), Serving::default())
                            && let Some(route) = &mut old.history
                        {
                            route.teardown();
                        }
                        self.ended.insert(member, end.status);
                    }
                    kept.push(Event::Ended(child, end));
                }
                event => kept.push(event),
            }
        }
        kept
    }

    /// Turn the launcher once without waiting.
    fn turn(&mut self) -> io::Result<()> {
        for serving in self.members.values_mut() {
            if let (Some(child), Some(route)) = (&serving.child, &mut serving.history)
                && let Some(command) = route.issue()
            {
                self.launcher.supervisor.send_command(child, &command);
            }
        }
        self.launcher.turn(Duration::ZERO)?;
        self.launcher.supervisor.drain_dev_trace();
        self.events();
        Ok(())
    }

    /// Stop `member`'s serving child, if one serves, and wait for its end.
    fn stop(&mut self, member: &str) -> io::Result<()> {
        let serving = self.serving(member)?;
        let Some(child) = serving.child.clone() else {
            return Ok(());
        };
        if let Some(route) = &mut serving.history {
            route.drain();
            let deadline = Instant::now() + self.timing.stop_grace;
            while self
                .serving(member)?
                .history
                .as_ref()
                .is_some_and(|r| !r.released())
                && Instant::now() < deadline
            {
                self.turn()?;
                if self.ended.remove(member).is_some() {
                    return Ok(());
                }
                self.launcher.wait_turn(Some(
                    self.timing
                        .poll
                        .min(deadline.saturating_duration_since(Instant::now())),
                ))?;
                self.events();
                if self.ended.remove(member).is_some() {
                    return Ok(());
                }
            }
        }
        self.launcher.handle(Request::Stop(child.clone()));
        let deadline = Instant::now() + self.timing.stop_grace;
        while self.serving(member)?.child.is_some() && Instant::now() < deadline {
            self.turn()?;
            if self.ended.remove(member).is_some() {
                return Ok(());
            }
            self.launcher.wait_turn(Some(self.timing.poll))?;
        }
        if let Some(child) = self.serving(member)?.child.clone() {
            self.launcher.handle(Request::Kill(child.clone()));
            let deadline = Instant::now() + self.timing.stop_grace;
            while Instant::now() < deadline {
                self.launcher.wait_turn(Some(self.timing.poll))?;
                if self
                    .events()
                    .iter()
                    .any(|e| matches!(e, Event::Ended(c, _) if c == &child))
                {
                    self.ended.remove(member);
                    break;
                }
            }
        }
        if self.serving(member)?.child.is_some() {
            return Err(io::Error::other("the serving Place did not end"));
        }
        Ok(())
    }
}

impl Drop for Packed {
    fn drop(&mut self) {
        if !self.history.is_empty() {
            while let Some(member) = self
                .members
                .iter()
                .find(|(_, s)| s.child.is_some() && s.history.is_some())
                .map(|(name, _)| name.clone())
            {
                if self.stop(&member).is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "dev_history_laws.rs"]
mod history_laws;

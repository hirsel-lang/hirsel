use super::*;
use std::collections::BTreeMap;
use std::sync::Mutex;

#[path = "dev_stage.rs"]
mod stage;

/// The history laws drive the launcher directly with Catalog replies.
struct Packed {
    launcher: Launcher<DevImages>,
    members: BTreeMap<String, Serving>,
}

/// One member's serving state.
struct Serving {
    /// The serving child, once a start of it opened.
    child: Option<Child>,
    history: Option<Box<history::Route>>,
}

impl Packed {
    fn serving(&mut self, member: &str) -> io::Result<&mut Serving> {
        self.members.get_mut(member).ok_or_else(|| {
            io::Error::other(format!("{member} is not a registered package dev member"))
        })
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
                    if self
                        .members
                        .get(&child.group.name)
                        .is_some_and(|s| s.child.as_ref() == Some(&child))
                        && let Some(mut old) = self.members.remove(&child.group.name)
                        && let Some(route) = &mut old.history
                    {
                        route.teardown();
                    }
                    kept.push(Event::Ended(child, end));
                }
                event => kept.push(event),
            }
        }
        kept
    }
}

#[cfg(test)]
#[path = "dev_history_laws.rs"]
mod history_laws;

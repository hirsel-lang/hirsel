use super::*;
use std::collections::BTreeMap;

/// Retain fixed categories and numeric capacities only. A refusal can contain
/// arbitrary application text, even when it came through the control stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct StartupCause {
    source: &'static str,
    code: &'static str,
    #[serde(flatten)]
    shortage: Option<Shortage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    packed_end: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    control_refusal_delivered: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
struct Shortage {
    requested: u64,
    available: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    grant: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    minimum: Option<u64>,
}

impl StartupCause {
    fn control(code: &'static str) -> Self {
        Self {
            source: "control",
            code,
            shortage: None,
            packed_end: None,
            control_refusal_delivered: None,
        }
    }

    pub fn refused(reason: &str) -> Self {
        if reason.len() <= 256
            && let Some(cause) = Self::shortage(reason)
        {
            return cause;
        }
        let code = [
            "Empty",
            "Seated",
            "Foreign",
            "Lost",
            "NoSeat",
            "Schema",
            "Decode",
            "Corrupt",
            "Held",
            "Place",
            "Identity",
            "PublisherStopped",
            "StartupLimit",
            "StartupConfig",
        ]
        .into_iter()
        .find(|code| *code == reason)
        .unwrap_or("OpenRefused");
        Self::control(code)
    }

    fn shortage(reason: &str) -> Option<Self> {
        // Older hosted images reported only the Store capacity. It does not
        // say whether the caller supplied a Store share or used its root.
        let (code, shortage) =
            if let Some(raw) = reason.strip_prefix("Full(OpeningShare(requested: ") {
                let (requested, available) = raw.strip_suffix("))")?.split_once(", available: ")?;
                (
                    "OpeningShare",
                    Shortage {
                        requested: requested.parse().ok()?,
                        available: available.parse().ok()?,
                        grant: None,
                        minimum: None,
                    },
                )
            } else {
                // Runner's push_start_shortage. Never forward the setting text.
                let (kind, detail) = reason.split_once(": ")?;
                let code = match kind {
                    "OpeningShare" => "OpeningShare",
                    "Full" => "Full",
                    _ => return None,
                };
                let (name, detail) = detail.split_once(": ")?;
                let grant = match name {
                    "executable root grant" => "ExecutableRoot",
                    "hosting task grant" => "HostingTask",
                    "enclosing byte bound" => "ByteBound",
                    "Place registration grant" => "PlaceRegistration",
                    "Place publisher grant" => "PlacePublisher",
                    "Place Store grant" => "StoreShare",
                    _ => return None,
                };
                let (requested, rest) = detail.split_once(" bytes requested, ")?;
                let (available, rest) = rest.split_once(" available; raise ")?;
                let (_, minimum) = rest.strip_suffix(" bytes")?.split_once(" to at least ")?;
                (
                    code,
                    Shortage {
                        requested: requested.parse().ok()?,
                        available: available.parse().ok()?,
                        grant: Some(grant),
                        minimum: Some(minimum.parse().ok()?),
                    },
                )
            };
        Some(Self {
            shortage: Some(shortage),
            ..Self::control(code)
        })
    }
}

#[derive(Clone, Copy, Default)]
struct Opening {
    opened: bool,
    cause: Option<StartupCause>,
}

impl Opening {
    fn reply(&mut self, reply: &HostReply) {
        let cause = match reply {
            HostReply::Opened(_) => {
                self.opened = true;
                return;
            }
            HostReply::Refused(reason) => StartupCause::refused(reason),
            HostReply::StoreMismatch(..) => StartupCause::control("StoreMismatch"),
            HostReply::Current(..) => StartupCause::control("NotCurrent"),
            _ => return,
        };
        self.cause.get_or_insert(cause);
    }

    fn failure(
        self,
        end: &session::End,
        packed: Option<(&'static str, Option<StartupCause>)>,
    ) -> Option<StartupCause> {
        if self.opened || end.ordered_stop || end.status == Status::Code(0) {
            return None;
        }
        if let Some((reason, refusal)) = packed {
            let first = self.cause.or(refusal).unwrap_or(StartupCause {
                source: "pack",
                code: reason,
                shortage: None,
                packed_end: None,
                control_refusal_delivered: None,
            });
            return Some(StartupCause {
                packed_end: Some(reason),
                control_refusal_delivered: Some(refusal.is_some()),
                ..first
            });
        }
        let code = if end.oom_kills.is_some_and(|kills| kills > 0) {
            "OomKilled"
        } else if end.status == Status::Code(hirsel_rt_kernel::process::NOT_STARTED.into()) {
            "NotStarted"
        } else {
            "ExitedBeforeOpen"
        };
        Some(self.cause.unwrap_or(StartupCause {
            source: "launcher",
            code,
            shortage: None,
            packed_end: None,
            control_refusal_delivered: None,
        }))
    }
}

/// One failure across the shared Catalog, independent of which member reaps first.
pub type FirstChildFailure = Arc<std::sync::OnceLock<ClassChild>>;

/// A package dev request's answer (`DevResult`): the child it started, the refusal text
/// ("" when accepted) and the member's persisted Place, whenever the request names a
/// registered member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DevReply {
    pub child: Option<Child>,
    pub error: String,
    pub place: Option<u64>,
}

/// One App member of the dev session: its group is named by its exact member key.
struct Member {
    listener: TcpListener,
    /// The member's `/place/` route, when its key is routable.
    route: Option<String>,
    /// The Place the Catalog persisted for the member, once it answered for it.
    place: Option<u64>,
}

/// The package dev caller holds each member's listener. The Catalog still decides when a
/// member's group may use it and which generation may accept new connections.
#[derive(Default)]
pub(in crate::launcher) struct CatalogLink {
    members: BTreeMap<String, Member>,
    pub(in crate::launcher) preparing: bool,
    observed: Vec<Event>,
    running: BTreeMap<Child, Opening>,
    children: Vec<ClassChild>,
    pub(in crate::launcher) first_failure: FirstChildFailure,
    pub(in crate::launcher) reply: Option<(u64, DevReply)>,
    request: u64,
}

impl CatalogLink {
    pub(in crate::launcher) fn history_reply(&mut self, child: Child, reply: HostReply) {
        self.observed.push(Event::Placed(child, reply));
    }

    pub(super) fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.observed)
    }

    /// The Place the Catalog persisted for `member`, once it answered a request for it.
    pub(super) fn place(&self, member: &str) -> Option<u64> {
        self.members.get(member).and_then(|m| m.place)
    }

    fn bind(&self, supervisor: &mut ChildSupervisor, poll: &Readiness, group: Group) -> Event {
        let member = &self.members[&group.name];
        match member.listener.try_clone() {
            Ok(listener) => {
                supervisor.bind_listener(poll, group, listener, member.route.as_deref())
            }
            Err(error) => Event::BindFailed(group, error.to_string()),
        }
    }

    pub(in crate::launcher) fn take_children(&mut self) -> Vec<ClassChild> {
        std::mem::take(&mut self.children)
    }

    fn observe(&mut self, event: &Event, supervisor: &ChildSupervisor) {
        match event {
            // A repeated Start for a live child also answers Started.
            Event::Launched(child, session::Phase::Started)
                if !self.members.contains_key(&child.group.name) =>
            {
                let std::collections::btree_map::Entry::Vacant(slot) =
                    self.running.entry(child.clone())
                else {
                    return;
                };
                slot.insert(Opening::default());
                self.children.push(ClassChild::Started {
                    child: child.clone(),
                    store: supervisor.store_of(child),
                });
            }
            Event::Ended(child, end) => {
                if !self.members.contains_key(&child.group.name) {
                    let packed = supervisor.packed_outcome(child);
                    let opening = self.running.remove(child);
                    let startup_cause = opening
                        .filter(|_| matches!(child.role, session::Role::Serving(_)))
                        .and_then(|opening| opening.failure(end, packed));
                    let end_reason = supervisor
                        .end_reason(child)
                        .or_else(|| end.report.map(|_| "Stopped"))
                        .or_else(|| {
                            (end.status != Status::Code(0))
                                .then(|| {
                                    opening
                                        .filter(|o| !o.opened)
                                        .and_then(|o| o.cause)
                                        .or_else(|| packed.and_then(|(_, r)| r))
                                        .map(|cause| cause.code)
                                })
                                .flatten()
                        });
                    let change = ClassChild::Ended {
                        child: child.clone(),
                        status: end.status,
                        startup_cause,
                        end_reason,
                    };
                    if startup_cause.is_some() {
                        self.first_failure.get_or_init(|| change.clone());
                    }
                    self.children.push(change);
                }
            }
            Event::Placed(child, reply) => {
                if let Some(opening) = self.running.get_mut(child) {
                    opening.reply(reply);
                }
            }
            Event::Refused(..) => {}
            _ => return,
        }
        self.observed.push(event.clone());
    }

    /// Record `member`'s Place from an answer. A member's Place is fixed when it registers,
    /// so an answer naming another one for it is refused.
    fn settle(&mut self, member: &str, reply: &DevReply) -> io::Result<()> {
        let known = self.members.get_mut(member).expect("registered member");
        match (known.place, reply.place) {
            (Some(held), Some(place)) if held != place => Err(io::Error::other(format!(
                "the dev Catalog moved member {member} from Place {held} to {place}"
            ))),
            (_, Some(place)) => {
                known.place = Some(place);
                Ok(())
            }
            (_, None) if reply.error.is_empty() => Err(io::Error::other(format!(
                "the dev Catalog accepted member {member} without its Place"
            ))),
            (_, None) => Ok(()),
        }
    }
}

impl<I: Images> Launcher<I> {
    pub(in crate::launcher) fn emit(&mut self, event: Event) {
        if let Some(dev) = &mut self.dev {
            dev.observe(&event, &self.supervisor);
        }
        self.session.emit(event);
    }

    pub(in crate::launcher) fn bind_group(&mut self, group: Group, address: &str, stream: &str) {
        let event = if let Some(dev) = &self.dev
            && dev.members.contains_key(&group.name)
        {
            if stream.is_empty() {
                dev.bind(&mut self.supervisor, &self.poll, group)
            } else {
                Event::BindFailed(group, "dev member already owns its listener".into())
            }
        } else {
            self.supervisor.bind(&self.poll, group, address, stream)
        };
        self.emit(event);
    }

    pub(in crate::launcher) fn dev_result(
        &mut self,
        id: u64,
        child: Option<Child>,
        error: String,
        place: Option<u64>,
    ) {
        if let Some(dev) = &mut self.dev {
            dev.reply = Some((
                id,
                DevReply {
                    child,
                    error,
                    place,
                },
            ));
        }
    }
}

impl Launcher<DevImages> {
    pub(super) fn start_package_catalog(
        &mut self,
        compiler: hirsel_core_ids::CompilerIdentity,
        state: &Path,
        program: super::embedded_host::PlatformHost,
        policy: crate::launch_settings::HostPolicy,
        timing: DevTiming,
        (members, headroom): (u64, super::approval::Headroom),
    ) -> Result<(), Box<dyn std::error::Error>> {
        if members == 0 {
            return Err("a package dev session has at least one member".into());
        }
        let mut settings = crate::launch_settings::Assignments::default();
        let limits = admit::launcher_envelope(&mut settings, None)?;
        let bounds = crate::operator_cli::bounds::to_wire(&limits, policy, state)?;
        let profile = loopback::profile(&mut settings)?;
        admit::write_envelope(state, &limits, policy)?;
        self.start_local_bucket(state, &profile)?;
        let control_name = "launcher.sock";
        let directory = File::open(state)?;
        self.listen(crate::host::with_socket_path(
            &directory,
            Path::new(control_name),
            cli::bind_control,
        )?)?;
        // The launcher binds the operator listener owner-only, as it binds its own.
        let operator = crate::host::with_socket_path(
            &directory,
            Path::new(hirsel_pkg::bundled::OPERATOR_SOCKET),
            |path| bootstrap::Operator::new(cli::bind_control(path)?),
        )?;
        let journal = crate::operator_cli::installed("fleet_janitor")?;
        self.supervise_journal(
            journal,
            journal::Config::local(headroom.journal_slots)?,
            state.to_owned(),
        );
        self.dev = Some(CatalogLink::default());
        self.supervise_catalog(
            program,
            state.to_owned(),
            control_name.into(),
            (hirsel_pkg::bundled::OPERATOR_SOCKET.into(), Some(operator)),
            policy,
            bootstrap::CatalogSettings {
                compiler,
                bounds,
                max_places: headroom.max_places,
                idle_ms: hirsel_config_schema::host_v1::DEFAULT_IDLE_MS,
                fleet_listen: None,
                fleet_region: None,
                streamed: true,
                mode: bootstrap::CatalogMode::PackageDev,
            },
        )?;
        let udp = std::net::UdpSocket::bind("127.0.0.1:0")?;
        let address = udp.local_addr()?;
        drop(udp);
        let listen = address.to_string();
        self.start_founder(state, &listen)?;
        self.controller
            .as_mut()
            .unwrap()
            .supervise_dev(listen, policy, timing);
        Ok(())
    }

    /// Add `member`, whose group is named by its exact member key, with the listener its
    /// group serves on, and register it with the Catalog. Returns the member's persisted
    /// Place.
    pub(super) fn register_package_member(
        &mut self,
        member: &str,
        listener: &TcpListener,
        timing: DevTiming,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<u64> {
        let address = listener.local_addr()?.to_string();
        let link = self.dev.as_mut().expect("package dev Catalog");
        if !link.members.contains_key(member) {
            link.members.insert(
                member.to_owned(),
                Member {
                    listener: listener.try_clone()?,
                    route: super::place_key(member).map(str::to_owned),
                    place: None,
                },
            );
        }
        let key = member.to_owned();
        self.ask_package_catalog(
            member,
            |id| Event::DevRegister(id, key.clone(), address.clone()),
            timing,
            stopped,
        )?;
        let link = self.dev.as_ref().expect("package dev Catalog");
        Ok(link
            .place(member)
            .expect("an accepted member has its Place"))
    }

    /// Send the request `request` builds for `member` until the Catalog answers it. A busy
    /// Catalog is asked again; any other refusal is the error.
    pub(super) fn ask_package_catalog(
        &mut self,
        member: &str,
        request: impl Fn(u64) -> Event,
        timing: DevTiming,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<DevReply> {
        if !self
            .dev
            .as_ref()
            .expect("package dev Catalog")
            .members
            .contains_key(member)
        {
            return Err(io::Error::other(format!(
                "{member} is not a registered package dev member"
            )));
        }
        let deadline = Instant::now() + timing.ready;
        let mut pending = None;
        let mut retry_at = Instant::now();
        while !stopped() && Instant::now() < deadline {
            let session = self.session.inventoried();
            if pending.is_some_and(|(_, sent_on)| Some(sent_on) != session) {
                pending = None;
            }
            if pending.is_none()
                && let Some(controller) = &self.controller
            {
                controller.available()?;
            }
            if let Some(session) = session
                && pending.is_none()
                && Instant::now() >= retry_at
            {
                let link = self.dev.as_mut().expect("package dev Catalog");
                link.request += 1;
                let id = link.request;
                pending = Some((id, session));
                self.emit(request(id));
            }
            self.wait_turn(Some(timing.poll))?;
            if let Some(code) = self
                .bootstrap
                .as_ref()
                .and_then(bootstrap::Bootstrap::stopped)
            {
                return Err(io::Error::other(format!(
                    "the dev Catalog ended with status {code}"
                )));
            }
            if let Some((id, reply)) = self.dev.as_mut().expect("package dev Catalog").reply.take()
                && pending.is_some_and(|(seq, sent_on)| {
                    seq == id && self.session.inventoried() == Some(sent_on)
                })
            {
                let link = self.dev.as_mut().expect("package dev Catalog");
                link.settle(member, &reply)?;
                match reply.error.as_str() {
                    "" => return Ok(reply),
                    "busy" => {
                        retry_at = Instant::now() + timing.poll;
                        pending = None;
                    }
                    _ => return Err(io::Error::other(reply.error)),
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "the dev Catalog did not approve the request",
        ))
    }
}

#[cfg(test)]
#[path = "dev_catalog_laws.rs"]
mod laws;

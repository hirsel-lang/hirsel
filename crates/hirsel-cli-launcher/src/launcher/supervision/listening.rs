use super::super::readable;
use super::super::ready::{NONE, READ, Readiness, Watch};
use super::{ChildSupervisor, Event, Group, WatchTarget};
use std::io;
use std::net::{SocketAddr, TcpListener};
use std::os::fd::AsRawFd;

pub(super) struct Listening {
    pub(super) incarnation: u64,
    pub(super) key: Option<Box<str>>,
    pub(super) http: Option<Box<Socket>>,
    pub(super) stream: Option<Box<Socket>>,
    pub(super) reported: bool,
    pub(super) retiring: bool,
}

pub(super) struct Socket {
    pub(super) watch: Watch,
    pub(super) listener: TcpListener,
    requested: Box<str>,
    bound: SocketAddr,
}

impl Socket {
    fn new(poll: &Readiness, listener: TcpListener, requested: &str) -> io::Result<Box<Self>> {
        let bound = listener.local_addr()?;
        let watch = poll.watch(listener.as_raw_fd(), READ)?;
        Ok(Box::new(Self {
            watch,
            listener,
            requested: requested.into(),
            bound,
        }))
    }

    fn matches(held: Option<&Self>, address: &str) -> bool {
        held.map_or_else(
            || address.is_empty(),
            |s| s.requested.as_ref() == address || address.parse() == Ok(s.bound),
        )
    }
}

impl Listening {
    pub(super) fn sockets(&self) -> impl Iterator<Item = &Socket> {
        self.http
            .as_deref()
            .into_iter()
            .chain(self.stream.as_deref())
    }

    pub(super) fn readable(&self) -> bool {
        self.sockets().any(|s| readable(s.listener.as_raw_fd()))
    }

    pub(super) fn arm_if_cold(&mut self, serving: bool) -> io::Result<()> {
        let cold = !self.reported && !self.retiring && !serving;
        for socket in self.http.iter_mut().chain(&mut self.stream) {
            socket.watch.set(if cold { READ } else { NONE })?;
        }
        Ok(())
    }

    pub(super) fn disarm(&mut self) {
        for socket in self.http.iter_mut().chain(&mut self.stream) {
            let _ = socket.watch.set(NONE);
        }
    }

    fn bound(&self, group: Group) -> Event {
        let address = |socket: &Socket| socket.bound.to_string();
        Event::Bound(
            group,
            self.http.as_deref().map_or_else(String::new, address),
            self.stream.as_deref().map_or_else(String::new, address),
        )
    }
}

impl ChildSupervisor {
    pub(in crate::launcher) fn listener_addr(&self, group: &Group) -> Option<SocketAddr> {
        Some(self.listener(group)?.http.as_ref()?.bound)
    }

    pub(super) fn listener(&self, group: &Group) -> Option<&Listening> {
        self.listeners
            .get(group.name.as_str())
            .filter(|l| l.incarnation == group.incarnation)
    }

    pub(super) fn listener_mut(&mut self, group: &Group) -> Option<&mut Listening> {
        self.listeners
            .get_mut(group.name.as_str())
            .filter(|l| l.incarnation == group.incarnation)
    }

    pub(in crate::launcher) fn bind(
        &mut self,
        poll: &Readiness,
        group: Group,
        address: &str,
        stream: &str,
    ) -> Event {
        let key = if group.name == "certs@1" {
            Some(group.name.as_str())
        } else {
            super::super::place_key(&group.name)
        };
        let key = key.map(Box::from);
        self.bind_with(poll, group, key, address, stream, || {
            (!address.is_empty())
                .then(|| TcpListener::bind(address))
                .transpose()
        })
    }

    pub(in crate::launcher) fn bind_listener(
        &mut self,
        poll: &Readiness,
        group: Group,
        listener: TcpListener,
        key: Option<&str>,
    ) -> Event {
        let address = match listener.local_addr() {
            Ok(address) => address.to_string(),
            Err(error) => return Event::BindFailed(group, error.to_string()),
        };
        self.bind_with(poll, group, key.map(Box::from), &address, "", || {
            Ok(Some(listener))
        })
    }

    fn bind_with(
        &mut self,
        poll: &Readiness,
        group: Group,
        key: Option<Box<str>>,
        address: &str,
        stream: &str,
        listener: impl FnOnce() -> io::Result<Option<TcpListener>>,
    ) -> Event {
        if let Some(held) = self.listeners.get(group.name.as_str()) {
            return if held.incarnation != group.incarnation {
                let held = held.incarnation;
                Event::BindFailed(group, format!("the name is bound at incarnation {held}"))
            } else if held.retiring
                || held.key != key
                || !Socket::matches(held.http.as_deref(), address)
                || !Socket::matches(held.stream.as_deref(), stream)
            {
                Event::BindFailed(
                    group,
                    "the group already owns a different or retiring binding".into(),
                )
            } else {
                held.bound(group)
            };
        }
        if self.group_live_count(&group) > 0 {
            return Event::BindFailed(group, "the group has live children".into());
        }
        let bind = || -> io::Result<Listening> {
            let http = listener()?
                .map(|l| Socket::new(poll, l, address))
                .transpose()?;
            let stream = if stream.is_empty() {
                None
            } else {
                let addr = stream
                    .parse::<SocketAddr>()
                    .ok()
                    .filter(|a| {
                        a.ip().is_loopback()
                            && !matches!(a, SocketAddr::V6(v6) if v6.scope_id() != 0)
                    })
                    .ok_or_else(|| {
                        io::Error::other("stream listener requires a literal loopback address")
                    })?;
                Some(Socket::new(poll, TcpListener::bind(addr)?, stream)?)
            };
            Ok(Listening {
                incarnation: group.incarnation,
                key,
                http,
                stream,
                reported: false,
                retiring: false,
            })
        };
        let binding = match bind() {
            Ok(binding) => binding,
            Err(error) => return Event::BindFailed(group, error.to_string()),
        };
        for socket in binding.sockets() {
            self.tokens
                .insert(socket.watch.token(), WatchTarget::Listener(group.clone()));
        }
        let name = group.name.clone().into_boxed_str();
        let event = binding.bound(group);
        self.listeners.insert(name, binding);
        event
    }

    #[cfg(test)]
    pub(in crate::launcher) fn pack_host_pid(&self) -> Option<libc::pid_t> {
        self.packs().find_map(super::packed::PackHost::pid)
    }
}

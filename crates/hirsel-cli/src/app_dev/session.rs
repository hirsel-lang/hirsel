//! Drive one live dev session from a checked plan: revalidate the reviewed inputs, reserve
//! stable listeners, register and launch each local member in its own keyed group, and start
//! plain programs through the ordinary process path, which keeps argument zero, signals and
//! the guest exit outcome.
use super::ready::ReadyGate;
use super::wire::{Catalog, EndpointArg, ServiceArg};
use hirsel_core_driver::app::{
    Binding, Capture, CheckedPlan, Command, Diagnostic, Evaluator, Kind, Protocol,
};
use hirsel_core_net::ReservedEnv;
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::PathBuf;

/// Reopen the reviewed inputs. Implemented by the W1 [`Evaluator`].
pub trait Review {
    /// The revalidated snapshot that compilation reads.
    type Capture;
    fn revalidate(&self, plan: &CheckedPlan) -> Result<Self::Capture, Diagnostic>;
}

impl Review for Evaluator {
    type Capture = Box<Capture>;
    fn revalidate(&self, plan: &CheckedPlan) -> Result<Box<Capture>, Diagnostic> {
        Evaluator::revalidate(self, plan)
    }
}

/// A plain process start. The process path owns argument zero, the terminal, signal
/// forwarding and the exit outcome; `argv` follows argument zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProgramLaunch {
    pub key: String,
    pub argv: Vec<String>,
    /// The invocation's reserved Env names (APP-4), applied by `child_env::application`
    /// after inheritance: nothing else in the invoker's environment or settings changes.
    pub reserved: ReservedEnv,
    pub foreground: bool,
}

/// Local effects outside the Catalog.
pub trait Local {
    /// Reserve a stable address for `key`'s export before any peer starts.
    fn reserve(
        &mut self,
        key: &str,
        export: &str,
        protocol: Protocol,
        fixed: &str,
    ) -> io::Result<String>;
    fn sdk_ready(&self, _key: &str) -> io::Result<bool> {
        Ok(true)
    }
    /// Start a background provider or a tool. The foreground is returned to the caller.
    fn spawn(&mut self, launch: &ProgramLaunch) -> io::Result<()>;
    fn wait(&mut self, key: &str, predicate: Predicate) -> io::Result<()>;
}

#[derive(Debug)]
pub enum Error {
    Refused(Diagnostic),
    Io(io::Error),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Refused(d) => d.fmt(f),
            Self::Io(e) => e.fmt(f),
        }
    }
}
impl std::error::Error for Error {}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}
impl From<Diagnostic> for Error {
    fn from(d: Diagnostic) -> Self {
        Self::Refused(d)
    }
}

pub struct Options<M> {
    pub mode: M,
    pub receipts: BTreeSet<String>,
}

pub struct DevSession<C: Catalog> {
    pub catalog: C,
    pub plan: SessionPlan,
    pub gate: ReadyGate,
    mode: C::Mode,
    receipts: BTreeSet<String>,
    /// `(member, export)` to its reserved address.
    listeners: BTreeMap<(String, String), String>,
    /// Each member's durable Place, as the Catalog reported it.
    pub places: BTreeMap<String, u64>,
    pub children: BTreeMap<String, C::Child>,
    programs: BTreeMap<String, ProgramLaunch>,
}

/// What a reload changed. Programs are never rerun silently.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reload {
    pub relaunched: Vec<String>,
    pub restart_needed: Vec<String>,
}

impl<C: Catalog> DevSession<C> {
    /// Start a session. Returns the foreground program, if the foreground is a plain
    /// program, for the caller's ordinary run path.
    pub fn start<R: Review>(
        review: &R,
        checked: &CheckedPlan,
        assemble: &mut impl FnMut(&R::Capture, &str) -> io::Result<[u8; 32]>,
        local: &mut impl Local,
        catalog: C,
        gate: ReadyGate,
        options: Options<C::Mode>,
    ) -> Result<(Self, Option<ProgramLaunch>), Error> {
        let capture = review.revalidate(checked)?;
        let plan = SessionPlan::from_checked(checked, &options.receipts)?;
        let mut session = Self {
            catalog,
            plan: plan.clone(),
            gate,
            mode: options.mode,
            receipts: options.receipts,
            listeners: BTreeMap::new(),
            places: BTreeMap::new(),
            children: BTreeMap::new(),
            programs: BTreeMap::new(),
        };
        for m in &plan.members {
            for e in &m.exports {
                let address = local.reserve(&m.key, &e.name, e.protocol, &e.fixed)?;
                session
                    .listeners
                    .insert((m.key.clone(), e.name.clone()), address);
            }
        }
        // Resolve every program before the first start so a refusal has no side effects.
        let mut programs = BTreeMap::new();
        for m in plan
            .members
            .iter()
            .filter(|m| m.runtime == Runtime::Program)
        {
            let launch =
                session.program(checked, &m.key, &m.args, &m.env, Vec::new(), m.foreground)?;
            programs.insert(m.key.clone(), launch);
        }
        let mut tools = Vec::new();
        for t in &plan.tools {
            let channel = session.gate.start(&t.input);
            tools.push(session.program(checked, &t.tool, &[], &[], channel, false)?);
        }
        // Tools prepare inputs their consumers wait on.
        for launch in &tools {
            local.spawn(launch)?;
        }
        let mut foreground = None;
        let mut pending: Vec<_> = plan.members.iter().collect();
        while !pending.is_empty() {
            let mut failed = None;
            let mut waiting = false;
            let next = pending.iter().position(|m| {
                if m.waits
                    .iter()
                    .any(|(peer, _)| pending.iter().any(|p| &p.key == peer))
                {
                    return false;
                }
                match local.sdk_ready(&m.key) {
                    Ok(true) => return true,
                    Ok(false) => waiting = true,
                    Err(error) => failed = Some(error),
                }
                false
            });
            let Some(i) = next else {
                if let Some(error) = failed {
                    return Err(error.into());
                }
                if !waiting {
                    return Err(refusal(
                        checked,
                        &pending[0].key,
                        "",
                        "cyclic startup dependency".into(),
                    )
                    .into());
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
                continue;
            };
            let m = pending.remove(i);
            for (peer, predicate) in &m.waits {
                if plan.members.iter().any(|o| &o.key == peer) {
                    local.wait(peer, *predicate)?;
                }
            }
            match m.runtime {
                Runtime::Place => session.launch_place(checked, &capture, assemble, m, true)?,
                Runtime::Program => {
                    let launch = programs[&m.key].clone();
                    if m.foreground {
                        foreground = Some(launch.clone());
                    } else {
                        local.spawn(&launch)?;
                    }
                    session.programs.insert(m.key.clone(), launch);
                }
            }
        }
        Ok((session, foreground))
    }

    /// Recheck an edited composition before mutating the live session. On refusal the last
    /// good session is untouched. Settings carry over unchanged.
    pub fn reload<R: Review>(
        &mut self,
        review: &R,
        checked: &CheckedPlan,
        assemble: &mut impl FnMut(&R::Capture, &str) -> io::Result<[u8; 32]>,
    ) -> Result<Reload, Error> {
        let capture = review.revalidate(checked)?;
        let plan = SessionPlan::from_checked(checked, &self.receipts)?;
        if plan.workspace != self.plan.workspace || plan.app != self.plan.app {
            return Err(
                refusal(checked, &plan.app, "", "a reload names another app".into()).into(),
            );
        }
        for m in &plan.members {
            for e in &m.exports {
                if !self
                    .listeners
                    .contains_key(&(m.key.clone(), e.name.clone()))
                {
                    return Err(refusal(
                        checked,
                        &m.key,
                        &e.name,
                        "a new listener needs a session restart".into(),
                    )
                    .into());
                }
            }
        }
        // Resolve every program first so a refusal leaves the session untouched.
        let mut programs = BTreeMap::new();
        for m in plan
            .members
            .iter()
            .filter(|m| m.runtime == Runtime::Program)
        {
            programs.insert(
                m.key.clone(),
                self.program(checked, &m.key, &m.args, &m.env, Vec::new(), m.foreground)?,
            );
        }
        let mut report = Reload::default();
        for m in &plan.members {
            match m.runtime {
                Runtime::Place => {
                    let first = !self.places.contains_key(&m.key);
                    self.launch_place(checked, &capture, assemble, m, first)?;
                    report.relaunched.push(m.key.clone());
                }
                Runtime::Program => {
                    if self.programs.get(&m.key) != programs.get(&m.key) {
                        report.restart_needed.push(m.key.clone());
                    }
                }
            }
        }
        self.plan = plan;
        Ok(report)
    }

    fn launch_place<K>(
        &mut self,
        checked: &CheckedPlan,
        capture: &K,
        assemble: &mut impl FnMut(&K, &str) -> io::Result<[u8; 32]>,
        m: &Member,
        register: bool,
    ) -> Result<(), Error> {
        if register {
            let listen = m
                .exports
                .first()
                .map(|e| self.listeners[&(m.key.clone(), e.name.clone())].clone())
                .unwrap_or_default();
            let reply = self.catalog.register(&m.key, &listen)?;
            self.answer(checked, &m.key, reply)?;
        }
        let assembly = assemble(capture, &m.key)?;
        let reply = self
            .catalog
            .launch(&m.key, &assembly, &m.args, &self.mode)?;
        self.answer(checked, &m.key, reply)
    }

    fn answer(
        &mut self,
        checked: &CheckedPlan,
        key: &str,
        reply: super::wire::DevReply<C::Child>,
    ) -> Result<(), Error> {
        if !reply.error.is_empty() {
            return Err(refusal(checked, key, "", reply.error).into());
        }
        if let Some(place) = reply.place {
            self.places.insert(key.into(), place);
        }
        if let Some(child) = reply.child {
            self.children.insert(key.into(), child);
        }
        Ok(())
    }

    /// Resolve a plain program's argv and Env exactly as the Catalog resolves service
    /// arguments: a session endpoint is the provider's reserved listener (`http://` for
    /// HTTP), an absent optional one is dropped, and anything else is refused.
    fn program(
        &self,
        checked: &CheckedPlan,
        key: &str,
        args: &[ServiceArg],
        env: &[(String, EnvValue)],
        channel: Vec<(String, String)>,
        foreground: bool,
    ) -> Result<ProgramLaunch, Error> {
        let mut argv = Vec::new();
        for a in args {
            match a {
                ServiceArg::ArgText(t) => argv.push(t.clone()),
                ServiceArg::ArgEndpoint(e) => {
                    if let Some(v) = self.resolve(checked, key, e)? {
                        argv.push(v)
                    }
                }
            }
        }
        crate::launcher::spawn::check_program_arguments(&argv)
            .map_err(|why| refusal(checked, key, "", why))?;
        let mut bindings: Vec<(String, Option<Vec<u8>>)> = channel
            .into_iter()
            .map(|(k, v)| (k, Some(v.into_bytes())))
            .collect();
        for (name, value) in env {
            let v = match value {
                EnvValue::Clear => None,
                EnvValue::Endpoint(e) => self.resolve(checked, key, e)?,
            };
            bindings.push((name.clone(), v.map(String::into_bytes)));
        }
        let reserved = ReservedEnv::new(bindings)
            .map_err(|why| Error::from(refusal(checked, key, "", why.to_string())))?;
        Ok(ProgramLaunch {
            key: key.into(),
            argv,
            reserved,
            foreground,
        })
    }

    fn resolve(
        &self,
        checked: &CheckedPlan,
        key: &str,
        e: &EndpointArg,
    ) -> Result<Option<String>, Error> {
        resolve(&self.listeners, key, e)
            .map_err(|why| Error::from(refusal(checked, key, &e.slot, why.into())))
    }

    /// Start the next generation of the tool bound to `input`: the gate drops the dead
    /// generation's upstream now, and the returned launch carries the new generation's
    /// channel names.
    pub fn restart_tool(
        &mut self,
        checked: &CheckedPlan,
        input: &str,
    ) -> Result<ProgramLaunch, Error> {
        let tool = self
            .plan
            .tools
            .iter()
            .find(|t| t.input == input)
            .map(|t| t.tool.clone())
            .ok_or_else(|| {
                Error::from(refusal(
                    checked,
                    &self.plan.app,
                    "",
                    format!("no tool is bound to {input}"),
                ))
            })?;
        let channel = self.gate.start(input);
        self.program(checked, &tool, &[], &[], channel, false)
    }
}

/// One endpoint's delivered text for `key`: a session endpoint is the provider's reserved
/// listener (`http://` for HTTP), an attached one its address, and an absent optional one
/// nothing. The Catalog and the process path resolve through this one rule.
pub fn resolve(
    listeners: &BTreeMap<(String, String), String>,
    key: &str,
    e: &EndpointArg,
) -> Result<Option<String>, &'static str> {
    if e.consumer != key {
        return Err("a service argument names another consumer");
    }
    let address = match e.source {
        Binding::Absent if e.required => return Err("a required input has no provider"),
        Binding::Absent => return Ok(None),
        Binding::Contract => return Err("a contract binding is not a local delivery"),
        Binding::External => e.address.clone(),
        Binding::Session => listeners
            .get(&(e.provider.clone(), e.export.clone()))
            .cloned()
            .ok_or("a service argument names no session provider")?,
    };
    Ok(Some(
        if e.protocol == Protocol::Http && !address.contains("://") {
            format!("http://{address}")
        } else {
            address
        },
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    Place,
    Program,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Predicate {
    Started,
    Healthy,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Export {
    pub name: String,
    pub protocol: Protocol,
    pub fixed: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnvValue {
    Endpoint(EndpointArg),
    Clear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: String,
    pub runtime: Runtime,
    pub package: String,
    pub foreground: bool,
    pub exports: Vec<Export>,
    pub args: Vec<ServiceArg>,
    pub env: Vec<(String, EnvValue)>,
    pub waits: Vec<(String, Predicate)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub tool: String,
    pub package: String,
    pub input: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionPlan {
    pub workspace: PathBuf,
    pub app: String,
    pub members: Vec<Member>,
    pub tools: Vec<Tool>,
    pub disconnected: bool,
}

pub(super) fn route_input(host: &str, path: &str) -> String {
    format!("route:{host}{path}")
}

pub(super) fn refusal(plan: &CheckedPlan, key: &str, slot: &str, message: String) -> Diagnostic {
    let sites = plan
        .provenance
        .iter()
        .find(|(f, _)| f.key == key && (slot.is_empty() || f.slot == slot))
        .map(|(_, s)| vec![s.clone()])
        .unwrap_or_default();
    Diagnostic {
        category: "APP-DEV".into(),
        message,
        key: key.into(),
        slot: slot.into(),
        sites,
    }
}

const PROTOS: [Protocol; 5] = [
    Protocol::Http,
    Protocol::Stream,
    Protocol::Datagram,
    Protocol::Runner,
    Protocol::Turn,
];
const BINDINGS: [Binding; 4] = [
    Binding::Absent,
    Binding::External,
    Binding::Session,
    Binding::Contract,
];

fn kind_tag(k: Kind) -> u8 {
    use Kind as K;
    const KINDS: [Kind; 12] = [
        K::Entry,
        K::LocalProgram,
        K::Local,
        K::Host,
        K::Argument,
        K::ProgramInput,
        K::PrivateEnv,
        K::Link,
        K::Export,
        K::ProgramExport,
        K::Publish,
        K::RouteTool,
    ];
    KINDS
        .iter()
        .position(|&x| x == k)
        .map_or(0, |i| i as u8 + 1)
}
fn pos<T: PartialEq>(xs: &[T], x: &T) -> u8 {
    xs.iter().position(|v| v == x).unwrap() as u8
}

impl SessionPlan {
    pub fn from_checked(
        plan: &CheckedPlan,
        receipts: &BTreeSet<String>,
    ) -> Result<Self, Diagnostic> {
        let mut buf = Vec::new();
        let put_u64 = |b: &mut Vec<u8>, v: u64| b.extend_from_slice(&v.to_le_bytes());
        let put_str = |b: &mut Vec<u8>, s: &str| {
            put_u64(b, s.len() as u64);
            b.extend_from_slice(s.as_bytes());
        };
        buf.extend([
            u8::from(plan.selection.command == Command::Dev),
            u8::from(plan.selection.offline),
            u8::from(plan.selection.disconnected),
        ]);
        put_str(&mut buf, &plan.key);
        for list in [&plan.selected, &plan.own.providers] {
            put_u64(&mut buf, list.len() as u64);
            list.iter().for_each(|s| put_str(&mut buf, s));
        }
        buf.push(u8::from(plan.own.foreground.is_some()));
        if let Some(fg) = &plan.own.foreground {
            put_str(&mut buf, fg);
        }
        put_u64(&mut buf, plan.own.tools.len() as u64);
        for t in &plan.own.tools {
            buf.push(u8::from(t.kind == Kind::RouteTool));
            [&t.peer, &t.selector, &t.key, &t.slot, &t.value]
                .into_iter()
                .for_each(|s| put_str(&mut buf, s));
        }
        put_u64(&mut buf, plan.own.readiness.len() as u64);
        for r in &plan.own.readiness {
            [&r.key, &r.peer, &r.slot, &r.value]
                .into_iter()
                .for_each(|s| put_str(&mut buf, s));
        }
        put_u64(&mut buf, plan.provenance.len() as u64);
        for (f, _) in &plan.provenance {
            buf.push(kind_tag(f.kind));
            [&f.key, &f.slot, &f.package]
                .into_iter()
                .for_each(|s| put_str(&mut buf, s));
        }
        put_u64(&mut buf, plan.connect.bindings.len() as u64);
        for b in &plan.connect.bindings {
            put_str(&mut buf, &b.consumer);
            buf.push(u8::from(b.argv_index.is_some()));
            if let Some(idx) = b.argv_index {
                put_u64(&mut buf, idx);
            }
            [&b.slot, &b.provider, &b.export, &b.address]
                .into_iter()
                .for_each(|s| put_str(&mut buf, s));
            buf.extend([
                pos(&PROTOS, &b.protocol),
                kind_tag(b.delivery),
                u8::from(b.required),
                pos(&BINDINGS, &b.source),
            ]);
        }
        put_u64(&mut buf, plan.connect.exports.len() as u64);
        for e in &plan.connect.exports {
            buf.push(kind_tag(e.kind));
            put_str(&mut buf, &e.key);
            put_str(&mut buf, &e.slot);
            buf.push(pos(&PROTOS, &e.protocol));
            put_str(&mut buf, &e.address);
        }
        put_u64(&mut buf, receipts.len() as u64);
        receipts.iter().for_each(|r| put_str(&mut buf, r));
        let reply = hirsel_core_eval::validate::run_program(
            "hirsel.dev-session-plan.v1",
            include_bytes!(concat!("../../dev-session-plan.", "ir")),
            include_bytes!(concat!("../../dev-session-plan.", "digest")),
            buf,
        )
        .map_err(|e| {
            refusal(
                plan,
                &plan.key,
                "",
                format!("dev session planner failed: {e}"),
            )
        })?;
        decode_session_plan(plan, &reply).ok_or_else(|| {
            refusal(
                plan,
                &plan.key,
                "",
                "malformed dev session plan reply".into(),
            )
        })?
    }
}

fn decode_session_plan(
    plan: &CheckedPlan,
    reply: &[u8],
) -> Option<Result<SessionPlan, Diagnostic>> {
    let mut at = 0usize;
    let byte = |at: &mut usize| -> Option<u8> {
        let v = *reply.get(*at)?;
        *at += 1;
        Some(v)
    };
    let flag = |at: &mut usize| match byte(at)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    let word = |at: &mut usize| -> Option<usize> {
        let v = u64::from_le_bytes(reply.get(*at..*at + 8)?.try_into().ok()?);
        *at += 8;
        usize::try_from(v).ok()
    };
    let text = |at: &mut usize| -> Option<String> {
        let n = word(at)?;
        let s = std::str::from_utf8(reply.get(*at..*at + n)?)
            .ok()?
            .to_owned();
        *at += n;
        Some(s)
    };
    let ep = |at: &mut usize| -> Option<EndpointArg> {
        Some(EndpointArg {
            consumer: text(at)?,
            slot: text(at)?,
            provider: text(at)?,
            export: text(at)?,
            address: text(at)?,
            protocol: *PROTOS.get(byte(at)? as usize)?,
            required: flag(at)?,
            source: *BINDINGS.get(byte(at)? as usize)?,
        })
    };
    match byte(&mut at)? {
        1 => {
            let (key, slot, msg) = (text(&mut at)?, text(&mut at)?, text(&mut at)?);
            (at == reply.len()).then(|| Err(refusal(plan, &key, &slot, msg)))
        }
        0 => {
            let members = (0..word(&mut at)?)
                .map(|_| {
                    let key = text(&mut at)?;
                    let runtime = if flag(&mut at)? {
                        Runtime::Program
                    } else {
                        Runtime::Place
                    };
                    let (package, foreground) = (text(&mut at)?, flag(&mut at)?);
                    let exports = (0..word(&mut at)?)
                        .map(|_| {
                            Some(Export {
                                name: text(&mut at)?,
                                protocol: *PROTOS.get(byte(&mut at)? as usize)?,
                                fixed: text(&mut at)?,
                            })
                        })
                        .collect::<Option<Vec<_>>>()?;
                    let args = (0..word(&mut at)?)
                        .map(|_| Some(ServiceArg::ArgEndpoint(ep(&mut at)?)))
                        .collect::<Option<Vec<_>>>()?;
                    let env = (0..word(&mut at)?)
                        .map(|_| {
                            let name = text(&mut at)?;
                            let v = if flag(&mut at)? {
                                EnvValue::Endpoint(ep(&mut at)?)
                            } else {
                                EnvValue::Clear
                            };
                            Some((name, v))
                        })
                        .collect::<Option<Vec<_>>>()?;
                    let waits = (0..word(&mut at)?)
                        .map(|_| {
                            let peer = text(&mut at)?;
                            let p = if flag(&mut at)? {
                                Predicate::Healthy
                            } else {
                                Predicate::Started
                            };
                            Some((peer, p))
                        })
                        .collect::<Option<Vec<_>>>()?;
                    Some(Member {
                        key,
                        runtime,
                        package,
                        foreground,
                        exports,
                        args,
                        env,
                        waits,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            let tools = (0..word(&mut at)?)
                .map(|_| {
                    Some(Tool {
                        tool: text(&mut at)?,
                        package: text(&mut at)?,
                        input: text(&mut at)?,
                    })
                })
                .collect::<Option<Vec<_>>>()?;
            (at == reply.len()).then_some(Ok(SessionPlan {
                workspace: plan.workspace.clone(),
                app: plan.key.clone(),
                members,
                tools,
                disconnected: plan.selection.disconnected,
            }))
        }
        _ => None,
    }
}

//! Decode the admitted Projection directly from its layout and borrowed evaluator memory.
//! No display, JSON, or guest-provided length controls an unbounded allocation.
use super::{
    ClassOrigin, ClassPolicy, Delegation, Fact, Kind, NetAllowances, PlaceRight, Protocol,
};
use hirsel_core_eval::PureStop;
use hirsel_core_eval::eval_host::{EvalHost, EvalHostCall, EvalHostResult};
use hirsel_core_ids::{
    DefPath,
    launch::{ClassAdmission, ClassFront},
};
use hirsel_core_layout::{
    Scalar, case_of,
    show::{Case, Memory, Node, Part, Show},
};
use serde::{
    Deserialize,
    de::value::{Error, StrDeserializer},
};

#[derive(Clone, Copy, Deserialize)]
pub(super) enum Decision {
    Ship,
    Absent,
    External,
    Session,
    Contract,
    Foreground,
    Provider,
    DeveloperTool,
    Attached,
    Ready,
    Hosted,
    Recipe,
    OptionalRecipe,
    Configuration,
    Route,
}

pub(super) struct Projection {
    pub key: String,
    pub sites: Vec<Option<(String, hirsel_code_admission::app::distribution::SiteKind)>>,
    pub rows: Vec<(Fact, usize, Option<ClassFront>)>,
    pub selected: Vec<String>,
    pub choices: Vec<(usize, Decision)>,
    pub error: String,
    pub first: usize,
    pub second: usize,
}

#[derive(Clone, Copy)]
struct Value<'a> {
    layout: &'a Show,
    mem: &'a dyn Memory,
    id: u32,
    at: u64,
}

impl<'a> Value<'a> {
    fn node(self) -> &'a Node {
        &self.layout.nodes[self.id as usize]
    }
    fn word(self, offset: u64, size: usize) -> u64 {
        let mut bytes = [0; 8];
        self.mem.read(self.at + offset, &mut bytes[..size]);
        u64::from_le_bytes(bytes)
    }
    fn field(self, name: &str) -> Option<Self> {
        let Node::Record { parts, .. } = self.node() else {
            return None;
        };
        let p = parts.iter().find(|p| p.label.as_deref() == Some(name))?;
        Some(self.part(p))
    }
    fn number(self, name: &str) -> Option<u64> {
        let v = self.field(name)?;
        matches!(v.node(), Node::Scalar(Scalar::U64)).then(|| v.word(0, 8))
    }
    fn index(self, name: &str) -> Option<usize> {
        self.number(name)?.try_into().ok()
    }
    fn string(self) -> Option<String> {
        if !matches!(self.node(), Node::Str) {
            return None;
        }
        let len = usize::try_from(self.word(8, 8)).ok()?;
        if len > 65536 {
            return None;
        }
        let mut bytes = vec![0; len];
        if len != 0 {
            self.mem.read(self.word(0, 8), &mut bytes);
        }
        String::from_utf8(bytes).ok()
    }
    fn text(self, name: &str) -> Option<String> {
        self.field(name)?.string()
    }
    fn boolean(self, name: &str) -> Option<bool> {
        let v = self.field(name)?;
        matches!(v.node(), Node::Scalar(Scalar::Bool)).then(|| v.word(0, 1) != 0)
    }
    fn u32(self, name: &str) -> Option<u32> {
        let v = self.field(name)?;
        matches!(v.node(), Node::Scalar(Scalar::U32)).then(|| v.word(0, 4) as u32)
    }
    fn case(self) -> Option<&'a Case> {
        let Node::Variant { tag, cases } = self.node() else {
            return None;
        };
        let i = tag
            .as_ref()
            .map_or(0, |t| case_of(t, self.word(t.offset, t.width as usize)));
        cases.get(i as usize)
    }
    fn variant<T: for<'de> Deserialize<'de>>(self, name: &str) -> Option<T> {
        self.field(name)?.tag()
    }
    fn tag<T: for<'de> Deserialize<'de>>(self) -> Option<T> {
        let case = self.case()?;
        T::deserialize(StrDeserializer::<Error>::new(&case.name)).ok()
    }
    fn part(self, p: &Part) -> Self {
        Self {
            id: p.node,
            at: self.at + p.offset,
            ..self
        }
    }
    fn optional<T>(self, name: &str, read: impl FnOnce(Self) -> Option<T>) -> Option<Option<T>> {
        let v = self.field(name)?;
        let case = v.case()?;
        match (case.name.as_str(), case.parts.as_slice()) {
            ("None", []) => Some(None),
            ("Some", [part]) => Some(Some(read(v.part(part))?)),
            _ => None,
        }
    }
    fn class_policy(self) -> Option<ClassPolicy> {
        Some(ClassPolicy {
            children: self.number("children")?,
            memory: self.number("memory")?,
            retire: self.variant("retire")?,
            room: self.variant("room")?,
            fork: self.boolean("fork")?,
            origin: self.optional("origin", |v| {
                let case = v.case()?;
                let ("Suffix", [part]) = (case.name.as_str(), case.parts.as_slice()) else {
                    return None;
                };
                Some(ClassOrigin::Suffix(v.part(part).string()?))
            })?,
            asset_bytes: self.number("asset_bytes")?,
            delegation: self.optional("delegation", |v| {
                let mut rights = v.list("rights", Self::tag::<PlaceRight>)?;
                rights.sort_unstable();
                Some(Delegation {
                    rights,
                    depth: v.u32("depth")?,
                    births: v.u32("births")?,
                    retained_bytes: v.number("retained_bytes")?,
                    templates: v.u32("templates")?,
                    builds: v.u32("builds")?,
                })
            })?,
            net_allowances: self.optional("net_allowances", |v| {
                Some(NetAllowances {
                    tcp_kernel_bytes: v.number("tcp_kernel_bytes")?,
                    udp_kernel_bytes: v.number("udp_kernel_bytes")?,
                    busy_poll_us: v.u32("busy_poll_us")?,
                    hw_timestamps: v.boolean("hw_timestamps")?,
                })
            })?,
        })
    }
    fn list<T>(self, name: &str, read: impl Fn(Self) -> Option<T>) -> Option<Vec<T>> {
        let v = self.field(name)?;
        let Node::List { element, stride } = v.node() else {
            return None;
        };
        let data = v.word(0, 8);
        let len = v.word(8, 8);
        if len > 16384 {
            return None;
        }
        (0..len)
            .map(|i| {
                read(Self {
                    id: *element,
                    at: data + i * stride,
                    ..self
                })
            })
            .collect()
    }
    fn row(self) -> Option<(Fact, usize, Option<ClassFront>)> {
        let kind = self.variant::<Kind>("kind")?;
        let class_policy = self.optional("class_policy", Self::class_policy)?;
        if (kind == Kind::Class) != class_policy.is_some() {
            return None;
        }
        Some((
            Fact {
                address: self.text("address")?,
                class_policy,
                program: self.boolean("program")?,
                kind,
                key: self.text("key")?,
                package: self.text("package")?,
                slot: self.text("slot")?,
                value: self.text("value")?,
                peer: self.text("peer")?,
                selector: self.text("selector")?,
                protocol: self.variant::<Protocol>("protocol")?,
                required: self.boolean("required")?,
                amount: self.number("amount")?,
                publications: self.number("publications")?,
            },
            self.index("origin")?,
            self.optional("class_front", |v| {
                let ceiling = v.case()?;
                let [part] = ceiling.parts.as_slice() else {
                    return None;
                };
                let v = v.part(part);
                let admission = v.field("admission")?;
                let case = admission.case()?;
                let admission = match (case.name.as_str(), case.parts.as_slice()) {
                    ("ByHub", [part]) => ClassAdmission::ByHub(admission.part(part).string()?),
                    ("ChildManaged", []) => ClassAdmission::ChildManaged,
                    _ => return None,
                };
                let surface = v.text("surface")?;
                let path = v.text("path")?;
                let origins = v.list("origins", Self::string)?;
                let wake = v.boolean("wake")?;
                Some(match ceiling.name.as_str() {
                    "WireCeiling" => ClassFront::WireOnly {
                        surface,
                        path,
                        origins,
                        wake,
                        admission,
                    },
                    "BrowserCeiling" if matches!(admission, ClassAdmission::ByHub(_)) => {
                        ClassFront::BrowserAssets {
                            surface,
                            path,
                            origins,
                            wake,
                            admission,
                        }
                    }
                    _ => return None,
                })
            })?,
        ))
    }
    fn projection(self) -> Option<Projection> {
        Some(Projection {
            key: self.text("key")?,
            sites: self.list("rows", |v| {
                v.optional("site_slot", |slot| {
                    Some((slot.text("key")?, slot.variant("kind")?))
                })
            })?,
            rows: self.list("rows", Self::row)?,
            selected: self.list("selected", Self::string)?,
            choices: self.list("choices", |v| {
                Some((v.index("index")?, v.variant("decision")?))
            })?,
            error: self.text("error")?,
            first: self.index("first")?,
            second: self.index("second")?,
        })
    }
}

pub(super) struct Sink {
    pub def: DefPath,
    pub result: Option<Projection>,
}

impl EvalHost for Sink {
    fn handles(&self, def: &DefPath) -> bool {
        self.def == *def
    }
    fn call(&mut self, call: &EvalHostCall<'_>) -> Result<(EvalHostResult, u64), PureStop> {
        if *call.def != self.def || self.result.is_some() {
            return Err(PureStop::WorldOperation);
        }
        let (layout, base, mem) = call.show_arg(0);
        let v = Value {
            layout: &layout,
            mem: &mem,
            id: layout.root,
            at: base + layout.offset,
        };
        self.result = Some(v.projection().ok_or(PureStop::WorldOperation)?);
        Ok((EvalHostResult::Unit, 0))
    }
}

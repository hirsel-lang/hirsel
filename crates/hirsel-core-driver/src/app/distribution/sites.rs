use super::{Output, Result};
use crate::app::Fact;
use hirsel_data::quote;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SiteKind {
    OneHost,
    Wildcard,
    Location,
}

impl SiteKind {
    fn name(self) -> &'static str {
        match self {
            Self::OneHost => "origin",
            Self::Wildcard => "suffix",
            Self::Location => "region",
        }
    }
    fn constructor(self) -> &'static str {
        match self {
            Self::OneHost => "OneHost",
            Self::Wildcard => "Wildcard",
            Self::Location => "Location",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct SiteSlot {
    pub kind: SiteKind,
    pub consumers: BTreeSet<String>,
}

#[derive(Default, Debug)]
pub struct SiteBindings(BTreeMap<String, (SiteKind, String)>);

impl SiteBindings {
    pub fn parse(settings: &[String]) -> Result<Self> {
        let mut values = BTreeMap::new();
        for setting in settings {
            let (path, value) = setting.split_once('=').ok_or("expected site assignment")?;
            let Some((kind, key)) = path.strip_prefix("deploy.").and_then(|s| s.split_once('.'))
            else {
                return Err("invalid site assignment".into());
            };
            let kind = match kind {
                "origin" => SiteKind::OneHost,
                "suffix" => SiteKind::Wildcard,
                "region" => SiteKind::Location,
                _ => return Err("unknown site kind".into()),
            };
            let value = match kind {
                SiteKind::Location
                    if !value.is_empty()
                        && value.len() <= 128
                        && !value.contains(['\n', '\r', '\u{2028}', '\u{2029}']) =>
                {
                    value.to_owned()
                }
                SiteKind::OneHost if !value.contains('*') && !value.is_empty() => {
                    value.to_ascii_lowercase()
                }
                SiteKind::Wildcard if value.starts_with("*.") => value.to_ascii_lowercase(),
                _ => return Err(format!("invalid {path}")),
            };
            if values.insert(key.to_owned(), (kind, value)).is_some() {
                return Err(format!("duplicate site assignment {key}"));
            }
        }
        Ok(Self(values))
    }
    pub(in crate::app) fn register(
        &self,
        slots: &mut BTreeMap<String, SiteSlot>,
        key: String,
        kind: SiteKind,
        row: &Fact,
    ) -> Result<()> {
        if key.is_empty()
            || key.len() > 58
            || !key
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            || key.ends_with('-')
        {
            return Err("invalid site key".into());
        }
        let entry = slots.entry(key.clone()).or_insert_with(|| SiteSlot {
            kind,
            consumers: BTreeSet::new(),
        });
        if entry.kind != kind {
            return Err(format!("conflicting site kinds for {key}"));
        }
        entry.consumers.insert(row.key.clone());
        Ok(())
    }
    pub(in crate::app) fn check(
        &self,
        slots: &BTreeMap<String, SiteSlot>,
        unresolved: &mut Vec<String>,
    ) -> Result<()> {
        for (key, (kind, _)) in &self.0 {
            if !slots.get(key).is_some_and(|s| s.kind == *kind) {
                return Err(format!("unknown deploy.{}.{key}", kind.name()));
            }
        }
        for (key, slot) in slots {
            if !self.0.contains_key(key) {
                unresolved.push(format!("deploy.{}.{key}", slot.kind.name()))
            }
        }
        Ok(())
    }
    pub(in crate::app) fn source(&self) -> String {
        self.0.iter().map(|(key,(kind,value))|format!("std.app.SiteValue(slot: std.app.SiteSlot(key: {}, kind: std.app.{}), value: {})",quote(key),kind.constructor(),quote(value))).collect::<Vec<_>>().join(",")
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Output::default();
        out.number(1);
        out.sorted(self.0.iter().map(|(key, (kind, value))| {
            let mut item = Output::default();
            item.text(key);
            item.number(*kind as u64);
            item.text(value);
            item.0
        }));
        out.0
    }
}
impl SiteBindings {
    pub fn settings(&self) -> Vec<String> {
        self.0
            .iter()
            .map(|(key, (kind, value))| format!("deploy.{}.{key}={value}", kind.name()))
            .collect()
    }
    pub fn inherit(
        &mut self,
        bytes: &[u8],
        sites: &BTreeMap<String, SiteSlot>,
    ) -> Result<Vec<String>> {
        let mut input = super::Input(bytes);
        input.version()?;
        let mut previous = Vec::new();
        for _ in 0..input.count(65536)? {
            let key = input.text()?;
            let kind = match input.number()? {
                0 => "origin",
                1 => "suffix",
                2 => "region",
                _ => return Err("unknown previous site kind".into()),
            };
            previous.push(format!("deploy.{kind}.{key}={}", input.text()?));
        }
        let decoded = Self::parse(&previous)?;
        if decoded.encode() != bytes {
            return Err("noncanonical prior bindings".into());
        }
        let mut carried = Vec::new();
        for (key, (kind, value)) in decoded.0 {
            if !self.0.contains_key(&key) && sites.get(&key).is_some_and(|s| s.kind == kind) {
                carried.push(key.clone());
                self.0.insert(key, (kind, value));
            }
        }
        Ok(carried)
    }
}

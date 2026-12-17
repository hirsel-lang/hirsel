use super::*;
use crate::call::{Entry, catalog, session::Cancel};
use hirsel_cli_args::McpOption;
use std::collections::BTreeMap;
use std::sync::Mutex;

pub(in crate::call) struct Session {
    host: Mutex<Target>,
    grant: AppGrant,
    entries: BTreeMap<String, (AppSelection, PermissionOffer)>,
}

impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(host) = self.host.get_mut() {
            let _ = ask(host, Ask::AppEnd(self.grant.clone()));
        }
    }
}

impl Session {
    pub(in crate::call) fn open(
        options: Vec<McpOption>,
    ) -> Result<(Option<Self>, Vec<Entry>), Error> {
        let mut tenant = None;
        let mut alias = None;
        let mut member = None;
        let mut context = None;
        let mut allowed = Vec::new();
        for option in options {
            match option{
                McpOption::Instance(s)=>alias=Some(s),
                McpOption::AppTenant(s)=>tenant=Some(s),
                McpOption::DevMember(s)=>member=Some(s),
                McpOption::Context(s)=>context=Some(s),
                McpOption::DriveAllow(s)=>allowed.push(s),
                _=>return Err("installed MCP takes only --instance, --tenant, --member, --context and exact --allow selections".into())
            }
        }
        let member = Member {
            tenant: tenant.ok_or("expected --tenant")?,
            alias: alias.ok_or("expected --instance")?,
            member: member.ok_or("expected --member")?,
            context,
        };
        let host = Target::resolve(member.context.as_deref())?;
        let authority = host.authority()?;
        let page = member.current(&host)?;
        let mut entries = BTreeMap::new();
        for arg in allowed {
            let (selection, offer) = approved(&page, authority, &arg)?;
            let path = hirsel_sdk::ExportKey::from_identity(&selection.identity)?.to_string();
            if entries.insert(path, (selection, offer.clone())).is_some() {
                return Err("select only one exact binding per MCP entry".into());
            }
        }
        if entries.is_empty() {
            return Ok((None, Vec::new()));
        }
        let selections = entries.values().map(|(s, _)| s.clone()).collect::<Vec<_>>();
        let grant = start(&host, &selections)?;
        let session = Self {
            host: Mutex::new(host),
            grant,
            entries,
        };
        let mut exposed = Vec::new();
        for (selection, offer) in session.entries.values() {
            let (args, result) = schemas(
                &*session.host.lock().map_err(|_| "App session closed")?,
                &session.grant,
                &page,
                selection,
                offer,
            )?;
            let kind = match offer.kind {
                Kind::Compute => catalog::Kind::Compute,
                Kind::Query => catalog::Kind::Query,
                Kind::Transact => catalog::Kind::Transact,
                _ => return Err("unsupported App tool".into()),
            };
            let recovery = match offer.recovery {
                None => None,
                Some(Recovery::Recovered) => Some(hirsel_sdk::Recovery::Recovered),
                Some(Recovery::Unrecovered) => Some(hirsel_sdk::Recovery::Unrecovered),
                _ => return Err("unsupported App recovery".into()),
            };
            exposed.push(Entry {
                key: hirsel_sdk::ExportKey::from_identity(&selection.identity)?,
                kind,
                identity: selection.identity.clone(),
                args,
                result,
                args_fp: offer.args_fp.to_string(),
                result_fp: offer.result_fp.to_string(),
                recovery,
                slots: Vec::new(),
                retention: None,
                room: None,
                event: None,
            });
        }
        Ok((Some(session), exposed))
    }

    pub(in crate::call) fn send(
        &self,
        entry: &Entry,
        args: Vec<u8>,
        cancel: &Cancel,
    ) -> Result<Value, Error> {
        let (selection, offer) = self
            .entries
            .get(&entry.path())
            .ok_or("unapproved App entry")?;
        let host = self.host.lock().map_err(|_| "App session closed")?;
        if cancel.cancelled() {
            return Err("cancelled".into());
        }
        let operation = random::<16>()?;
        let journal = journal::Calls::open(host.authority()?)?;
        let intent = app::Intent {
            grant: self.grant.clone(),
            selection: selection.clone(),
            args,
        };
        invoke(&host, journal, operation, intent, offer, &entry.result)
    }
}

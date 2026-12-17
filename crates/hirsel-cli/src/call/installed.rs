use super::{Error, Schema, random};
use hirsel_cli_args::{CallOption as Opt, Request};
use hirsel_cli_launcher::{
    launcher::session::Wire,
    operator::{
        Answer, AppConsentEdit, AppGrant, AppHostedCaller, AppPermissions, AppSelection, Ask, Class,
    },
    operator_cli::context::Target,
};
use hirsel_core_driver::app::distribution::{
    PermissionKind as Kind, PermissionOffer, PermissionRecovery as Recovery,
};
use hirsel_core_ids::hex;
use hirsel_sdk::app::{self, Binding, CallError};
use serde_json::{Value, json};
use std::time::{SystemTime, UNIX_EPOCH};
mod drive;
mod journal;
pub(super) use drive::Session;
mod reply;

fn ask(host: &Target, question: Ask) -> Result<Answer, Error> {
    match host.exchange(host.authority()?, &question)? {
        Answer::Error(class, detail) => {
            Err(hirsel_cli_output::Failure::authority(class, detail).into())
        }
        answer => Ok(answer),
    }
}

fn binding(offer: &PermissionOffer) -> (&str, Binding<'_>) {
    (
        &offer.member,
        Binding {
            key: &offer.key,
            interface: &offer.interface,
            identity: &offer.identity,
        },
    )
}

fn approved<'a>(
    page: &'a AppPermissions,
    authority: u128,
    text: &str,
) -> Result<(AppSelection, &'a PermissionOffer), Error> {
    let bytes = text
        .strip_prefix(&format!("{authority:032x}/"))
        .and_then(hex::decode)
        .ok_or("selection requires the exact authority and binding from --list")?;
    let selection = AppSelection::decode(&bytes)?;
    if selection.scope != page.scope || selection.encode() != bytes {
        return Err("stale or foreign application selection".into());
    }
    let wanted = Binding {
        key: &selection.key,
        interface: &selection.interface,
        identity: &selection.identity,
    };
    let offer = app::select_offer(&page.scope.member, &page.projection.offers, wanted, binding)
        .map_err(|e| format!("invalid App selection: {e:?}"))?;
    contract(offer)?;
    Ok((selection, offer))
}

fn hosted_place(text: &str) -> Result<(&str, u64), Error> {
    let bad = "--hosted-caller requires PLACE@BIRTH";
    let (place, birth) = text.split_once('@').ok_or(bad)?;
    let place = hirsel_cli_launcher::launcher::place_key(place).ok_or(bad)?;
    if !birth.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad.into());
    }
    Ok((place, birth.parse().map_err(|_| bad)?))
}

// Platform binds the hosted caller to the grant, including on consent replay.
fn caller_matches(grant: &AppGrant, hosted: Option<&AppHostedCaller>) -> bool {
    const DOMAIN: &str = "hirsel.app-hosted.v1";
    match hosted {
        Some(caller) => grant.caller == (DOMAIN.to_owned(), caller.clone()).encode(),
        None => !grant.caller.starts_with(&DOMAIN.to_owned().encode()),
    }
}

fn prepare_consent(
    journal: &journal::Calls,
    operation: app::Id,
    selections: &[AppSelection],
    hosted: Option<&AppHostedCaller>,
    exchange: &mut impl FnMut(Ask) -> Result<Answer, Error>,
) -> Result<(AppGrant, AppConsentEdit), Error> {
    if let Some((grant, edit)) = journal.consent(operation)? {
        if edit.selections != selections || !caller_matches(&grant, hosted) {
            return Err(
                "ConflictClass: application operation belongs to a different caller or selection"
                    .into(),
            );
        }
        return Ok((grant, edit));
    }
    let until_ms = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?
        .checked_add(300_000)
        .ok_or("session deadline overflow")?;
    let session = match hosted {
        Some(caller) => Ask::AppHostedSession(caller.clone(), until_ms),
        None => Ask::AppSession(until_ms),
    };
    let Answer::AppGrant(grant) = exchange(session)? else {
        return Err("missing App session".into());
    };
    if !caller_matches(&grant, hosted) {
        return Err("App session belongs to a different caller".into());
    }
    let prepared = (|| -> Result<AppConsentEdit, Error> {
        let Answer::AppConsent(initial) = exchange(Ask::AppConsent(grant.clone()))? else {
            return Err("missing App consent".into());
        };
        if initial.revision != 0 || !initial.sets.is_empty() || grant.until_ms != until_ms {
            return Err("expected an empty new session".into());
        }
        let edit = AppConsentEdit {
            edit: random::<16>()?.to_vec(),
            expected: initial.revision,
            set: random::<16>()?.to_vec(),
            selections: selections.to_vec(),
        };
        journal.save_consent(operation, &grant, &edit)?;
        Ok(edit)
    })();
    match prepared {
        Ok(edit) => Ok((grant, edit)),
        Err(e) => {
            let _ = exchange(Ask::AppEnd(grant));
            Err(e)
        }
    }
}

fn open_session(
    journal: &journal::Calls,
    operation: app::Id,
    selections: &[AppSelection],
    hosted: Option<&AppHostedCaller>,
    mut exchange: impl FnMut(Ask) -> Result<Answer, Error>,
) -> Result<AppGrant, Error> {
    let (grant, edit) = prepare_consent(journal, operation, selections, hosted, &mut exchange)?;
    let set = edit.set.clone();
    let answer = exchange(Ask::AppConsentEdit(grant.clone(), edit))?;
    let consent = (|| -> Result<(), Error> {
        if !matches!(answer, Answer::AppConsentEdited(1)) {
            return Err("unexpected consent revision".into());
        }
        let Answer::AppConsent(current) = exchange(Ask::AppConsent(grant.clone()))? else {
            return Err("missing App consent readback".into());
        };
        let [saved] = current.sets.as_slice() else {
            return Err("expected one App consent set".into());
        };
        let ordered = |rows: &[AppSelection]| {
            let mut keys = rows.iter().map(Wire::encode).collect::<Vec<_>>();
            keys.sort_unstable();
            keys
        };
        if current.revision != 1
            || saved.set != set
            || saved.selections.len() != selections.len()
            || ordered(&saved.selections) != ordered(selections)
        {
            return Err("App consent readback differs from the approved selections".into());
        }
        Ok(())
    })();
    if let Err(e) = consent {
        let _ = exchange(Ask::AppEnd(grant));
        return Err(e);
    }
    Ok(grant)
}

fn consent_hosted(
    journal: &journal::Calls,
    operation: app::Id,
    selection: AppSelection,
    (place, birth): (&str, u64),
    exchange: impl FnMut(Ask) -> Result<Answer, Error>,
) -> Result<Value, Error> {
    let caller = AppHostedCaller {
        install_id: selection.scope.install_id.clone(),
        place: place.into(),
        birth,
    };
    let grant = open_session(journal, operation, &[selection], Some(&caller), exchange)?;
    // The serving Place owns issuance. Leave its bounded session live after readback.
    Ok(json!({"place": place, "birth": birth.to_string(), "until_ms": grant.until_ms.to_string()}))
}

fn schemas(
    host: &Target,
    grant: &AppGrant,
    page: &AppPermissions,
    selection: &AppSelection,
    offer: &PermissionOffer,
) -> Result<(Schema, Schema), Error> {
    let Answer::AppSchema(schema) = ask(host, Ask::AppSchema(grant.clone(), selection.clone()))?
    else {
        return Err("missing approved App schema".into());
    };
    if schema.selection != *selection
        || schema.offer != *offer
        || schema.member != page.projection.member
        || schema.member.executable.len() != 32
    {
        return Err("schema differs from approved App operation".into());
    }
    codecs(offer, &schema.args, &schema.result)
}

fn contract(offer: &PermissionOffer) -> Result<hirsel_sdk::ExportContract<'_>, Error> {
    use hirsel_sdk::{EntryKind, ExportContract};
    let (kind, recovery) = match (offer.kind, offer.recovery) {
        (Kind::Compute, None) => (EntryKind::Compute, None),
        (Kind::Query, None) => (EntryKind::Query, None),
        (Kind::Transact, Some(Recovery::Recovered)) => {
            (EntryKind::Transact, Some(hirsel_sdk::Recovery::Recovered))
        }
        (Kind::Transact, Some(Recovery::Unrecovered)) => {
            (EntryKind::Transact, Some(hirsel_sdk::Recovery::Unrecovered))
        }
        _ => return Err("unsupported App permission kind or recovery".into()),
    };
    Ok(ExportContract {
        identity: &offer.identity,
        kind,
        recovery,
        args_fp: offer.args_fp,
        result_fp: offer.result_fp,
        reply_max: offer.reply_max,
    })
}

fn codecs(offer: &PermissionOffer, args: &[u8], result: &[u8]) -> Result<(Schema, Schema), Error> {
    let (args, binding) = contract(offer)?.read_schema(args, result)?;
    if !binding.slots().is_empty() {
        return Err("installed App queries require a slot-free declaration".into());
    }
    Ok((args, binding.result().clone()))
}

fn call_answer(answer: Answer) -> Result<app::Answer, CallError<Error>> {
    match answer {
        Answer::AppRequest(id) => Ok(app::Answer::AppRequestAnswer(id)),
        Answer::AppResult(raw) => Ok(app::Answer::AppResultAnswer(raw)),
        Answer::Error(Class::Conflict, _) => Err(CallError::ConflictClass),
        Answer::Error(class, detail) => Err(CallError::Refused(
            hirsel_cli_output::Failure::authority(class, detail).into(),
        )),
        _ => Err(CallError::InvalidAnswer),
    }
}

fn invoke(
    host: &Target,
    mut journal: journal::Calls,
    operation: app::Id,
    intent: app::Intent<AppGrant, AppSelection>,
    offer: &PermissionOffer,
    result: &Schema,
) -> Result<Value, Error> {
    if intent.args.len() as u64 > offer.args_max {
        return Err("App arguments exceed approved size".into());
    }
    let mut dispatched = None;
    let authority = host.authority()?;
    let raw = app::call(
        &mut journal,
        |question| {
            let request = match question {
                app::Ask::AppIssueAsk(g, op, s, a) => {
                    Ask::AppIssue(g.clone(), op.to_vec(), s.clone(), a.to_vec())
                }
                app::Ask::AppDispatchAsk(g, s, r, a) => {
                    dispatched = Some(r);
                    Ask::AppDispatch(g.clone(), s.clone(), r.to_vec(), a.to_vec())
                }
            };
            let reply = host
                .exchange(authority, &request)
                .map_err(|why| CallError::Uncertain(why.into()))?;
            call_answer(reply)
        },
        operation,
        &intent,
    )
    .map_err(|e| {
        format!(
            "App call {} could not be confirmed: {e:?}",
            hex::encode(&operation)
        )
    })?;
    reply::result(
        &raw,
        offer,
        dispatched.ok_or("missing issued App request")?,
        result,
    )
}
struct Member {
    tenant: String,
    alias: String,
    member: String,
    context: Option<String>,
}

impl Member {
    fn selection_error(&self, why: impl std::fmt::Display) -> Error {
        let mut argv = vec![
            "hirsel".into(),
            "call".into(),
            "--instance".into(),
            self.alias.clone(),
            "--tenant".into(),
            self.tenant.clone(),
            "--member".into(),
            self.member.clone(),
        ];
        if let Some(context) = &self.context {
            argv.extend(["--context".into(), context.clone()]);
        }
        argv.push("--list".into());
        format!(
            "{why}\nRun {}\nReview the offer and pass its complete selection to --allow.",
            hirsel_cli_output::shell_words(&argv)
        )
        .into()
    }

    fn current(&self, host: &Target) -> Result<AppPermissions, Error> {
        let ask = Ask::AppPermissions(self.tenant.clone(), self.alias.clone(), self.member.clone());
        let reply = host.exchange(host.authority()?, &ask)?;
        match reply {
            Answer::AppPermissions(Some(page)) => {
                self.check(&page)?;
                Ok(page)
            }
            Answer::AppPermissions(None) => Err("no current authorized App member".into()),
            Answer::Error(class, detail) => {
                Err(hirsel_cli_output::Failure::authority(class, detail).into())
            }
            _ => Err("unexpected App permission response".into()),
        }
    }

    fn check(&self, page: &AppPermissions) -> Result<(), Error> {
        let scope = &page.scope;
        let projection = &page.projection;
        if page.version != 1
            || projection.version != 1
            || scope.tenant != self.tenant
            || scope.alias != self.alias
            || scope.member != self.member
            || scope.install_id.len() != 16
            || scope.revision.len() != 32
            || scope.root.len() != 32
            || scope.digest.len() != 32
            || scope.digest != projection.digest
            || projection.member.member != self.member
            || projection.offers.len() > 64
            || projection.offers.iter().any(|o| o.member != self.member)
        {
            return Err("invalid or mismatched App permission projection".into());
        }
        Ok(())
    }
}

fn describe(authority: u128, page: AppPermissions) -> Result<Value, Error> {
    let scope = &page.scope;
    let offers=page.projection.offers.iter().map(|offer|{
        let selection = AppSelection {
            scope: scope.clone(),
            key: offer.key.clone(),
            interface: offer.interface.clone(),
            identity: offer.identity.clone(),
        };
        app::select_offer(&scope.member,&page.projection.offers,binding(offer).1,binding).map_err(|why|format!("invalid App projection: {why:?}"))?;
        let path=hirsel_sdk::ExportKey::from_identity(&selection.identity)?.to_string();
        Ok::<_,Error>(json!({
            "selection":format!("{authority:032x}/{}",hex::encode(&selection.encode())),"entry":path,
            "key":offer.key, "interface":offer.interface,"identity":hex::encode(&offer.identity),
            "kind":offer.kind,"recovery":offer.recovery,
            "args_fp":offer.args_fp.to_string(),"result_fp":offer.result_fp.to_string(),
            "args_max":offer.args_max,"reply_max":offer.reply_max,"review":offer.review,
        }))
    }).collect::<Result<Vec<_>,_>>()?;
    Ok(json!({
        "version":page.version,"authority":format!("{authority:032x}"),
        "tenant":scope.tenant,"alias":scope.alias,"member":scope.member,
        "installation":hex::encode(&scope.install_id), "revision":hex::encode(&scope.revision),
        "root":format!("sha256:{}",hex::encode(&scope.root)),
        "release":scope.release.as_ref().map(|r| json!({"name":r.scoped_name,"version":r.version,
            "mapping":hex::encode(&r.mapping),"lineage":hex::encode(&r.lineage)})),
        "birth":scope.birth.to_string(),"activation":scope.activation.to_string(),
        "generation":scope.generation.to_string(),"digest":hex::encode(&scope.digest),
        "offers":offers,
    }))
}

pub(crate) fn run(req: Request<Opt>) -> Result<i32, Error> {
    let mut tenant = None;
    let mut alias = None;
    let mut member = None;
    let mut context = None;
    let mut listing = false;
    let mut allow = None;
    let mut hosted = None;
    let mut id = None;
    for option in req.options {
        match option {
            Opt::Instance(value) => alias = Some(value),
            Opt::AppTenant(value) => tenant = Some(value),
            Opt::DevMember(value) => member = Some(value),
            Opt::Context(value) => context = Some(value),
            Opt::CallList => listing = true,
            Opt::AppAllow(value) => allow = Some(value),
            Opt::HostedCaller(value) => hosted = Some(value),
            Opt::RequestId(value) => id = Some(value),
            _ => {
                return Err(
                    "installed App calls take no server, URL, Place credential or stream options"
                        .into(),
                );
            }
        }
    }
    let nonempty = |s: &String| !s.is_empty();
    let member = Member {
        tenant: tenant.filter(nonempty).ok_or("expected --tenant")?,
        alias: alias.filter(nonempty).ok_or("expected --instance")?,
        member: member.filter(nonempty).ok_or("expected --member")?,
        context,
    };
    let valid = match (listing, allow.is_some(), hosted.is_some()) {
        (true, false, false) => id.is_none() && req.arguments.is_empty(),
        (false, true, true) => req.arguments.is_empty(),
        (false, true, false) => !req.arguments.is_empty(),
        _ => false,
    };
    if req.positional.is_some() || !valid {
        return Err(member.selection_error(
            "select --list, --allow SELECTION -- ENTRY [--FLAG VALUE...] or --allow SELECTION --hosted-caller PLACE@BIRTH",
        ));
    }
    let hosted = hosted.as_deref().map(hosted_place).transpose()?;
    let host = Target::resolve(member.context.as_deref())?;
    let authority = host.authority()?;
    let page = member.current(&host)?;
    if listing {
        println!("{}", describe(authority, page)?);
        return Ok(0);
    }
    let (selection, offer) = approved(&page, authority, allow.as_deref().unwrap())
        .map_err(|why| member.selection_error(why))?;
    if let Some(entry) = req.arguments.first()
        && *entry != hirsel_sdk::ExportKey::from_identity(&selection.identity)?.to_string()
    {
        return Err(member.selection_error("entry differs from the selected App offer"));
    }
    let operation = match id {
        Some(id) => hex::decode(&id)
            .and_then(|b| b.try_into().ok())
            .ok_or("--request-id requires exactly 32 hexadecimal digits")?,
        None => random::<16>()?,
    };
    let journal = journal::Calls::open(authority)?;
    eprintln!("App operation {}", hex::encode(&operation));
    if let Some(caller) = hosted {
        let receipt = consent_hosted(&journal, operation, selection, caller, |question| {
            ask(&host, question)
        })?;
        println!("{receipt}");
        return Ok(0);
    }
    let saved = journal.resume(operation, &selection)?;
    let fresh = saved.is_none();
    let grant = match saved {
        Some(g) if caller_matches(&g, None) => g,
        Some(_) => return Err("ConflictClass: expected an operator call".into()),
        None => open_session(
            &journal,
            operation,
            std::slice::from_ref(&selection),
            None,
            |question| ask(&host, question),
        )?,
    };
    let prepare = (|| -> Result<_, Error> {
        let (args, result) = schemas(&host, &grant, &page, &selection, offer)?;
        let bytes = super::arguments(&args, &req.arguments[1..])?;
        if bytes.len() as u64 > offer.args_max {
            return Err("App arguments exceed approved size".into());
        }
        Ok((bytes, result))
    })();
    let (args, result) = match prepare {
        Ok(pair) => pair,
        Err(e) => {
            if fresh {
                let _ = ask(&host, Ask::AppEnd(grant));
            }
            return Err(e);
        }
    };
    let outcome = invoke(
        &host,
        journal,
        operation,
        app::Intent {
            grant: grant.clone(),
            selection,
            args,
        },
        offer,
        &result,
    )?;
    println!("{outcome}");
    if !matches!(ask(&host, Ask::AppEnd(grant))?, Answer::AppAccepted) {
        return Err("could not confirm App session end".into());
    }
    Ok(
        if matches!(outcome["tag"].as_str(), Some("Returned" | "Cut")) {
            0
        } else {
            1
        },
    )
}

#[cfg(test)]
mod tests;

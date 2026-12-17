use super::{Error, Schema, random};
use hirsel_cli_args::{CallOption as Opt, Request};
use hirsel_cli_launcher::{
    launcher::session::Wire,
    operator::{Answer, AppConsentEdit, AppGrant, AppPermissions, AppSelection, Ask, Class},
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

fn prepare_consent(
    journal: &journal::Calls,
    operation: app::Id,
    selections: &[AppSelection],
    exchange: &mut impl FnMut(Ask) -> Result<Answer, Error>,
) -> Result<(AppGrant, AppConsentEdit), Error> {
    if let Some((grant, edit)) = journal.consent(operation)? {
        if edit.selections != selections {
            return Err(
                "ConflictClass: application operation belongs to a different selection".into(),
            );
        }
        return Ok((grant, edit));
    }
    let until_ms = u64::try_from(SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis())?
        .checked_add(300_000)
        .ok_or("session deadline overflow")?;
    let Answer::AppGrant(grant) = exchange(Ask::AppSession(until_ms))? else {
        return Err("missing App session".into());
    };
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
    mut exchange: impl FnMut(Ask) -> Result<Answer, Error>,
) -> Result<AppGrant, Error> {
    let (grant, edit) = prepare_consent(journal, operation, selections, &mut exchange)?;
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
    let mut id = None;
    for option in req.options {
        match option {
            Opt::Instance(value) => alias = Some(value),
            Opt::AppTenant(value) => tenant = Some(value),
            Opt::DevMember(value) => member = Some(value),
            Opt::Context(value) => context = Some(value),
            Opt::CallList => listing = true,
            Opt::AppAllow(value) => allow = Some(value),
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
    if req.positional.is_some()
        || (listing && (allow.is_some() || id.is_some() || !req.arguments.is_empty()))
        || (!listing && (allow.is_none() || req.arguments.is_empty()))
    {
        return Err(member.selection_error(
            "select either --list or --allow SELECTION -- ENTRY [--FLAG VALUE...]",
        ));
    }
    let host = Target::resolve(member.context.as_deref())?;
    let authority = host.authority()?;
    let page = member.current(&host)?;
    if listing {
        println!("{}", describe(authority, page)?);
        return Ok(0);
    }
    let (selection, offer) = approved(&page, authority, allow.as_deref().unwrap())
        .map_err(|why| member.selection_error(why))?;
    let path = hirsel_sdk::ExportKey::from_identity(&selection.identity)?.to_string();
    if req.arguments[0] != path {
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
    let saved = journal.resume(operation, &selection)?;
    let fresh = saved.is_none();
    let grant = match saved {
        Some(g) => g,
        None => open_session(
            &journal,
            operation,
            std::slice::from_ref(&selection),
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
mod tests {
    use super::*;
    use hirsel_cli_launcher::operator::{AppScope, PermissionMember, PermissionProjection};
    use hirsel_client::protocol::{Done, Frame, LocalDone, Outcome, Server, StreamId};

    fn page() -> AppPermissions {
        let member = "api".to_owned();
        let offer = PermissionOffer {
            key: "double".into(),
            member: member.clone(),
            interface: "numbers".into(),
            identity: b"\x03api@1/main/double(u64)".to_vec(),
            kind: Kind::Compute,
            recovery: None,
            args_fp: 10214084778917392428,
            result_fp: 10214084778917392428,
            args_max: 8,
            reply_max: 8192,
            review: "Double a number".into(),
        };
        let scope = AppScope {
            tenant: "local".into(),
            alias: "personal".into(),
            install_id: vec![1; 16],
            revision: vec![2; 32],
            root: vec![3; 32],
            release: None,
            member: member.clone(),
            birth: 4,
            activation: 5,
            generation: 6,
            digest: vec![7; 32],
        };
        AppPermissions {
            version: 1,
            scope,
            projection: PermissionProjection {
                version: 1,
                member: PermissionMember {
                    member,
                    n_place: 1048576,
                    executable: vec![8; 32],
                    revision: vec![9; 32],
                    release: vec![],
                },
                offers: vec![offer],
                digest: vec![7; 32],
            },
        }
    }

    #[test]
    fn exact_authority_and_generation_required() {
        let mut current = page();
        let list = describe(17, current.clone()).unwrap();
        let selected = list["offers"][0]["selection"].as_str().unwrap();
        assert_eq!(list["offers"][0]["entry"], "main/double");
        assert!(approved(&current, 17, selected).is_ok());
        assert!(approved(&current, 18, selected).is_err());
        current.scope.generation += 1;
        assert!(approved(&current, 17, selected).is_err());
        current.scope.generation -= 1;
        current.projection.offers[0].interface = "different".into();
        assert!(approved(&current, 17, selected).is_err());
        current.projection.offers.clear();
        assert!(approved(&current, 17, selected).is_err());
        assert_eq!(describe(17, current).unwrap()["offers"], json!([]));
    }

    #[test]
    fn same_entry_keeps_the_selected_permission_and_limit() {
        let mut current = page();
        let mut other = current.projection.offers[0].clone();
        other.key = "bulk".into();
        other.args_max = 32;
        current.projection.offers.insert(0, other);
        let list = describe(17, current.clone()).unwrap();
        let offers = &list["offers"];
        assert_eq!(offers[0]["entry"], offers[1]["entry"]);
        let selected = offers[1]["selection"].as_str().unwrap();
        let (_, offer) = approved(&current, 17, selected).unwrap();
        assert_eq!(offer.key, "double");
        assert_eq!(offer.args_max, 8);
        current.projection.offers.pop();
        assert!(approved(&current, 17, selected).is_err());
    }

    #[test]
    fn installed_query_checks_the_whole_wrapper_before_decoding_its_value() {
        let mut offer = page().projection.offers.remove(0);
        offer.kind = Kind::Query;
        offer.result_fp = 12732478069573859655;
        let scalar = [3, 0, 0, 0, 0, 6];
        let query = [6, 0, 0, 0, 3, 0, 0, 0, 0, 6, 0, 0, 0, 0];
        let (_, value) = codecs(&offer, &scalar, &query).unwrap();
        assert_eq!(value.root(), &json!([6]));
        let mut wrong_args = scalar;
        wrong_args[5] = 5;
        assert!(codecs(&offer, &wrong_args, &query).is_err());
        assert!(codecs(&offer, &scalar, &scalar).is_err());
        let mut drift = query;
        drift[10] = 1;
        assert!(codecs(&offer, &scalar, &drift).is_err());
        offer.result_fp = offer.args_fp;
        assert!(codecs(&offer, &scalar, &scalar).is_err());
    }

    #[test]
    fn result_has_one_matching_receipt() {
        let mut offer = page().projection.offers.remove(0);
        let schema = Schema::value(json!([6]), vec![]);
        let outcome = Outcome::Returned(14u64.to_le_bytes().to_vec());
        let local = LocalDone {
            id: 1,
            outcome: outcome.clone(),
        };
        let done = Done {
            stream: StreamId { t: 1, n: 2 },
            p: 0,
            outcome,
        };
        let raw = |done, local| {
            let frame = Frame::Batch(
                3,
                Server::Holder,
                0,
                vec![],
                done,
                local,
                vec![],
                None,
                None,
            );
            let mut raw = vec![0];
            raw.extend(1u32.to_le_bytes());
            raw.extend(hirsel_client::codec::encode(&frame).unwrap());
            raw
        };
        let single = raw(vec![], vec![local.clone()]);
        assert_eq!(
            reply::result(&single, &offer, [0; 16], &schema).unwrap()["tag"],
            "Returned"
        );
        assert!(reply::result(&[4], &offer, [0; 16], &schema).is_err());
        assert!(
            reply::result(
                &raw(vec![done.clone()], vec![local]),
                &offer,
                [0; 16],
                &schema
            )
            .is_err()
        );
        offer.kind = Kind::Transact;
        offer.recovery = Some(Recovery::Recovered);
        let request = hirsel_client::codec::encode(&done.stream)
            .unwrap()
            .try_into()
            .unwrap();
        let stored = raw(vec![done], vec![]);
        assert!(reply::result(&stored, &offer, [0; 16], &schema).is_err());
        assert!(reply::result(&single, &offer, request, &schema).is_err());
        assert!(reply::result(&stored, &offer, request, &schema).is_ok());
    }

    #[test]
    fn recovered_answer_from_runner_codec() {
        // std.codec.encode of runner.FrontResult.Answer with one Done at
        // StreamId(1, 2), position zero and a returned Result[u64, Never].
        let mut raw = hex::decode(concat!(
            "00010000000600000003000000000000000000000000000000000000000000000001000000",
            "010000000000000002000000000000000000000000000000000000000c000000",
            "00000000110000000000000000000000000000000000000000000000"
        ))
        .unwrap();
        let mut offer = page().projection.offers.remove(0);
        offer.kind = Kind::Transact;
        offer.recovery = Some(Recovery::Recovered);
        let request = [1u64.to_le_bytes(), 2u64.to_le_bytes()]
            .concat()
            .try_into()
            .unwrap();
        let schema = Schema::value(json!([17, [6], [20]]), vec![]);
        assert_eq!(
            reply::result(&raw, &offer, request, &schema).unwrap(),
            json!({"tag":"Returned", "value":{"tag":"Ok", "value":17}})
        );
        raw[1] = 0;
        assert!(reply::result(&raw, &offer, request, &schema).is_err());
        raw[1] = 1;
        raw.drain(2..5);
        assert!(reply::result(&raw, &offer, request, &schema).is_err());
    }

    #[test]
    fn disjoint_installed_arguments() {
        use hirsel_cli_args::{Action, Invocation};
        let parse =
            |words: &str| hirsel_cli_args::parse(words.split_ascii_whitespace().map(str::to_owned));
        let Action::Invoke(Invocation::Call(req)) = parse(
            "call --instance work --tenant test --member api --allow exact -- main/double --arg 7",
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(req.arguments, ["main/double", "--arg", "7"]);
        assert!(req.options.contains(&Opt::AppAllow("exact".into())));
        assert!(parse("call --instance work --instance other --list").is_err());
        for extra in ["--url ws://localhost", "--credential-env PLACE_KEY"] {
            let target = "--instance work --tenant test --member api";
            let Action::Invoke(Invocation::Call(req)) =
                parse(&format!("call {target} {extra} --list")).unwrap()
            else {
                panic!()
            };
            let why = run(req).unwrap_err().to_string();
            assert!(why.contains("installed App calls"), "{why}");
            let Action::Invoke(Invocation::Mcp(req)) =
                parse(&format!("mcp {target} {extra}")).unwrap()
            else {
                panic!()
            };
            let why = Session::open(req.options).err().unwrap().to_string();
            assert!(why.contains("installed MCP"), "{why}");
        }
        for extra in [
            "--list --allow exact",
            "--list --request-id id",
            "--list -- main/double",
            "-- main/double",
        ] {
            let args = "call --instance work --tenant test --member api --context"
                .split_ascii_whitespace()
                .chain(["/private/work pin"])
                .chain(extra.split_ascii_whitespace());
            let Action::Invoke(Invocation::Call(req)) =
                hirsel_cli_args::parse(args.map(str::to_owned)).unwrap()
            else {
                panic!()
            };
            let why = run(req).unwrap_err().to_string();
            assert!(why.contains("hirsel call --instance work --tenant test --member api --context '/private/work pin' --list"), "{why}");
            assert!(why.contains("--allow"), "{why}");
        }
        let Action::Invoke(Invocation::Mcp(req)) =
            parse("mcp --instance work --member api --tenant test --allow first --allow second")
                .unwrap()
        else {
            panic!()
        };
        assert_eq!(req.options.len(), 5);
    }

    #[test]
    fn consent_readback_matches_the_exact_set_before_use() {
        use hirsel_cli_launcher::operator::{AppConsent, AppConsentSet};
        let current = page();
        let list = describe(17, current.clone()).unwrap();
        let (one, _) = approved(
            &current,
            17,
            list["offers"][0]["selection"].as_str().unwrap(),
        )
        .unwrap();
        let mut two = one.clone();
        two.key = "other".into();
        let wanted = [one, two];
        for case in [
            "reordered",
            "revision",
            "set",
            "scope",
            "duplicate",
            "extra",
            "lost",
        ] {
            let mut session = None;
            let mut state = AppConsent {
                revision: 0,
                sets: vec![],
            };
            let mut ended = false;
            let dir = tempfile::tempdir().unwrap();
            let journal = journal::Calls::at(dir.path().join("operations"), 17);
            let result = open_session(&journal, [8; 16], &wanted, |ask| {
                Ok(match ask {
                    Ask::AppSession(until_ms) => {
                        let grant = AppGrant {
                            issuer: vec![0; 16],
                            caller: vec![1; 16],
                            grant: vec![2; 16],
                            session: vec![3; 16],
                            until_ms,
                        };
                        session = Some(grant.clone());
                        Answer::AppGrant(grant)
                    }
                    Ask::AppConsent(grant) => {
                        assert_eq!(session.as_ref(), Some(&grant));
                        if case == "lost" && state.revision == 1 {
                            return Err("unavailable".into());
                        }
                        Answer::AppConsent(state.clone())
                    }
                    Ask::AppConsentEdit(grant, edit) => {
                        assert_eq!(session.as_ref(), Some(&grant));
                        assert_eq!(edit.expected, state.revision);
                        assert_eq!(edit.selections, wanted);
                        let mut row = AppConsentSet {
                            set: edit.set,
                            selections: edit.selections,
                        };
                        row.selections.reverse();
                        state.revision = 1;
                        match case {
                            "revision" => state.revision += 1,
                            "set" => row.set[0] ^= 1,
                            "scope" => row.selections[0].scope.generation += 1,
                            "duplicate" => row.selections[0] = wanted[0].clone(),
                            "extra" => state.sets.push(row.clone()),
                            _ => (),
                        }
                        state.sets.push(row);
                        Answer::AppConsentEdited(1)
                    }
                    Ask::AppEnd(grant) => {
                        assert_eq!(session.as_ref(), Some(&grant));
                        ended = true;
                        Answer::AppAccepted
                    }
                    _ => panic!("unexpected operator request"),
                })
            });
            assert_eq!(result.is_ok(), case == "reordered", "{case}");
            assert_eq!(ended, case != "reordered", "{case}");
        }
    }

    #[test]
    fn lost_consent_edit_reply_resumes_only_the_saved_edit() {
        use hirsel_cli_launcher::operator::{AppConsent, AppConsentSet};
        let current = page();
        let list = describe(17, current.clone()).unwrap();
        let (one, _) = approved(
            &current,
            17,
            list["offers"][0]["selection"].as_str().unwrap(),
        )
        .unwrap();
        let dir = tempfile::tempdir().unwrap();
        let open = || journal::Calls::at(dir.path().join("operations"), 17);
        let id = [8; 16];
        let wanted = [one];
        let mut sent = None;
        let lost = open_session(&open(), id, &wanted, |ask| match ask {
            Ask::AppSession(until_ms) => Ok(Answer::AppGrant(AppGrant {
                issuer: vec![0; 16],
                caller: vec![1; 16],
                grant: vec![2; 16],
                session: vec![3; 16],
                until_ms,
            })),
            Ask::AppConsent(_) => Ok(Answer::AppConsent(AppConsent {
                revision: 0,
                sets: vec![],
            })),
            Ask::AppConsentEdit(grant, edit) => {
                assert_eq!(edit.expected, 0);
                assert_eq!(edit.selections, wanted);
                sent = Some((grant, edit));
                assert_eq!(open().consent(id).unwrap(), sent);
                Err("lost edit reply".into())
            }
            _ => panic!("unexpected exchange after losing the reply"),
        });
        assert_eq!(lost.unwrap_err().to_string(), "lost edit reply");
        let (grant, edit) = sent.unwrap();
        let mut changed = wanted.clone();
        changed[0].scope.activation += 1;
        let conflict = open_session(&open(), id, &changed, |_| panic!("changed edit sent"));
        assert!(conflict.unwrap_err().to_string().contains("ConflictClass"));
        let mut replayed = false;
        let recovered = open_session(&open(), id, &wanted, |ask| match ask {
            Ask::AppConsentEdit(g, e) => {
                assert!(!replayed);
                assert_eq!(g, grant);
                assert_eq!(e, edit);
                replayed = true;
                Ok(Answer::AppConsentEdited(1))
            }
            Ask::AppConsent(g) => {
                assert!(replayed);
                assert_eq!(g, grant);
                Ok(Answer::AppConsent(AppConsent {
                    revision: 1,
                    sets: vec![AppConsentSet {
                        set: edit.set.clone(),
                        selections: wanted.to_vec(),
                    }],
                }))
            }
            _ => panic!("replaced the saved session"),
        });
        assert_eq!(recovered.unwrap(), grant);
    }

    #[test]
    fn journal_recovery_preserves_issue_and_exact_intent() {
        use hirsel_sdk::app::Journal;
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        let open = || journal::Calls::at(dir.path().into(), 17);
        let id = [8; 16];
        let request = [7; 16];
        let current = page();
        let list = describe(17, current.clone()).unwrap();
        let (selection, _) = approved(
            &current,
            17,
            list["offers"][0]["selection"].as_str().unwrap(),
        )
        .unwrap();
        let grant = AppGrant {
            issuer: vec![0; 16],
            caller: vec![1; 16],
            grant: vec![2; 16],
            session: vec![3; 16],
            until_ms: 6,
        };
        let mut intent = app::Intent {
            grant,
            selection,
            args: vec![1],
        };
        assert!(open().resume(id, &intent.selection).unwrap().is_none());
        let lost = app::call(
            &mut open(),
            |ask| {
                let app::Ask::AppIssueAsk(g, op, s, args) = ask else {
                    panic!("dispatch before issue confirmed")
                };
                assert_eq!(op, id);
                assert_eq!(
                    (g, s, args),
                    (&intent.grant, &intent.selection, intent.args.as_slice())
                );
                assert_eq!(open().resume(id, s).unwrap().as_ref(), Some(g));
                Err(CallError::Uncertain("lost issue reply".into()))
            },
            id,
            &intent,
        );
        assert!(matches!(lost, Err(CallError::Uncertain(_))));
        assert_eq!(
            open().resume(id, &intent.selection).unwrap().as_ref(),
            Some(&intent.grant)
        );
        let mut replayed = false;
        let response = app::call(
            &mut open(),
            |ask| match ask {
                app::Ask::AppIssueAsk(g, op, s, args) => {
                    assert!(!replayed);
                    assert_eq!(op, id);
                    assert_eq!(
                        (g, s, args),
                        (&intent.grant, &intent.selection, intent.args.as_slice())
                    );
                    replayed = true;
                    Ok(app::Answer::AppRequestAnswer(request.to_vec()))
                }
                app::Ask::AppDispatchAsk(g, s, issued, args) => {
                    assert!(replayed);
                    assert_eq!(issued, request);
                    assert_eq!(
                        (g, s, args),
                        (&intent.grant, &intent.selection, intent.args.as_slice())
                    );
                    assert_eq!(open().begin(id, &intent).unwrap().request, Some(request));
                    Ok(app::Answer::AppResultAnswer(vec![42]))
                }
            },
            id,
            &intent,
        )
        .unwrap();
        assert_eq!(response, [42]);
        assert_eq!(open().begin(id, &intent).unwrap().request, Some(request));
        assert!(open().issued(id, [0; 16]).is_err());
        let original = intent.clone();
        intent.args.push(2);
        let saved = open().begin(id, &intent).unwrap();
        assert_eq!(saved.intent, original);
        assert_eq!(saved.request, Some(request));
        assert!(matches!(
            app::call(
                &mut open(),
                |_| panic!("conflict reached operator"),
                id,
                &intent
            ),
            Err(CallError::ConflictClass)
        ));
        assert!(matches!(
            call_answer(Answer::Error(Class::Conflict, "changed".into())),
            Err(CallError::ConflictClass)
        ));
        assert!(matches!(
            call_answer(Answer::Error(Class::Denied, "denied".into())),
            Err(CallError::Refused(_))
        ));
        intent.selection.scope.alias = "other".into();
        assert!(open().resume(id, &intent.selection).is_err());
        let path = dir
            .path()
            .join(format!("call-{:032x}-{}.json", 17, hex::encode(&id)));
        std::fs::write(path, b"damaged").unwrap();
        assert!(open().begin(id, &original).is_err());
    }
}

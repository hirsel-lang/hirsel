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
    let hosted =
        "call --instance work --tenant test --member api --allow exact --hosted-caller worker@7";
    let Action::Invoke(Invocation::Call(req)) = parse(hosted).unwrap() else {
        panic!()
    };
    assert!(req.options.contains(&Opt::HostedCaller("worker@7".into())));
    assert!(parse(&format!("{hosted} --hosted-caller other@7")).is_err());
    assert!(parse("mcp --instance work --hosted-caller worker@7").is_err());
    for invalid in [
        "worker",
        "@7",
        "worker@",
        "worker@-1",
        "worker@+7",
        "worker@7@8",
        "worker@18446744073709551616",
    ] {
        assert!(hosted_place(invalid).is_err(), "{invalid}");
    }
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
        let Action::Invoke(Invocation::Mcp(req)) = parse(&format!("mcp {target} {extra}")).unwrap()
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
        "--hosted-caller worker@7",
        "--hosted-caller worker@7 --allow exact -- main/double",
        "--hosted-caller worker@7 --list",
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
fn hosted_consent_stops_after_readback_and_pins_the_caller_on_replay() {
    use hirsel_cli_launcher::operator::{AppConsent, AppConsentSet};
    let current = page();
    let list = describe(17, current.clone()).unwrap();
    let (selection, _) = approved(
        &current,
        17,
        list["offers"][0]["selection"].as_str().unwrap(),
    )
    .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let journal = journal::Calls::at(dir.path().join("operations"), 17);
    let id = [8; 16];
    let mut grant = None;
    let mut consent = AppConsent {
        revision: 0,
        sets: vec![],
    };
    let mut exchange = |ask| {
        Ok(match ask {
            Ask::AppHostedSession(caller, until_ms) => {
                assert!(grant.is_none());
                assert_eq!(caller.install_id, selection.scope.install_id);
                assert_eq!(caller.place, "worker");
                assert_eq!(caller.birth, 7);
                let issued = AppGrant {
                    issuer: vec![0; 16],
                    caller: ("hirsel.app-hosted.v1".to_owned(), caller).encode(),
                    grant: vec![2; 16],
                    session: vec![3; 16],
                    until_ms,
                };
                grant = Some(issued.clone());
                Answer::AppGrant(issued)
            }
            Ask::AppConsent(g) => {
                assert_eq!(grant.as_ref(), Some(&g));
                Answer::AppConsent(consent.clone())
            }
            Ask::AppConsentEdit(g, edit) => {
                assert_eq!(grant.as_ref(), Some(&g));
                assert_eq!(edit.expected, 0);
                assert_eq!(edit.selections, std::slice::from_ref(&selection));
                assert_eq!(journal.consent(id).unwrap(), Some((g, edit.clone())));
                consent = AppConsent {
                    revision: 1,
                    sets: vec![AppConsentSet {
                        set: edit.set,
                        selections: edit.selections,
                    }],
                };
                Answer::AppConsentEdited(1)
            }
            _ => panic!("owner attempted another exchange for a hosted caller"),
        })
    };
    let caller = hosted_place("worker@7").unwrap();
    let receipt = consent_hosted(&journal, id, selection.clone(), caller, &mut exchange).unwrap();
    assert_eq!(receipt["place"], "worker");
    assert_eq!(receipt["birth"], "7");
    assert_eq!(
        consent_hosted(&journal, id, selection.clone(), caller, exchange).unwrap(),
        receipt
    );
    for changed in [("worker", 8), ("other", 7)] {
        let err = consent_hosted(&journal, id, selection.clone(), changed, |_| {
            panic!("changed caller sent")
        })
        .unwrap_err();
        assert!(err.to_string().contains("ConflictClass"));
    }
    let err = open_session(&journal, id, &[selection], None, |_| {
        panic!("hosted grant reused by owner")
    })
    .unwrap_err();
    assert!(err.to_string().contains("ConflictClass"));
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
        let result = open_session(&journal, [8; 16], &wanted, None, |ask| {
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
    let lost = open_session(&open(), id, &wanted, None, |ask| match ask {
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
    let conflict = open_session(&open(), id, &changed, None, |_| panic!("changed edit sent"));
    assert!(conflict.unwrap_err().to_string().contains("ConflictClass"));
    let mut replayed = false;
    let recovered = open_session(&open(), id, &wanted, None, |ask| match ask {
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

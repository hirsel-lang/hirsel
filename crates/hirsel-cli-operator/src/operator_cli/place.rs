use super::{
    context::Target,
    finite::{Effect, Envelope, Failure, next_command},
};
use crate::{
    launcher::session::{ResolvedRoom, Wire},
    operator::{Answer, Ask, Class, Placement, PlacementResult},
};
use hirsel_cli_args::{FleetPlaceOption as O, Request};
use hirsel_core_ids::hex;
use serde_json::json;

pub fn run(req: Request<O>) -> i32 {
    let json = req.options.contains(&O::Json);
    let mut env = Envelope::read(req.command.name);
    env.contract = hirsel_cli_args::default_contract(req.command.name);
    if let Err(failure) = exchange(req, &mut env) {
        env.fail(failure);
    }
    env.render(json)
}

fn number(field: &'static str, text: &str) -> Result<u64, Failure> {
    if !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(n) = text.parse::<u64>()
    {
        return Ok(n);
    }
    Err(Failure::input(field, "expected a decimal u64"))
}

fn exchange(req: Request<O>, env: &mut Envelope) -> Result<(), Failure> {
    let (mut group, mut place, mut request, mut context) = (None, None, None, None);
    let mut nodes = Vec::new();
    for opt in req.options {
        match opt {
            O::GroupName(name) => group = Some(name),
            O::FleetPlace(text) => place = Some(number("place", &text)?),
            O::FleetNode(text) => nodes.push(number("node", &text)?),
            O::RequestId(text) => request = Some(text),
            O::Context(name) => context = Some(name),
            O::Json => {}
        }
    }
    let group = group
        .filter(|name| !name.is_empty() && !name.contains('@'))
        .ok_or_else(|| Failure::input("group", "select a root group by NAME"))?;
    let place = place.ok_or_else(|| Failure::input("place", "supply --place P"))?;
    nodes.sort_unstable();
    nodes.dedup();
    let id = super::request_id(request).map_err(|e| Failure::input("request-id", e))?;
    let id_hex = hex::encode(&id);
    let target = Target::resolve(context.as_deref())?;
    let authority = target.authority()?;
    env.set_target(json!(target));
    env.set_operation(json!({ "request_id": id_hex }));
    let mut resend = vec![
        "hirsel".into(),
        "fleet".into(),
        "place".into(),
        "--group".into(),
        group.clone(),
        "--place".into(),
        place.to_string(),
    ];
    for node in &nodes {
        resend.extend(["--node".into(), node.to_string()]);
    }
    resend.extend(["--request-id".into(), id_hex.clone()]);
    if let Some(name) = &context {
        resend.extend(["--context".into(), name.clone()]);
    }
    // The catalog replaces the room, affinity, scope and allowances with the group's own.
    // This names no reviewed seat, so the controlling catalog refuses a new placement.
    let ask = Ask::Placement(Placement {
        request: id.clone(),
        group: group.clone(),
        place,
        allowed: (!nodes.is_empty()).then_some(nodes),
        move_existing: false,
        room: ResolvedRoom::Process,
        affinity: None,
        scope: Vec::new(),
        net_allowances: None,
        core_allowances: None,
        review: None,
    });
    let mut conn = target.open(authority, None)?;
    env.outcome.effect = Effect::Possible;
    let resend_next = || next_command(&resend.join(" "));
    if let Err(failure) = target.send(&mut conn, authority, &ask) {
        return Err(failure.with_next(vec![resend_next()]));
    }
    let answer = match conn.recv() {
        Ok(Some(answer)) => answer,
        Ok(None) => return Err(Failure::disconnected().with_next(vec![resend_next()])),
        Err(error) => return Err(Failure::io(error).with_next(vec![resend_next()])),
    };
    match answer {
        Answer::Placement(answered, verdict) if answered == id => match verdict {
            PlacementResult::PlacementAccepted(node, incarnation) => {
                env.set_result(json!({
                    "request_id": id_hex,
                    "group": group,
                    "place": place.to_string(),
                    "node": node.to_string(),
                    "incarnation": incarnation.to_string(),
                }));
                env.set_outcome("PlacementAccepted", Effect::Committed);
                env.next = vec![next_command(&format!(
                    "hirsel status --group {group} --ready"
                ))];
                Ok(())
            }
            PlacementResult::PlacementDenied(class, detail) => {
                env.outcome.effect = Effect::None;
                env.set_result(json!({ "request_id": id_hex, "group": group }));
                Err(Failure::authority(class, detail))
            }
        },
        // A Busy answer carries no verdict: the controller may or may not have committed
        // one, so the only safe retry resends this request ID.
        Answer::Error(Class::Busy, detail) => {
            Err(Failure::authority(Class::Busy, detail).with_next(vec![resend_next()]))
        }
        Answer::Error(class, detail) => {
            env.outcome.effect = Effect::None;
            Err(Failure::authority(class, detail))
        }
        _ => Err(
            Failure::damaged("expected the verdict for this placement request ID")
                .with_next(vec![resend_next()]),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::{Read, Write},
        os::unix::{
            fs::PermissionsExt,
            net::{UnixListener, UnixStream},
        },
        path::Path,
    };

    const AUTHORITY: u128 = 0x123456789abcdef0123456789abcdef0;
    const RESENT: &str = "00112233445566778899aabbccddeeff";

    fn frame(socket: &mut UnixStream) -> Option<Ask> {
        let mut size = [0; 4];
        if socket.read(&mut size[..1]).unwrap() == 0 {
            return None;
        }
        socket.read_exact(&mut size[1..]).unwrap();
        let mut body = vec![0; u32::from_le_bytes(size) as usize];
        socket.read_exact(&mut body).unwrap();
        Some(Ask::decode(&body).unwrap())
    }

    fn send(socket: &mut UnixStream, reply: Answer) {
        let bytes = reply.encode();
        socket
            .write_all(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        socket.write_all(&bytes).unwrap();
    }

    fn catalog(state: &Path) -> UnixListener {
        fs::create_dir_all(state).unwrap();
        fs::set_permissions(state, fs::Permissions::from_mode(0o700)).unwrap();
        crate::launcher::admit::write_envelope(
            &state,
            &hirsel_core_driver::code_admission::limits::control_limits(),
            Default::default(),
        )
        .unwrap();
        let path = state.join("operator.sock");
        let socket = UnixListener::bind(&path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        socket
    }

    fn pin(path: &Path, state: &Path) {
        let document = json!({
            "active": "test",
            "entries": {"test": {"kind": "local", "state": state, "authority": format!("{AUTHORITY:032x}")}}
        });
        fs::write(path, document.to_string()).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn place(argv: &[&str]) -> serde_json::Value {
        let argv = ["fleet", "place"].iter().chain(argv).map(|s| s.to_string());
        let hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::FleetPlace(req)) =
            hirsel_cli_args::parse(argv).unwrap()
        else {
            panic!("expected fleet place");
        };
        let mut env = Envelope::read("fleet place");
        if let Err(failure) = exchange(req, &mut env) {
            env.fail(failure);
        }
        serde_json::to_value(&env.inner).unwrap()
    }

    // The catalog ingress owns idempotency by request ID: every verdict, and every retry the
    // CLI offers after an answer with no verdict, must carry the ID the first send used.
    #[test]
    fn placement_resends_the_same_request_id_and_reports_only_its_own_verdict() {
        let temp = crate::operator_cli::test_root::operator_test_root();
        let state = temp.path().join("authority");
        let listener = catalog(&state);
        let pin_path = temp.path().join("contexts.json");
        pin(&pin_path, &state);
        let resent = hex::decode(RESENT).unwrap();
        let peer = std::thread::spawn(move || {
            let (hi, lo) = ((AUTHORITY >> 64) as u64, AUTHORITY as u64);
            let mut fresh = None;
            for step in 0..4 {
                let (mut socket, _) = listener.accept().unwrap();
                assert_eq!(frame(&mut socket), Some(Ask::Identify));
                send(&mut socket, Answer::Catalog(hi, lo));
                let Some(Ask::Pinned(got_hi, got_lo, inner)) = frame(&mut socket) else {
                    panic!("step {step}: expected a pinned ask");
                };
                assert_eq!((got_hi, got_lo), (hi, lo));
                let Ask::Placement(p) = Ask::decode(&inner).unwrap() else {
                    panic!("step {step}: expected a Placement");
                };
                assert_eq!(
                    (p.group.as_str(), p.place, p.move_existing),
                    ("control", 1, false)
                );
                assert_eq!(p.request.len(), 16);
                let reply = match step {
                    0 => {
                        assert_eq!(p.allowed, None);
                        fresh = Some(p.request.clone());
                        Answer::Error(
                            Class::Busy,
                            "Fleet controller unavailable; retry the same placement request ID"
                                .into(),
                        )
                    }
                    1 => {
                        assert_eq!(p.allowed, Some(vec![1, 3]));
                        assert_eq!(p.request, resent);
                        Answer::Placement(p.request, PlacementResult::PlacementAccepted(3, 9))
                    }
                    2 => {
                        assert_ne!(Some(&p.request), fresh.as_ref());
                        Answer::Placement(vec![0; 16], PlacementResult::PlacementAccepted(1, 1))
                    }
                    _ => Answer::Placement(
                        p.request,
                        PlacementResult::PlacementDenied(Class::Full, "TargetFull".into()),
                    ),
                };
                send(&mut socket, reply);
            }
        });
        let context = pin_path.to_str().unwrap();

        let busy = place(&["--group", "control", "--place", "1", "--context", context]);
        assert_eq!(busy["outcome"]["effect"], "possible", "{busy}");
        let sent = busy["operation"]["request_id"].as_str().unwrap().to_owned();
        let argv: Vec<&str> = busy["next"][0]["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let at = argv.iter().position(|a| *a == "--request-id").unwrap();
        assert_eq!(
            argv[at + 1],
            sent,
            "the retry offered a different request ID"
        );

        let accepted = place(&[
            "--group",
            "control",
            "--place",
            "1",
            "--node",
            "3",
            "--node",
            "1",
            "--node",
            "3",
            "--request-id",
            RESENT,
            "--context",
            context,
        ]);
        assert_eq!(
            accepted["outcome"]["kind"], "PlacementAccepted",
            "{accepted}"
        );
        assert_eq!(accepted["outcome"]["effect"], "committed");
        assert_eq!(
            (
                &accepted["result"]["node"],
                &accepted["result"]["incarnation"]
            ),
            (&json!("3"), &json!("9"))
        );

        let foreign = place(&["--group", "control", "--place", "1", "--context", context]);
        assert_ne!(foreign["outcome"]["kind"], "PlacementAccepted", "{foreign}");
        assert_eq!(foreign["outcome"]["effect"], "possible");

        let denied = place(&["--group", "control", "--place", "1", "--context", context]);
        assert_eq!(denied["outcome"]["effect"], "none", "{denied}");
        assert_eq!(denied["error"]["message"], "TargetFull");
        peer.join().unwrap();
    }
}

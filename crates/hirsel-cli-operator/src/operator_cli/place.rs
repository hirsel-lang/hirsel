use super::{
    context::Target,
    finite::{Effect, Envelope, Failure, next_command, next_op_decide},
    receipt,
};
use crate::{
    launcher::session::Wire,
    operator::{
        Answer, Ask, CatalogStore, ChildKey, Class, DecisionStage, InlineBytes, Placement,
        PlacementResult, PlacementReview, Review, ReviewChild, ReviewGate, ReviewScope, ReviewSeat,
        ReviewTarget,
    },
};
use hirsel_cli_args::{FleetPlaceOption as O, Request};
use hirsel_core_ids::hex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

pub fn run(req: Request<O>) -> i32 {
    let json = req.options.contains(&O::Json);
    let mut env = Envelope::read(req.command.name);
    env.contract = hirsel_cli_args::default_contract(req.command.name);
    let done = if req.command.name == "fleet review" {
        review(req, &mut env)
    } else {
        place(req, &mut env)
    };
    if let Err(failure) = done {
        env.fail(failure);
    }
    env.render(json)
}

fn number(field: &'static str, text: &str) -> Result<u64, Failure> {
    if !text.is_empty()
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && let Ok(n) = text.parse::<u64>()
        && n != 0
    {
        return Ok(n);
    }
    Err(Failure::input(field, "expected a nonzero decimal u64"))
}

/// The reviewed seat `fleet review` recorded for one placement request ID: the Review the
/// catalog accepted and the stamped Placement, both as operator codec bytes. `fleet place`
/// sends exactly these, so a retry cannot name another map or command.
#[derive(Serialize, Deserialize, PartialEq)]
struct Seat {
    id: String,
    review: String,
    command: String,
}

struct SeatFile {
    id: String,
    path: std::path::PathBuf,
}

impl SeatFile {
    fn new(authority: u128, request: &[u8]) -> Result<Self, Failure> {
        let at = receipt::Location::new(authority, request)?;
        Ok(Self {
            path: at.path.with_extension("seat.json"),
            id: at.id,
        })
    }

    fn read(&self) -> Result<Option<(Review, Placement)>, Failure> {
        let Some(file) = receipt::private_file(&self.path)? else {
            return Ok(None);
        };
        let seat: Seat = serde_json::from_reader(file)
            .map_err(|e| Failure::input("request-id", format!("unreadable reviewed seat: {e}")))?;
        let review = hex::decode(&seat.review).and_then(|b| Review::decode(&b).ok());
        let command = hex::decode(&seat.command).and_then(|b| Placement::decode(&b).ok());
        match (seat.id == self.id, review, command) {
            (true, Some(review), Some(command)) => Ok(Some((review, command))),
            _ => Err(Failure::input(
                "request-id",
                "the reviewed seat record is damaged",
            )),
        }
    }

    fn save(&self, review: &Review, command: &Placement) -> Result<(), Failure> {
        let seat = Seat {
            id: self.id.clone(),
            review: hex::encode(&review.encode()),
            command: hex::encode(&command.encode()),
        };
        match receipt::persist(&self.path, &seat) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(Failure::input(
                "request-id",
                "the request ID already names a reviewed seat",
            )),
            result => result.map_err(Failure::io),
        }
    }
}

fn review_digest(review: &Review) -> [u8; 32] {
    Sha256::digest(review.encode()).into()
}

/// Records the reviewed map for one held registration: a single First child (the exact
/// begin the catalog holds) and the seat that places it, at the release the catalog's
/// checked Describe names and the command the catalog stamps.
fn review(req: Request<O>, env: &mut Envelope) -> Result<(), Failure> {
    let (mut group, mut registration, mut place, mut node) = (None, None, None, None);
    let (mut request, mut context) = (None, None);
    for opt in req.options {
        match opt {
            O::GroupName(name) => group = Some(name),
            O::FleetRegistration(text) => registration = Some(text),
            O::FleetPlace(text) => place = Some(number("place", &text)?),
            O::FleetNode(text) => node = Some(number("node", &text)?),
            O::RequestId(text) => request = Some(text),
            O::Context(name) => context = Some(name),
            O::Json => {}
        }
    }
    let group = group
        .filter(|name| !name.is_empty() && !name.contains('@'))
        .ok_or_else(|| Failure::input("group", "select a root group by NAME"))?;
    let registration_text = registration.unwrap_or_default();
    let registration = registration_text
        .rsplit('/')
        .next()
        .and_then(hex::decode)
        .filter(|d| d.len() == 16)
        .ok_or_else(|| {
            Failure::input(
                "registration",
                "name the held registration by its operation ID or its 32 hex digits",
            )
        })?;
    let place = place.ok_or_else(|| Failure::input("place", "supply --place P"))?;
    let node = node.ok_or_else(|| Failure::input("node", "supply --node N"))?;
    let id = super::request_id(request).map_err(|e| Failure::input("request-id", e))?;
    let id_hex = hex::encode(&id);
    let target = Target::resolve(context.as_deref())?;
    let authority = target.authority()?;
    env.set_target(json!(target));
    env.set_operation(json!({ "request_id": id_hex }));
    let operation = receipt::Location::new(authority, &registration)?.id;
    if registration_text.contains('/') && registration_text != operation {
        return Err(Failure::input(
            "registration",
            "the operation belongs to another catalog",
        ));
    }
    let seat = SeatFile::new(authority, &id)?;
    let review = match seat.read()? {
        Some((review, _)) => {
            let named = &review.seats[0];
            if named.place != place
                || named.target.node != node
                || named.target.group.name != group
                || named.admission.request != registration
            {
                return Err(Failure::input(
                    "request-id",
                    "the request ID already names another reviewed seat",
                ));
            }
            review
        }
        None => {
            let (review, command) =
                build(&target, authority, &group, &registration, place, node, &id)?;
            seat.save(&review, &command)?;
            review
        }
    };
    let expected = review_digest(&review);
    let mut resend = vec![
        "hirsel".into(),
        "fleet".into(),
        "review".into(),
        "--group".into(),
        group.clone(),
        "--registration".into(),
        hex::encode(&registration),
        "--place".into(),
        place.to_string(),
        "--node".into(),
        node.to_string(),
        "--request-id".into(),
        id_hex.clone(),
    ];
    let mut place_argv = vec![
        "hirsel fleet place --request-id".to_string(),
        id_hex.clone(),
    ];
    if let Some(name) = &context {
        resend.extend(["--context".into(), name.clone()]);
        place_argv.extend(["--context".into(), name.clone()]);
    }
    env.outcome.effect = Effect::Possible;
    let ask = Ask::ReviewPlacement(review.clone());
    match target.query(authority, &ask, None) {
        Ok(Answer::ReviewPlacement(digest)) if digest.0 == expected => {}
        Ok(Answer::Error(class, detail)) => {
            env.outcome.effect = Effect::None;
            return Err(Failure::authority(class, detail));
        }
        Ok(_) => {
            return Err(Failure::damaged("expected the digest of this review")
                .with_next(vec![next_command(&resend.join(" "))]));
        }
        Err(failure) => return Err(failure.with_next(vec![next_command(&resend.join(" "))])),
    }
    let target_seat = &review.seats[0].target;
    env.set_result(json!({
        "request_id": id_hex,
        "registration": hex::encode(&registration),
        "group": group,
        "incarnation": target_seat.group.incarnation.to_string(),
        "place": place.to_string(),
        "node": node.to_string(),
        "parent": hex::encode(&review.parent),
        "review_digest": hex::encode(&expected),
        "release": [hex::encode(&target_seat.release.0), hex::encode(&target_seat.release.1)],
    }));
    env.set_outcome("PlacementReviewed", Effect::Committed);
    env.next = vec![
        next_op_decide(operation, None),
        next_command(&place_argv.join(" ")),
    ];
    Ok(())
}

fn build(
    target: &Target,
    authority: u128,
    group: &str,
    registration: &[u8],
    place: u64,
    node: u64,
    id: &[u8],
) -> Result<(Review, Placement), Failure> {
    let (plan, _) = super::conversation::current(target, authority, registration, None)?;
    let DecisionStage::Registration(held) = plan.facts.stage else {
        return Err(Failure::input(
            "registration",
            "the operation is not a registration held for its placement review",
        ));
    };
    if held.group.name != group {
        return Err(Failure::input(
            "group",
            "the registration names another group",
        ));
    }
    let Answer::Node(facts) = target.query(authority, &Ask::Node, None)? else {
        return Err(Failure::damaged("expected the catalog's node facts"));
    };
    let fleet = facts
        .seed
        .map(|seed| seed.fleet_key)
        .filter(|key| key.len() == 32)
        .ok_or_else(|| Failure::input("context", "the catalog is not a Fleet member"))?;
    let mut command = Placement::decode(&held.command)
        .map_err(|_| Failure::damaged("the held registration has no stamped placement"))?;
    command.request = id.to_vec();
    command.place = place;
    command.allowed = Some(vec![node]);
    command.review = None;
    let catalog = CatalogStore {
        hi: (authority >> 64) as u64,
        lo: authority as u64,
    };
    let key = ChildKey {
        issuer: catalog.clone(),
        request: registration.to_vec(),
    };
    let review = Review {
        fleet,
        control: catalog.clone(),
        parent: id.to_vec(),
        children: vec![ReviewChild {
            key: key.clone(),
            node,
            begin: held.begin,
            gate: ReviewGate::FirstGate,
        }],
        seats: vec![ReviewSeat {
            placement_request: id.to_vec(),
            place,
            scope: ReviewScope {
                owner: catalog.clone(),
                raw: command.scope.clone(),
            },
            target: ReviewTarget {
                node,
                catalog,
                group: held.group,
                release: held.release,
            },
            admission: key,
            command_digest: InlineBytes(Sha256::digest(command.encode()).into()),
            existing: None,
        }],
        origins: Vec::new(),
    };
    Ok((review, command))
}

/// Sends the reviewed seat `fleet review` recorded under this request ID.
fn place(req: Request<O>, env: &mut Envelope) -> Result<(), Failure> {
    let (mut request, mut context) = (None, None);
    for opt in req.options {
        match opt {
            O::RequestId(text) => request = Some(text),
            O::Context(name) => context = Some(name),
            _ => {}
        }
    }
    let text = request
        .ok_or_else(|| Failure::input("request-id", "name the request ID fleet review recorded"))?;
    let id = super::request_id(Some(text)).map_err(|e| Failure::input("request-id", e))?;
    let id_hex = hex::encode(&id);
    let target = Target::resolve(context.as_deref())?;
    let authority = target.authority()?;
    env.set_target(json!(target));
    env.set_operation(json!({ "request_id": id_hex }));
    let Some((review, mut command)) = SeatFile::new(authority, &id)?.read()? else {
        return Err(Failure::input(
            "request-id",
            "no reviewed seat has this request ID; run fleet review first",
        ));
    };
    let (group, place) = (command.group.clone(), command.place);
    command.review = Some(PlacementReview {
        control: review.control.clone(),
        parent: review.parent.clone(),
        digest: InlineBytes(review_digest(&review)),
    });
    let mut resend = vec![
        "hirsel".into(),
        "fleet".into(),
        "place".into(),
        "--request-id".into(),
        id_hex.clone(),
    ];
    if let Some(name) = &context {
        resend.extend(["--context".into(), name.clone()]);
    }
    let resend_next = || next_command(&resend.join(" "));
    let mut conn = target.open(authority, None)?;
    env.outcome.effect = Effect::Possible;
    if let Err(failure) = target.send(&mut conn, authority, &Ask::Placement(command)) {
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
            &hirsel_code_admission::limits::control_limits(),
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
        if let Err(failure) = super::place(req, &mut env) {
            env.fail(failure);
        }
        serde_json::to_value(&env.inner).unwrap()
    }

    // The catalog ingress owns idempotency by request ID: every verdict, and every retry the
    // CLI offers after an answer with no verdict, must carry the ID the first send used. Each
    // send is the recorded stamped command naming the recorded review by (control, parent,
    // SHA-256 of the review codec bytes).
    #[test]
    fn placement_resends_the_recorded_seat_and_reports_only_its_own_verdict() {
        let temp = crate::operator_cli::test_root::operator_test_root();
        let state = temp.path().join("authority");
        let listener = catalog(&state);
        let pin_path = temp.path().join("contexts.json");
        pin(&pin_path, &state);
        let id = super::super::request_id(None).unwrap();
        let id_hex = hex::encode(&id);
        let (hi, lo) = ((AUTHORITY >> 64) as u64, AUTHORITY as u64);
        let review = Review {
            fleet: vec![4; 32],
            control: CatalogStore { hi, lo },
            parent: id.clone(),
            children: Vec::new(),
            seats: Vec::new(),
            origins: Vec::new(),
        };
        let command = Placement {
            request: id.clone(),
            group: "control".into(),
            place: 1,
            allowed: Some(vec![3]),
            move_existing: false,
            room: crate::launcher::session::ResolvedRoom::Process,
            affinity: None,
            scope: vec![9; 5],
            net_allowances: None,
            core_allowances: None,
            review: None,
        };
        SeatFile::new(AUTHORITY, &id)
            .unwrap()
            .save(&review, &command)
            .unwrap();
        let mut sent = command.clone();
        sent.review = Some(PlacementReview {
            control: CatalogStore { hi, lo },
            parent: id.clone(),
            digest: InlineBytes(Sha256::digest(review.encode()).into()),
        });
        let peer = std::thread::spawn(move || {
            for step in 0..4 {
                let (mut socket, _) = listener.accept().unwrap();
                assert_eq!(frame(&mut socket), Some(Ask::Identify));
                send(&mut socket, Answer::Catalog(hi, lo));
                let Some(Ask::Pinned(got_hi, got_lo, inner)) = frame(&mut socket) else {
                    panic!("step {step}: expected a pinned ask");
                };
                assert_eq!((got_hi, got_lo), (hi, lo));
                assert_eq!(Ask::decode(&inner).unwrap(), Ask::Placement(sent.clone()));
                let reply = match step {
                    0 => Answer::Error(
                        Class::Busy,
                        "Fleet controller unavailable; retry the same placement request ID".into(),
                    ),
                    1 => Answer::Placement(
                        sent.request.clone(),
                        PlacementResult::PlacementAccepted(3, 9),
                    ),
                    2 => Answer::Placement(vec![0; 16], PlacementResult::PlacementAccepted(1, 1)),
                    _ => Answer::Placement(
                        sent.request.clone(),
                        PlacementResult::PlacementDenied(Class::Full, "TargetFull".into()),
                    ),
                };
                send(&mut socket, reply);
            }
        });
        let context = pin_path.to_str().unwrap();
        let argv = ["--request-id", id_hex.as_str(), "--context", context];

        let busy = place(&argv);
        assert_eq!(busy["outcome"]["effect"], "possible", "{busy}");
        let retry: Vec<&str> = busy["next"][0]["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let at = retry.iter().position(|a| *a == "--request-id").unwrap();
        assert_eq!(
            retry[at + 1],
            id_hex,
            "the retry offered a different request ID"
        );

        let accepted = place(&argv);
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

        let foreign = place(&argv);
        assert_ne!(foreign["outcome"]["kind"], "PlacementAccepted", "{foreign}");
        assert_eq!(foreign["outcome"]["effect"], "possible");

        let denied = place(&argv);
        assert_eq!(denied["outcome"]["effect"], "none", "{denied}");
        assert_eq!(denied["error"]["message"], "TargetFull");
        peer.join().unwrap();
    }
}

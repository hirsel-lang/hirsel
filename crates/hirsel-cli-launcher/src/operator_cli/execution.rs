use super::{helper_output, installed};
use crate::finite::{Effect, Envelope, ExitClass, Failure, RefusalCode, RetryPolicy};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use hirsel_cli_args::{FleetOption as O, Request};
use serde_json::Value;
use std::path::Path;

pub fn run(req: Request<O>) -> i32 {
    let mut env = helper_output::envelope(req.command.name);
    if let Err(mut failure) = submit(&req, &mut env) {
        // A lost witness reply can follow a durable admission.
        failure.refusal.retry = RetryPolicy::None;
        env.fail(failure);
    }
    env.render(req.options.contains(&O::Json))
}

fn word(text: &str) -> bool {
    text.len() == 44 && STANDARD.decode(text).is_ok_and(|bytes| bytes.len() == 32)
}

fn required<'a>(name: &'static str, text: Option<&'a str>) -> Result<&'a str, Failure> {
    text.filter(|v| !v.is_empty())
        .ok_or_else(|| Failure::input(name, format!("supply --{name}")))
}

fn arguments(req: &Request<O>) -> Result<(&Path, Vec<&str>), Failure> {
    let (mut state, mut node, mut group, mut token) = (None, None, None, None);
    let (mut deployment, mut request, mut head, mut vacant) = (None, None, None, None);
    for opt in &req.options {
        match opt {
            O::FleetState(s) => state = Some(s.as_str()),
            O::GroupName(s) => group = Some(s.as_str()),
            O::ExecutionNode(s) => {
                if !s.bytes().all(|b| b.is_ascii_digit()) || s.parse::<u64>().is_err() {
                    return Err(Failure::input("node", "expected a decimal u64"));
                }
                node = Some(s.as_str());
            }
            O::ExecutionToken(s) => {
                if !word(s) {
                    return Err(Failure::input("token", "expected a 32-byte base64 token"));
                }
                token = Some(s.as_str());
            }
            O::ExecutionDeployment(s) => deployment = Some(s.as_str()),
            O::ExecutionRequest(s) => request = Some(s.as_str()),
            O::ExecutionHead(s) => {
                if s.len() != 64 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err(Failure::input("place-head", "expected 64 hex digits"));
                }
                head = Some(s.as_str());
            }
            O::ExecutionVacant(s) => vacant = Some(s.as_str()),
            O::Json => {}
            _ => return Err(Failure::input("option", "unexpected execution option")),
        }
    }
    let state = Path::new(required("state", state)?);
    let verb = req.command.name.strip_prefix("fleet ").unwrap();
    let mut args = vec![verb, "json"];
    match verb {
        "execution-fence" => args.extend([required("node", node)?, required("group", group)?]),
        "authorize-execution" => args.extend([
            required("token", token)?,
            required("deployment", deployment)?,
        ]),
        "witness-execution" => args.extend([
            required("node", node)?,
            required("token", token)?,
            required("request", request)?,
            required("place-head", head)?,
            required("vacant", vacant)?,
        ]),
        _ => return Err(Failure::input("command", "unknown execution command")),
    }
    Ok((state, args))
}

fn accept(verb: &str, receipt: Value, env: &mut Envelope) -> Result<(), Failure> {
    let fields = receipt
        .as_object()
        .ok_or_else(|| Failure::damaged("expected a Fleet receipt"))?;
    let kind = match verb {
        "execution-fence"
            if fields.len() == 3
                && receipt["token"].as_str().is_some_and(word)
                && ["candidate", "request"]
                    .iter()
                    .all(|k| fields.get(*k).is_some_and(|v| v.is_null() || v.is_object())) =>
        {
            "ExecutionFenced"
        }
        "authorize-execution" if fields.len() == 1 && receipt["authorized"] == true => {
            "ExecutionAuthorized"
        }
        "witness-execution"
            if fields.len() == 1 && receipt["commitment"].as_str().is_some_and(word) =>
        {
            "ExecutionAdmitted"
        }
        _ => return Err(Failure::damaged("invalid Fleet execution receipt")),
    };
    env.set_result(receipt);
    env.set_outcome(kind, Effect::Committed);
    Ok(())
}

fn submit(req: &Request<O>, env: &mut Envelope) -> Result<(), Failure> {
    let (state, args) = arguments(req)?;
    crate::operator::check_state(state).map_err(Failure::io)?;
    let image = installed("fleet_ask").map_err(Failure::context)?;
    let mut command = crate::child_env::command(&image, crate::child_env::Kind::Helper);
    let mut out = tempfile::tempfile().map_err(Failure::io)?;
    let mut err = tempfile::tempfile().map_err(Failure::io)?;
    command
        .current_dir(state)
        .args(&args)
        .stdout(out.try_clone().map_err(Failure::io)?)
        .stderr(err.try_clone().map_err(Failure::io)?);
    env.outcome.effect = Effect::Possible;
    let status = hirsel_host_tools::launch::execute(&mut command, &image).map_err(Failure::io)?;
    if !status.success() {
        let detail =
            helper_output::message(&mut err, &hirsel_host_tools::launch::outcome_text(status))
                .map_err(Failure::io)?;
        return Err(match status.code() {
            Some(64) => {
                env.outcome.effect = Effect::None;
                Failure::input("evidence", detail)
            }
            Some(1) => Failure::negative(RefusalCode::Conflict, &detail),
            Some(65) => Failure::damaged(detail),
            _ => Failure::new(
                RefusalCode::Unavailable,
                ExitClass::Blocked,
                detail,
                RetryPolicy::None,
                None,
            ),
        });
    }
    accept(args[0], helper_output::document(&mut out)?, env)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hirsel_cli_args::{Action, Invocation, parse};
    use serde_json::json;

    #[test]
    fn execution_requires_each_pin_and_preserves_input_order_for_helper() {
        let token = STANDARD.encode([1; 32]);
        let head = "12".repeat(32);
        for (verb, pins) in [
            ("execution-fence", vec![("node", "0"), ("group", "jobs")]),
            (
                "authorize-execution",
                vec![("token", token.as_str()), ("deployment", "{}")],
            ),
            (
                "witness-execution",
                vec![
                    ("node", "0"),
                    ("token", &token),
                    ("request", "{}"),
                    ("place-head", &head),
                    ("vacant", "null"),
                ],
            ),
        ] {
            let request = |omit: &str| {
                let mut args = vec!["fleet".into(), verb.into(), "--state".into(), "ctl".into()];
                for &(key, value) in pins.iter().rev() {
                    if key != omit {
                        args.extend([format!("--{key}"), value.to_owned()]);
                    }
                }
                let Action::Invoke(Invocation::Fleet(req)) = parse(args).unwrap() else {
                    panic!()
                };
                req
            };
            for &(key, _) in &pins {
                assert_eq!(arguments(&request(key)).unwrap_err().field(), Some(key));
            }
            let req = request("");
            let (dir, argv) = arguments(&req).unwrap();
            assert_eq!(dir, Path::new("ctl"));
            assert_eq!(&argv[..2], &[verb, "json"]);
            assert!(argv[2..].iter().copied().eq(pins.iter().map(|p| p.1)));
        }
    }

    #[test]
    fn execution_never_reports_a_refusal_or_wrong_receipt_as_admission() {
        let mut env = helper_output::envelope("fleet witness-execution");
        for bad in [
            json!({"authorized":true}),
            json!({"pending":true}),
            json!({"commitment":STANDARD.encode([1;31])}),
        ] {
            assert!(accept("witness-execution", bad, &mut env).is_err());
            assert!(env.result_ref().is_null());
        }
        let head = STANDARD.encode([7; 32]);
        accept("witness-execution", json!({"commitment":head}), &mut env).unwrap();
        assert_eq!(env.result_ref()["commitment"], head);
        assert_eq!(env.outcome.kind, "ExecutionAdmitted");
    }
}

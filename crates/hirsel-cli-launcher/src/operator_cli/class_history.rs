use super::{context, helper_output, installed, store_process};
use crate::finite::{Effect, Envelope, Failure, NextAction, RefusalCode};
use crate::operator::{Answer, Ask};
use hirsel_cli_args::{FleetOption as O, Request};
use hirsel_core_ids::hex;
use serde_json::json;
use std::{fs::File, io::Read, path::Path};

pub fn run(req: Request<O>) -> i32 {
    let mut env = helper_output::envelope(req.command.name);
    if let Err(mut failure) = submit(&req, &mut env) {
        if env.outcome.effect == Effect::Possible {
            failure.next.push(NextAction::Argv {
                argv: req.rerun(),
                method: Some(req.command.name.into()),
                summary: Some("retry the identical request against the same Fleet".into()),
            });
        }
        env.fail(failure);
    }
    env.render(req.options.contains(&O::Json))
}

fn decimal<T: std::str::FromStr>(field: &'static str, text: &str) -> Result<T, Failure> {
    text.bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| text.parse().ok())
        .flatten()
        .ok_or_else(|| Failure::input(field, "expected an unsigned decimal integer in range"))
}

fn pin<'a>(field: &'static str, text: &'a str) -> Result<(&'a str, u64), Failure> {
    let bad = || Failure::input(field, "supply NAME@INC with a positive incarnation");
    let (name, inc) = text.rsplit_once('@').ok_or_else(bad)?;
    let inc = decimal(field, inc)?;
    if name.is_empty() || inc == 0 {
        return Err(bad());
    }
    Ok((name, inc))
}

fn verify_catalog(state: &Path, authority: u128, scope: &[String]) -> Result<(), Failure> {
    let catalog = File::open(state.join("catalog")).map_err(Failure::io)?;
    let reply = store_process::desk_command(&catalog)
        .map_err(Failure::context)?
        .arg("check-class-history")
        .arg(format!("{authority:032x}"))
        .args(scope)
        .output()
        .map_err(Failure::io)?;
    if !reply.status.success() {
        return Err(Failure::negative(
            RefusalCode::Conflict,
            &format!(
                "cannot confirm class pins: {}",
                String::from_utf8_lossy(&reply.stderr).trim()
            ),
        ));
    }
    Ok(())
}

fn submit(req: &Request<O>, env: &mut Envelope) -> Result<(), Failure> {
    let (mut group, mut class, mut days, mut request, mut context) = (None, None, None, None, None);
    for opt in &req.options {
        match opt {
            O::GroupName(text) => group = Some(pin("group", text)?),
            O::FleetClass(text) => class = Some(pin("class", text)?),
            O::FleetDays(text) => days = Some(decimal::<u32>("days", text)?),
            O::FleetRequestId(text) => request = Some(decimal::<u64>("request-id", text)?),
            O::Context(name) => context = Some(name.as_str()),
            O::Json => {}
            _ => return Err(Failure::input("option", "unexpected class history option")),
        }
    }
    let (hub, birth) = group.ok_or_else(|| Failure::input("group", "supply --group NAME@INC"))?;
    let (param, line) = class.ok_or_else(|| Failure::input("class", "supply --class PARAM@INC"))?;
    let days = days
        .filter(|n| *n > 0)
        .ok_or_else(|| Failure::input("days", "supply positive --days"))?;
    let request = request.ok_or_else(|| Failure::input("request-id", "supply --request-id U64"))?;
    let target = context::Target::resolve(context)?;
    let state = target.state()?;
    let authority = target.authority()?;
    env.set_target(json!(target));
    env.set_operation(json!({"request_id": request.to_string()}));
    let node = match target.exchange(authority, &Ask::Node)? {
        Answer::Node(node) => node,
        Answer::Error(class, detail) => return Err(Failure::authority(class, detail)),
        _ => return Err(Failure::damaged("expected the enrolled Fleet node")),
    };
    let seed = node
        .seed
        .filter(|_| node.enrolled.is_some())
        .ok_or_else(|| Failure::context("the local Catalog is not enrolled"))?;
    let mut key = Vec::new();
    context::read_private(&state.join("identity/assign.pub"))
        .map_err(Failure::context)?
        .take(33)
        .read_to_end(&mut key)
        .map_err(Failure::io)?;
    if key.len() != 32 || key != seed.fleet_key {
        return Err(Failure::context(
            "controller assignment key differs from the enrolled Fleet",
        ));
    }
    let fleet = hex::encode(&key);
    let scope = [
        hub.to_owned(),
        birth.to_string(),
        param.to_owned(),
        line.to_string(),
    ];
    verify_catalog(state, authority, &scope)?;
    env.set_result(json!({
        "group": hub, "group_incarnation": birth.to_string(),
        "class": param, "class_incarnation": line.to_string(),
        "incarnation_source": "pinned_catalog_snapshot", "fleet_key": fleet,
        "request_id": request.to_string(), "days": days,
    }));
    let image = installed("fleet_ask").map_err(Failure::context)?;
    let mut command = crate::child_env::command(&image, crate::child_env::Kind::Helper);
    let mut out = tempfile::tempfile().map_err(Failure::io)?;
    let mut err = tempfile::tempfile().map_err(Failure::io)?;
    command
        .current_dir(state)
        .args(["class-history", "json", &fleet])
        .args(scope)
        .arg(days.to_string())
        .arg(request.to_string())
        .stdout(out.try_clone().map_err(Failure::io)?)
        .stderr(err.try_clone().map_err(Failure::io)?);
    env.outcome.effect = Effect::Possible;
    let status = hirsel_host_tools::launch::execute(&mut command, &image).map_err(Failure::io)?;
    if !status.success() {
        let detail =
            helper_output::message(&mut err, &hirsel_host_tools::launch::outcome_text(status))
                .map_err(Failure::io)?;
        return Err(match status.code() {
            Some(1 | 64) => {
                env.outcome.effect = Effect::None;
                Failure::negative(RefusalCode::Conflict, &detail)
            }
            Some(65) => Failure::damaged(detail),
            _ => Failure::blocked(RefusalCode::Unavailable, &detail),
        });
    }
    let receipt = helper_output::document(&mut out)?;
    let fields = receipt
        .as_object()
        .ok_or_else(|| Failure::damaged("missing history receipt"))?;
    env.result_mut()
        .as_object_mut()
        .unwrap()
        .extend(fields.clone());
    env.set_outcome("HorizonPolicyDecided", Effect::Committed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_history_requires_decimal_pins_days_and_request() {
        for (flag, values) in [
            (
                "--group",
                &["", "hub", "hub@0", "hub@+1", "hub@18446744073709551616"][..],
            ),
            ("--class", &["items", "@1", "items@0", "items@-1"][..]),
            ("--days", &["0", "-1", "+1", "4294967296"][..]),
            (
                "--request-id",
                &["-1", "+1", "0x1", "18446744073709551616"][..],
            ),
        ] {
            for value in std::iter::once(None).chain(values.iter().copied().map(Some)) {
                let mut args = vec!["fleet", "class-history", "--json"];
                for (key, valid) in [
                    ("--group", "hub@1"),
                    ("--class", "items@2"),
                    ("--days", "4294967295"),
                    ("--request-id", "0"),
                ] {
                    if key != flag {
                        args.extend([key, valid]);
                    } else if let Some(text) = value {
                        args.extend([key, text]);
                    }
                }
                let hirsel_cli_args::Action::Invoke(hirsel_cli_args::Invocation::Fleet(req)) =
                    hirsel_cli_args::parse(args.iter().copied().map(str::to_owned)).unwrap()
                else {
                    panic!("expected Fleet command")
                };
                args.insert(0, "hirsel");
                assert_eq!(req.rerun(), args);
                let mut env = helper_output::envelope(req.command.name);
                assert_eq!(
                    env.contract,
                    hirsel_host_tools::envelope::ContractMode::Submit
                );
                let error = submit(&req, &mut env).unwrap_err();
                assert_eq!(error.field(), Some(&flag[2..]));
                assert_eq!(error.exit_code(), 2);
                assert_eq!(env.outcome.effect, Effect::None);
            }
        }
    }
}

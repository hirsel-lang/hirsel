//! The standalone launcher cannot invoke a compiler before selecting one.
//! Use the Hirsel command catalogue embedded when building the launcher.
use crate::{Failure, Result};
use hirsel_host_tools::envelope::{ContractMode, Envelope, ExitClass, StreamRecord};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    sync::LazyLock,
};

#[derive(Deserialize)]
struct Command {
    name: String,
    operands: String,
    usage: String,
    description: String,
    options: Vec<Flag>,
    result: Output,
}

#[derive(Deserialize)]
struct Flag {
    names: Vec<String>,
    value: Option<String>,
    description: String,
    multiplicity: String,
}

#[derive(Deserialize)]
struct Output {
    contract: Option<String>,
    exit_codes: Vec<i32>,
    #[serde(default)]
    exit_forwarded: bool,
}

static COMMANDS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Help {
        result: Catalogue,
    }
    #[derive(Deserialize)]
    struct Catalogue {
        commands: Vec<Command>,
    }
    serde_json::from_str::<Help>(include_str!(concat!("../launcher-grammar.", "json")))
        .expect("Hirsel help catalogue")
        .result
        .commands
});

fn find(name: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|row| row.name == name)
}

fn select(args: &[OsString]) -> Option<(&'static Command, &[OsString])> {
    let (first, mut rest) = args.split_first()?;
    let mut command = find(first.to_str()?)?;
    while let Some((word, tail)) = rest.split_first() {
        let Some(child) = word
            .to_str()
            .and_then(|s| find(&format!("{} {s}", command.name)))
        else {
            break;
        };
        command = child;
        rest = tail;
    }
    Some((command, rest))
}

pub fn requires_offline(args: &[OsString]) -> bool {
    if args.is_empty() || matches!(args[0].to_str(), Some("-h" | "--help" | "--version")) {
        return false;
    }
    let Some((command, rest)) = select(args) else {
        return true;
    };
    if matches!(
        command.name.as_str(),
        "lock inspect"
            | "toolchain show"
            | "toolchain list"
            | "toolchain gc"
            | "toolchain override set"
            | "toolchain override unset"
    ) {
        return true;
    }
    for arg in rest {
        if arg == "--offline" || arg == "--frozen" {
            return true;
        }
        if arg == "--" {
            return command.operands != "guest_tail";
        }
    }
    command.operands == "namespace"
}

pub type Options = BTreeMap<&'static str, String>;

#[derive(Default)]
pub struct Request {
    pub positional: Option<String>,
    pub options: Options,
    pub arguments: Vec<OsString>,
}

fn help(command: &Command) {
    println!(
        "Usage: hirsel {}\n\n{}\n\nOptions:",
        command.usage, command.description
    );
    for flag in &command.options {
        let mut label = flag.names.join(", ");
        if let Some(value) = &flag.value {
            label.push(' ');
            label.push_str(value);
        }
        println!("  {label:<34} {}", flag.description);
    }
    let prefix = format!("{} ", command.name);
    let mut children = COMMANDS
        .iter()
        .filter(|row| {
            row.name
                .strip_prefix(&prefix)
                .is_some_and(|s| !s.contains(' '))
        })
        .peekable();
    if children.peek().is_some() {
        println!("\nSubcommands:");
    }
    for child in children {
        println!("  {}\n    {}", child.usage, child.description);
    }
}

/// Only the manager commands and launcher run are consumed before exec.
pub fn parse(args: &[OsString]) -> Result<Option<Request>> {
    let invalid = |detail: String| Failure::input("arguments", detail);
    let (command, rest) = select(args).ok_or_else(|| invalid("unknown command".into()))?;
    let name = &command.name;
    let tail = command.operands == "guest_tail";
    let mut request = Request::default();
    let mut duplicate = None;
    let mut words = rest.iter();
    while let Some(raw) = words.next() {
        let word = raw
            .to_str()
            .ok_or_else(|| invalid("invalid UTF-8 argument".into()))?;
        if tail && word == "--" {
            request.arguments.extend(words.cloned());
            break;
        }
        if word.starts_with('-') && !(tail && word == "-") {
            let flag = command
                .options
                .iter()
                .find(|f| f.names.iter().any(|n| n == word))
                .ok_or_else(|| {
                    invalid(format!(
                        "unknown option `{word}` for {name}; use help {name}"
                    ))
                })?;
            let key = flag.names[0].as_str();
            if key == "--help" {
                help(command);
                return Ok(None);
            }
            let value = match &flag.value {
                None => String::new(),
                Some(meta) => words
                    .next()
                    .and_then(|s| s.to_str())
                    .filter(|s| !s.starts_with('-') || *s == "-" || s.parse::<f64>().is_ok())
                    .ok_or_else(|| invalid(format!("{word} requires {meta}")))?
                    .to_owned(),
            };
            if request.options.insert(key, value).is_some() && flag.multiplicity == "once" {
                duplicate.get_or_insert(key);
            }
        } else if command.operands == "namespace" {
            return Err(invalid(format!("unknown command `{name} {word}`")));
        } else if request.positional.is_none() && (tail || command.operands == "one") {
            request.positional = Some(word.to_owned());
        } else {
            return Err(invalid(format!("unexpected argument `{word}` for {name}")));
        }
    }
    if let Some(key) = duplicate {
        return Err(Failure::input(
            key.trim_start_matches('-'),
            format!("{key} given twice"),
        ));
    }
    if command.operands == "namespace" {
        help(command);
        return Ok(None);
    }
    Ok(Some(request))
}

pub fn default_contract(name: &str) -> ContractMode {
    match find(name).and_then(|c| c.result.contract.as_deref()) {
        Some("execute") => ContractMode::Execute,
        Some("plan") => ContractMode::Plan,
        Some("submit") => ContractMode::Submit,
        Some("wait") => ContractMode::Wait,
        _ => ContractMode::Read,
    }
}

pub fn is_registry(name: &str) -> bool {
    find(name).is_some_and(|c| c.result.exit_codes.contains(&ExitClass::Pending.code()))
}

fn admit(name: &str, code: i32) {
    let declared = find(name).map_or(code == ExitClass::Invalid.code(), |c| {
        c.result.exit_forwarded || c.result.exit_codes.contains(&code)
    });
    assert!(
        code == 101 || declared,
        "undeclared exit {code} for hirsel {name}"
    );
}

pub fn emit_json<R: Serialize>(envelope: &mut Envelope<R>) -> i32 {
    envelope.normalize();
    admit(&envelope.command, envelope.exit);
    println!(
        "{}",
        serde_json::to_string(envelope).expect("CLI envelope serializes")
    );
    envelope.exit
}

pub fn emit_stream_end<R: Serialize>(
    subject: serde_json::Value,
    envelope: &mut Envelope<R>,
) -> i32 {
    let records = StreamRecord::terminal(subject, envelope);
    admit(&envelope.command, envelope.exit);
    for record in records {
        println!(
            "{}",
            serde_json::to_string(&record).expect("CLI stream record serializes")
        );
    }
    envelope.exit
}

pub fn detect_json_invocation<T: AsRef<OsStr>>(args: &[T]) -> Option<(String, bool)> {
    let mut iter = args
        .iter()
        .map(AsRef::as_ref)
        .take_while(|arg| *arg != "--")
        .peekable();
    if iter
        .peek()
        .is_some_and(|arg| arg.as_encoded_bytes().starts_with(b"+"))
    {
        iter.next();
    }
    if iter.peek().is_some_and(|arg| *arg == "-C") {
        iter.next();
        iter.next();
    }
    let before: Vec<&OsStr> = iter.collect();
    let has_json_flag = before.iter().any(|arg| *arg == "--json");

    let words: Vec<&str> = before
        .iter()
        .filter(|arg| !arg.as_encoded_bytes().starts_with(b"-"))
        .take(3)
        .filter_map(|arg| arg.to_str())
        .collect();

    let mut matched: Option<&'static str> = None;
    for len in (1..=words.len()).rev() {
        let candidate = words[..len].join(" ");
        if let Some(spec) = find(&candidate) {
            matched = Some(&spec.name);
            break;
        }
    }

    let implicit_json = matched == Some("sdk json")
        || (matched == Some("fleet sim") && before.contains(&OsStr::new("--placement")));
    if !has_json_flag && !implicit_json {
        return None;
    }

    let command = matched
        .map(str::to_owned)
        .or_else(|| words.first().map(|w| (*w).to_owned()))
        .unwrap_or_else(|| "hirsel".to_owned());
    let stream = matches!(command.as_str(), "dev" | "logs" | "dev trace" | "tail");
    Some((command, stream))
}

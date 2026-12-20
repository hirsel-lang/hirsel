//! The compiler's pure command table, parser and help renderer are linked
//! into the bootstrap reader. Guest arguments stay as native OS strings.
use crate::{Failure, Result, statements::query_bounded};
use hirsel_host_tools::envelope::{ContractMode, Envelope, StreamRecord};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
};

fn command<T: DeserializeOwned>(op: &[u8], args: &[impl AsRef<OsStr>]) -> Result<T> {
    let mut fields: Vec<&[u8]> = vec![b"launcher", op];
    let mut limit = 16 * 1024;
    for arg in args {
        let bytes = arg.as_ref().as_encoded_bytes();
        fields.push(bytes);
        // Allow for JSON escaping in a refusal or a parsed option.
        limit += 6 * bytes.len();
        if bytes == b"--" {
            break;
        }
    }
    let raw = query_bounded(&fields, limit.min(16 << 20))?;
    serde_json::from_slice(&raw).map_err(|_| Failure::integrity("invalid launcher response"))
}

pub fn requires_offline(args: &[OsString]) -> Result<bool> {
    command(b"offline", args)
}

pub type Options = BTreeMap<String, String>;

#[derive(Deserialize)]
pub struct Request {
    pub positional: Option<String>,
    pub options: Options,
    #[serde(skip)]
    pub arguments: Vec<OsString>,
}

pub fn parse(args: &[OsString]) -> Result<Option<Request>> {
    #[derive(Deserialize)]
    enum Action {
        Help(String),
        Invoke(Request),
        Invalid(String, String),
    }
    match command(b"parse", args)? {
        Action::Help(text) => {
            hirsel_guard::output::write(false, format_args!("{text}"));
            Ok(None)
        }
        Action::Invalid(field, detail) => Err(Failure::input(field, detail)),
        Action::Invoke(mut request) => {
            if let Some(i) = args.iter().position(|a| a == "--") {
                request.arguments.extend_from_slice(&args[i + 1..]);
            }
            Ok(Some(request))
        }
    }
}

pub fn startup(args: &[impl AsRef<OsStr>]) -> Option<(String, bool, ContractMode, bool)> {
    let (name, stream, mode, registry): (String, bool, String, bool) =
        command::<Option<_>>(b"startup", args).ok()??;
    let mode = match mode.as_str() {
        "execute" => ContractMode::Execute,
        "plan" => ContractMode::Plan,
        "submit" => ContractMode::Submit,
        "wait" => ContractMode::Wait,
        "read" => ContractMode::Read,
        _ => return None,
    };
    Some((name, stream, mode, registry))
}

fn admit(name: &str, code: i32) {
    assert!(
        command(b"admit", &[name, &code.to_string()]).unwrap_or(false),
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

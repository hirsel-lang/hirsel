use hirsel_host_tools::envelope::{Envelope, StreamRecord};
use serde::Serialize;
use std::ffi::OsStr;

pub fn emit_json<R: Serialize>(envelope: &mut Envelope<R>) -> i32 {
    envelope.normalize();
    crate::exits::admit(&envelope.command, envelope.exit);
    println!(
        "{}",
        serde_json::to_string(envelope).expect("CLI envelope serializes")
    );
    envelope.exit
}

pub fn emit_stream_record(record: &StreamRecord) {
    println!(
        "{}",
        serde_json::to_string(record).expect("CLI stream record serializes")
    );
}

pub fn emit_stream_end<R: Serialize>(
    subject: serde_json::Value,
    envelope: &mut Envelope<R>,
) -> i32 {
    let records = StreamRecord::terminal(subject, envelope);
    crate::exits::admit(&envelope.command, envelope.exit);
    for record in records {
        emit_stream_record(&record);
    }
    envelope.exit
}

pub fn is_stream_command(command: &str) -> bool {
    matches!(command, "dev" | "logs" | "dev trace" | "tail")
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
        if let Some(spec) = crate::help_text::find(&candidate) {
            matched = Some(spec.name);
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
    let stream = is_stream_command(&command);
    Some((command, stream))
}

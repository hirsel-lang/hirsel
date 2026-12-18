use super::catalog::Kind;
use super::query::Query;
use super::session::{Cancel, EntryRequest, call};
use super::*;
use hirsel_cli_args::{McpOption, Request};
use std::collections::{BTreeSet, HashMap};
use std::io::BufRead;
use std::sync::{Arc, Mutex};
use std::thread;

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
const URI_PREFIX: &str = "hirsel://place/";
const GUIDANCE: &str = "The Place may or may not have applied this call. Read the Place's state before deciding whether to call again.";

pub(crate) fn run(request: Request<McpOption>) -> Result<i32, Error> {
    if request
        .options
        .iter()
        .any(|o| matches!(o, McpOption::Instance(_)))
    {
        let (session, entries) = installed::Session::open(request.options)?;
        let mut tools = vec![];
        let mut resources = vec![];
        let mut names = BTreeSet::new();
        for (index, entry) in entries.iter().enumerate() {
            if entry.kind == Kind::Query {
                resources.push(index)
            } else if names.insert(tool_name(entry)) {
                tools.push(index)
            } else {
                return Err("ambiguous installed App tool name".into());
            }
        }
        let drive = Drive {
            entries,
            tools,
            resources,
            source: Source::Installed(session),
        };
        return drive.serve(std::io::stdin().lock());
    }
    let mut settings = settings::Assignments::default();
    let mut url = None;
    let mut credential_env = None;
    let mut allowed = BTreeSet::new();
    for option in request.options {
        match option {
            McpOption::Instance(_)
            | McpOption::AppTenant(_)
            | McpOption::Context(_)
            | McpOption::DevMember(_) => return Err("installed App MCP requires --instance".into()),
            McpOption::Setting(value) => settings.insert(&value)?,
            McpOption::Url(value) => url = Some(value),
            McpOption::CredentialEnv(value) => credential_env = Some(value),
            McpOption::DriveAllow(value) => {
                allowed.insert(value);
            }
        }
    }
    let timeout = call_timeout(settings)?;
    let url = Url::parse(&url.ok_or("mcp requires --url with a ws:// or wss:// Place address")?)?;
    let credential =
        super::credential(&credential_env.ok_or("mcp requires --credential-env VAR")?)?;
    let catalog = Catalog::fetch(&url, timeout)?;
    let drive = Drive::new(catalog, url, credential, timeout, &allowed)?;
    drive.serve(std::io::stdin().lock())
}

struct Exposed<'a> {
    name: String,
    entry: &'a Entry,
}

enum Source {
    Place {
        launch: Launch,
        url: Url,
        frame: Schema,
        credential: Vec<u8>,
        timeout: Duration,
    },
    Installed(Option<installed::Session>),
}

struct Drive {
    entries: Vec<Entry>,
    source: Source,
    tools: Vec<usize>,
    resources: Vec<usize>,
}

impl Drive {
    fn new(
        catalog: Catalog,
        url: Url,
        credential: Vec<u8>,
        timeout: Duration,
        allowed: &BTreeSet<String>,
    ) -> Result<Self, Error> {
        let mut tools = Vec::new();
        let mut resources = Vec::new();
        let mut names = BTreeSet::new();
        let mut unmatched = allowed.clone();
        for (index, entry) in catalog.entries.iter().enumerate() {
            let path = entry.path();
            let mutation = matches!(entry.kind, Kind::Transact | Kind::Granted);
            if mutation && !unmatched.remove(&path) {
                continue;
            }
            match entry.kind {
                Kind::Compute | Kind::Transact | Kind::Granted => {
                    if !names.insert(tool_name(entry)) {
                        return Err(format!(
                            "two entries share the tool name `{}`",
                            tool_name(entry)
                        )
                        .into());
                    }
                    tools.push(index);
                }
                Kind::Query => resources.push(index),
                Kind::Room | Kind::Event => {}
            }
        }
        if let Some(path) = unmatched.into_iter().next() {
            return Err(
                format!("--allow {path} names no transact or granted entry of the Place").into(),
            );
        }
        Ok(Self {
            entries: catalog.entries,
            source: Source::Place {
                launch: catalog.launch,
                url,
                frame: Schema::read(hirsel_bundled::FRAME_SCHEMA)?,
                credential,
                timeout,
            },
            tools,
            resources,
        })
    }

    fn request<'a>(&'a self, entry: &'a Entry, cancel: &Cancel) -> Result<EntryRequest<'a>, Error> {
        let Source::Place {
            launch,
            url,
            frame,
            credential,
            timeout,
        } = &self.source
        else {
            return Err("live subscriptions are unavailable for installed Apps".into());
        };
        Ok(EntryRequest {
            url,
            frame,
            launch,
            entry,
            timeout: *timeout,
            credential: Some(credential),
            cancel: Some(cancel.clone()),
        })
    }

    fn tools(&self) -> impl Iterator<Item = Exposed<'_>> {
        self.tools.iter().map(|&i| {
            let entry = &self.entries[i];
            Exposed {
                name: tool_name(entry),
                entry,
            }
        })
    }

    fn resources(&self) -> impl Iterator<Item = Exposed<'_>> {
        self.resources.iter().map(|&i| {
            let entry = &self.entries[i];
            Exposed {
                name: entry.path(),
                entry,
            }
        })
    }

    fn serve(&self, input: impl BufRead) -> Result<i32, Error> {
        let out = Output::default();
        let calls: Mutex<HashMap<String, Cancel>> = Mutex::default();
        let watches: Mutex<HashMap<String, Cancel>> = Mutex::default();
        thread::scope(|scope| -> Result<i32, Error> {
            for line in input.lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                let message: Value = match serde_json::from_str(&line) {
                    Ok(message) => message,
                    Err(error) => {
                        out.error(&Value::Null, -32700, &error.to_string());
                        continue;
                    }
                };
                let id = message.get("id").cloned();
                let method = message["method"].as_str().unwrap_or_default();
                let params = message.get("params").cloned().unwrap_or(Value::Null);
                let Some(id) = id else {
                    if method == "notifications/cancelled" {
                        let key = params["requestId"].to_string();
                        if let Some(cancel) = lock(&calls).remove(&key) {
                            cancel.cancel();
                        }
                    }
                    continue;
                };
                match method {
                    "initialize" => {
                        let asked = params["protocolVersion"].as_str().unwrap_or_default();
                        let version = VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]);
                        out.result(&id, json!({
                            "protocolVersion": version,
                            "capabilities": {"tools": {}, "resources": {"subscribe": matches!(self.source,Source::Place{..})}},
                            "serverInfo": {"name": "hirsel-drive", "version": env!("CARGO_PKG_VERSION")},
                        }));
                    }
                    "ping" => out.result(&id, json!({})),
                    "tools/list" => match self.tool_list() {
                        Ok(tools) => out.result(&id, json!({"tools": tools})),
                        Err(error) => out.error(&id, -32603, &error.to_string()),
                    },
                    "resources/list" => out.result(&id, json!({"resources": self.resources()
                        .filter(|r| unit_args(r.entry))
                        .map(|r| json!({"uri": resource_uri(r.entry), "name": r.name, "mimeType": "application/json"}))
                        .collect::<Vec<_>>()})),
                    "resources/templates/list" => out.result(&id, json!({"resourceTemplates": self.resources()
                        .filter(|r| !unit_args(r.entry))
                        .map(|r| json!({"uriTemplate": format!("{}{{?args}}", resource_uri(r.entry)), "name": r.name, "mimeType": "application/json"}))
                        .collect::<Vec<_>>()})),
                    "tools/call" => {
                        let cancel = Cancel::default();
                        let key = id.to_string();
                        lock(&calls).insert(key.clone(), cancel.clone());
                        let (out, calls) = (&out, &calls);
                        scope.spawn(move || {
                            let reply = self.call(&params, &cancel);
                            // A cancelled request receives no response.
                            if lock(calls).remove(&key).is_some() {
                                match reply {
                                    Ok(result) => out.result(&id, result),
                                    Err(error) => out.error(&id, -32602, &error.to_string()),
                                }
                            }
                        });
                    }
                    "resources/read" => {
                        let (out, cancel) = (&out, Cancel::default());
                        scope.spawn(move || match self.read(&params, &cancel) {
                            Ok(result) => out.result(&id, result),
                            Err((code, message, data)) => out.error_data(&id, code, &message, data),
                        });
                    }
                    "resources/subscribe" if matches!(self.source,Source::Place{..}) => {
                        let uri = params["uri"].as_str().unwrap_or_default().to_owned();
                        let cancel = Cancel::default();
                        if let Some(old) = lock(&watches).insert(uri.clone(), cancel.clone()) {
                            old.cancel();
                        }
                        let (out, watches) = (&out, &watches);
                        scope.spawn(move || {
                            let watching = self.watch(&uri, &cancel, out, &id);
                            if let Err((code, message, data)) = watching {
                                out.error_data(&id, code, &message, data);
                            }
                            let mut watches = lock(watches);
                            if watches.get(&uri).is_some_and(|c| Arc::ptr_eq(&c.0, &cancel.0)) {
                                watches.remove(&uri);
                            }
                        });
                    }
                    "resources/unsubscribe" => {
                        let uri = params["uri"].as_str().unwrap_or_default();
                        if let Some(cancel) = lock(&watches).remove(uri) {
                            cancel.cancel();
                        }
                        out.result(&id, json!({}));
                    }
                    _ => out.error(&id, -32601, &format!("method `{method}` is not supported")),
                }
            }
            for (_, cancel) in lock(&calls).drain() {
                cancel.cancel();
            }
            for (_, cancel) in lock(&watches).drain() {
                cancel.cancel();
            }
            Ok(0)
        })
    }

    fn tool_list(&self) -> Result<Vec<Value>, Error> {
        self.tools()
            .map(|tool| {
                let (description, schema): (String, String) =
                    run_mcp_schema(4, public_entry(tool.entry))?;
                let input: Value = serde_json::from_str(&schema)?;
                Ok(json!({"name": tool.name, "description": description, "inputSchema": input}))
            })
            .collect()
    }

    fn call(&self, params: &Value, cancel: &Cancel) -> Result<Value, Error> {
        let name = params["name"].as_str().ok_or("tools/call has no name")?;
        let Some(tool) = self.tools().find(|tool| tool.name == name) else {
            return Err(format!("unknown tool `{name}`").into());
        };
        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let argument = match schema_arguments(&tool.entry.args, arguments) {
            Ok(argument) => argument,
            Err(error) => {
                return Ok(tool_error(
                    json!({"tag": "Invalid", "reason": error.to_string()}),
                ));
            }
        };
        let mut fate = if let Source::Installed(Some(session)) = &self.source {
            match session.send(tool.entry, argument, cancel) {
                Ok(fate) => fate,
                Err(error) => {
                    return Ok(tool_error(
                        json!({"tag":"LocallyUnknown","reason":error.to_string(),"guidance":GUIDANCE}),
                    ));
                }
            }
        } else {
            match call(self.request(tool.entry, cancel)?, &argument, None) {
                Ok(outcome) => decode_outcome(&tool.entry.result, outcome)?,
                Err(error) => {
                    return Ok(tool_error(
                        json!({"tag": "NotSent", "reason": error.to_string()}),
                    ));
                }
            }
        };
        if matches!(fate["tag"].as_str(), Some("InDoubt" | "LocallyUnknown")) {
            fate["guidance"] = json!(GUIDANCE);
        }
        Ok(if fate["tag"] == "Returned" {
            tool_result(fate, false)
        } else {
            tool_error(fate)
        })
    }

    fn resource(&self, uri: &str) -> Result<(&Entry, Vec<u8>), ReadError> {
        let (path, query) = uri.split_once('?').unwrap_or((uri, ""));
        let entry = path
            .strip_prefix(URI_PREFIX)
            .and_then(|path| self.resources().find(|r| r.name == path))
            .map(|r| r.entry)
            .ok_or_else(|| (-32002, format!("resource `{uri}` is not served"), None))?;
        let args = query
            .split('&')
            .find_map(|pair| pair.strip_prefix("args="))
            .map(percent_decode)
            .transpose()
            .map_err(|error| (-32602, error, None))?;
        let value = match args {
            Some(text) => serde_json::from_str(&text)
                .map_err(|e| (-32602, format!("resource args: {e}"), None))?,
            None if unit_args(entry) => Value::Null,
            None => return Err((-32602, "this resource requires ?args=JSON".into(), None)),
        };
        let argument = encode(&entry.args, &value)
            .map_err(|e| (-32602, format!("resource args: {e}"), None))?;
        Ok((entry, argument))
    }

    fn read(&self, params: &Value, cancel: &Cancel) -> Result<Value, ReadError> {
        let uri = params["uri"].as_str().unwrap_or_default();
        let (entry, argument) = self.resource(uri)?;
        if let Source::Installed(Some(session)) = &self.source {
            let cut = session.send(entry, argument, cancel).map_err(internal)?;
            return Ok(
                json!({"contents":[{"uri":uri,"mimeType":"application/json","text":cut.to_string()}]}),
            );
        }
        let mut query = Query::start(self.request(entry, cancel).map_err(internal)?, &argument)
            .map_err(internal)?;
        loop {
            let unit = query.next().map_err(internal)?;
            if query.ended() {
                return Err((-32603, "the query ended".into(), Some(unit)));
            }
            if unit["tag"] == "Cut" {
                return Ok(
                    json!({"contents": [{"uri": uri, "mimeType": "application/json", "text": unit.to_string()}]}),
                );
            }
        }
    }

    fn watch(&self, uri: &str, cancel: &Cancel, out: &Output, id: &Value) -> Result<(), ReadError> {
        let (entry, argument) = self.resource(uri)?;
        let mut query = Query::start(self.request(entry, cancel).map_err(internal)?, &argument)
            .map_err(internal)?;
        let mut answered = false;
        loop {
            let unit = match query.next() {
                Ok(unit) => unit,
                Err(_) if answered => return Ok(()),
                Err(error) => return Err(internal(error)),
            };
            if !answered {
                if query.ended() {
                    return Err((-32603, "the query ended".into(), Some(unit)));
                }
                if unit["tag"] == "Cut" {
                    out.result(id, json!({}));
                    answered = true;
                }
                continue;
            }
            if cancel.cancelled() {
                return Ok(());
            }
            out.notify("notifications/resources/updated", json!({"uri": uri}));
            if query.ended() {
                return Ok(());
            }
        }
    }
}

type ReadError = (i64, String, Option<Value>);

fn internal(error: Error) -> ReadError {
    (-32603, error.to_string(), None)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

fn tool_result(fate: Value, error: bool) -> Value {
    json!({"content": [{"type": "text", "text": fate.to_string()}], "structuredContent": fate, "isError": error})
}

fn tool_error(fate: Value) -> Value {
    tool_result(fate, true)
}

fn tool_name(entry: &Entry) -> String {
    entry.path().replace('/', ".")
}

fn resource_uri(entry: &Entry) -> String {
    format!("{URI_PREFIX}{}", entry.path())
}

fn unit_args(entry: &Entry) -> bool {
    entry.args.root() == &json!([0])
}

fn percent_decode(text: &str) -> Result<String, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'%' => {
                let pair = text
                    .get(at + 1..at + 3)
                    .ok_or("truncated percent escape in args")?;
                out.push(
                    u8::from_str_radix(pair, 16).map_err(|_| "invalid percent escape in args")?,
                );
                at += 3;
            }
            b'+' => {
                out.push(b' ');
                at += 1;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "args are not UTF-8".into())
}

#[derive(Default)]
struct Output(Mutex<()>);

impl Output {
    fn send(&self, message: Value) {
        let _guard = lock(&self.0);
        let mut stdout = hirsel_guard::output::stdout().lock();
        let _ = writeln!(stdout, "{message}");
        let _ = stdout.flush();
    }

    fn result(&self, id: &Value, result: Value) {
        self.send(json!({"jsonrpc": "2.0", "id": id, "result": result}));
    }

    fn error(&self, id: &Value, code: i64, message: &str) {
        self.error_data(id, code, message, None);
    }

    fn error_data(&self, id: &Value, code: i64, message: &str, data: Option<Value>) {
        let mut error = json!({"code": code, "message": message});
        if let Some(data) = data {
            error["data"] = data;
        }
        self.send(json!({"jsonrpc": "2.0", "id": id, "error": error}));
    }

    fn notify(&self, method: &str, params: Value) {
        self.send(json!({"jsonrpc": "2.0", "method": method, "params": params}));
    }
}

fn public_entry(entry: &Entry) -> Value {
    json!({
        "path": entry.path(), "kind": entry.kind,
        "root": entry.args.root(), "definitions": entry.args.definitions(),
        "result": entry.result,
        "slots": entry.slots.iter().map(|s| json!({"name": s.name, "key": s.key, "value": s.value})).collect::<Vec<_>>(),
        "room": entry.room.as_ref().map(|r| json!({"state": r.state, "message": r.message})),
        "event": entry.event.as_ref().map(|e| &e.payload)
    })
}

pub(super) fn listing(catalog: &Catalog) -> Result<String, Error> {
    let mut doc = json!({"target": catalog.launch.target, "n_place": catalog.launch.n_place});
    doc["entries"] = Value::Array(catalog.entries.iter().map(public_entry).collect());
    run_mcp_schema(2, doc)
}

pub(super) fn entry_help(entry: &Entry) -> Result<String, Error> {
    run_mcp_schema(3, public_entry(entry))
}

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn run_mcp_schema<T: serde::de::DeserializeOwned>(mode: u8, payload: Value) -> Result<T, Error> {
    static PROGRAM: std::sync::LazyLock<Result<Box<Program>, String>> =
        std::sync::LazyLock::new(|| {
            Ok(Box::new(hirsel_core_eval::validate::prepare_program(
                "hirsel.mcp-schema.v1",
                include_bytes!(concat!("../../mcp-schema.", "ir")),
                include_bytes!(concat!("../../mcp-schema.", "digest")),
            )?))
        });
    let mut input = vec![mode];
    serde_json::to_writer(&mut input, &payload)?;
    let reply = PROGRAM.as_ref().map_err(Clone::clone)?(input)?;
    match reply.split_first() {
        Some((0, body)) => Ok(serde_json::from_slice(body)?),
        Some((1, reason)) => Err(String::from_utf8_lossy(reason).into_owned().into()),
        _ => Err("malformed mcp-schema reply".into()),
    }
}

#[cfg(test)]
fn input_schema(schema: &Schema) -> Result<Value, Error> {
    run_mcp_schema(
        0,
        json!({
            "root": schema.root(),
            "definitions": schema.definitions(),
        }),
    )
}

fn schema_arguments(schema: &Schema, arguments: Value) -> Result<Vec<u8>, Error> {
    let value = run_mcp_schema(
        1,
        json!({
            "root": schema.root(),
            "definitions": schema.definitions(),
            "arguments": arguments,
        }),
    )?;
    Ok(encode(schema, &value)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_catalog_and_tool_descriptions() {
        let args = Schema::read(
            b"\x03\x03\0\0\0\
              \x06\0\0\0m.Args\0\0\0\0\0\x04\0\0\0\
              \0\x04\0\0\0pick\x13\x01\0\0\0\
              \x01\x04\0\0\0gone\x06\
              \0\x04\0\0\0unit\0\
              \0\x03\0\0\0raw\x0e\x03\
              \x08\0\0\0m/Choice\0\0\0\0\x01\x04\0\0\0\
              \0\x05\0\0\0Empty\0\0\0\0\
              \x01\x04\0\0\0Drop\x01\0\0\0\x06\
              \0\x03\0\0\0One\x01\0\0\0\x13\x02\0\0\0\
              \0\x04\0\0\0Pair\x02\0\0\0\x10\x01\x11\x0d\x07\
              \x06\0\0\0m/Code\0\0\0\0\x02\x05\
              \x13\0\0\0\0",
        )
        .unwrap();
        let unit = Schema::read(&[3, 0, 0, 0, 0, 0]).unwrap();
        let result = Schema::read(b"\x03\0\0\0\0\x12\x02\0\0\0\x0f\x0d\x0e\x06\x14").unwrap();
        let code =
            Schema::read(b"\x03\x01\0\0\0\x06\0\0\0m/Code\0\0\0\0\x02\x05\x13\0\0\0\0").unwrap();
        let row = |name: &str, kind: &str, args: &Schema, result: &Schema| {
            json!({
                "kind":kind,"module":["a.b"],"name":name,
                "identity":format!("\x03app@1/a%2Eb/{}(take A)->B",name.replace('/',"%2F")).as_bytes(),
                "args":args,"result":result,"args_fp":"1","result_fp":"2","slots":[]
            })
        };
        let mut query = row("read", "query", &unit, &unit);
        query["slots"] = json!([{"name":"rows","kind":"table","disclosure":"opaque",
            "key":Schema::read(&[4,0,0,0,0,21,3]).unwrap(),"value":code}]);
        let mut room = row("room", "room", &code, &unit);
        room["room"] = json!({"state":code,"message":result});
        let mut event = row("event", "event", &unit, &unit);
        event["event"] = json!({"payload":code});
        let manifest = json!({
            "version":2,"launch":{"digest":[],"target":"test","n_place":"17"},
            "entries":[row("c/d","compute",&args,&result), query, room, event, row("ping","compute",&unit,&code)]
        });
        let catalog = Catalog::read(manifest.to_string().as_bytes()).unwrap();
        let list = listing(&catalog).unwrap();
        let drive = Drive::new(
            catalog,
            Url::parse("ws://127.0.0.1:1/").unwrap(),
            vec![],
            Duration::from_secs(1),
            &BTreeSet::new(),
        )
        .unwrap();
        let tools = drive.tool_list().unwrap();
        assert_eq!(
            list,
            concat!(
                "Entries (target test, n_place 17):\n",
                "  a%2Eb/c%2Fd (compute) --pick Choice --raw Bytes -> (Map[String, List[u64]], Never)\n",
                "  a%2Eb/read (query) -> (), rows: rows[?, Code]\n",
                "  a%2Eb/room (room) --arg Code -> (), state: Code, message: (Map[String, List[u64]], Never)\n",
                "  a%2Eb/event (event) -> (), event: Code\n",
                "  a%2Eb/ping (compute) -> Code\n",
                "\n",
                "Use -- MODULE/NAME --help for one entry's flags and types.\n",
            )
        );
        let footer = "Composite values are JSON; see docs/spec/sdk.md, \"Calling an entry from the terminal\".\n";
        let expected = [
            "a%2Eb/c%2Fd (compute)\n  --pick Choice\n  --raw Bytes\nreturns (Map[String, List[u64]], Never)\n  Args = { pick: Choice, unit: (), raw: Bytes }\n  Choice = Empty | One(Code) | Pair(Option[bool], Result[String, i8])\n  Code = via u32\n",
            "a%2Eb/read (query)\n  (no flags)\nreturns (), rows: rows[?, Code]\n  Code = via u32\n",
            "a%2Eb/room (room)\n  --arg Code\nreturns (), state: Code, message: (Map[String, List[u64]], Never)\n  Code = via u32\n  Code = via u32\n",
            "a%2Eb/event (event)\n  (no flags)\nreturns (), event: Code\n  Code = via u32\n",
            "a%2Eb/ping (compute)\n  (no flags)\nreturns Code\n  Code = via u32\n",
        ];
        for (entry, text) in drive.entries.iter().zip(expected) {
            assert_eq!(entry_help(entry).unwrap(), format!("{text}{footer}"));
        }
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["name"], "a%2Eb.c%2Fd");
        assert_eq!(
            tools[0]["description"],
            "compute a%2Eb/c%2Fd -> (Map[String, List[u64]], Never)"
        );
        assert_eq!(tools[1]["name"], "a%2Eb.ping");
        assert_eq!(tools[1]["description"], "compute a%2Eb/ping -> Code");
    }

    #[test]
    fn mcp_schema_projects_unit_scalar_and_record_inputs() {
        let unit = Schema::value(json!([0]), vec![]);
        assert_eq!(
            input_schema(&unit).unwrap(),
            json!({
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": false
            })
        );
        assert_eq!(
            schema_arguments(&unit, json!({})).unwrap(),
            Vec::<u8>::new()
        );

        let scalar = Schema::value(json!([6]), vec![]);
        assert_eq!(
            input_schema(&scalar).unwrap(),
            json!({
                "type": "object",
                "properties": {
                    "arg": {"type": "integer", "minimum": 0, "maximum": u64::MAX}
                },
                "required": ["arg"],
                "additionalProperties": false
            })
        );
        assert_eq!(
            schema_arguments(&scalar, json!({"arg": 4})).unwrap(),
            4u64.to_le_bytes()
        );
        assert_eq!(
            schema_arguments(&scalar, json!({"wrong": 4}))
                .unwrap_err()
                .to_string(),
            "expected tool argument `arg`"
        );
        assert_eq!(
            schema_arguments(&scalar, json!(4)).unwrap_err().to_string(),
            "tool arguments must be an object"
        );

        let record = Schema::value(
            json!([19, 0]),
            vec![json!({
                "kind": 0,
                "name": "Args",
                "body": [
                    {"name": "b", "type": [13], "removed": false},
                    {"name": "gone", "type": [1], "removed": true},
                    {"name": "a", "type": [3], "removed": false}
                ]
            })],
        );
        let projected = input_schema(&record).unwrap();
        assert_eq!(projected["required"], json!(["a", "b"]));
        assert!(projected["$defs"]["0"]["properties"].get("gone").is_none());
        assert_eq!(
            schema_arguments(&record, json!({"a": 7, "b": "hi"})).unwrap(),
            encode(&record, &json!({"a": 7, "b": "hi"})).unwrap()
        );
    }

    #[test]
    fn mcp_schema_projects_variants_bytes_and_refuses_invalid_codec() {
        let variant = Schema::read(
            b"\x03\x01\0\0\0\x06\0\0\0Choice\0\0\0\0\x01\x04\0\0\0\
              \0\x05\0\0\0Empty\0\0\0\0\
              \x01\x04\0\0\0Drop\x01\0\0\0\x06\
              \0\x03\0\0\0Raw\x01\0\0\0\x0e\x03\
              \0\x04\0\0\0Pair\x02\0\0\0\x10\x01\x11\x0d\x07\
              \x13\0\0\0\0",
        )
        .unwrap();
        let manifest = json!({
            "version": 2, "launch": {"digest": [], "target": "test", "n_place": "0"},
            "entries": [{
                "kind": "compute", "module": ["m"], "name": "pick",
                "identity": b"\x03app@1/m/pick(take app@1/m/Choice)->u64".to_vec(),
                "args": variant, "result": Schema::read(&[3, 0, 0, 0, 0, 6]).unwrap(),
                "args_fp": "1", "result_fp": "2", "slots": []
            }]
        });
        let mut drive = Drive::new(
            Catalog::read(manifest.to_string().as_bytes()).unwrap(),
            Url::parse("ws://127.0.0.1:1/").unwrap(),
            vec![],
            Duration::from_secs(1),
            &BTreeSet::new(),
        )
        .unwrap();
        let tools = drive.tool_list().unwrap();
        assert_eq!(tools[0]["name"], "m.pick");
        let projected = &tools[0]["inputSchema"];
        assert_eq!(projected["properties"]["arg"]["$ref"], "#/$defs/0");
        assert_eq!(projected["required"], json!(["arg"]));
        let one_of = projected["$defs"]["0"]["oneOf"].as_array().unwrap();
        assert_eq!(one_of.len(), 3);
        assert_eq!(one_of[0]["properties"], json!({"tag": {"const": "Empty"}}));
        assert_eq!(one_of[0]["required"], json!(["tag"]));
        assert_eq!(one_of[1]["properties"]["tag"]["const"], "Raw");
        assert_eq!(one_of[1]["required"], json!(["tag", "value"]));
        assert_eq!(
            one_of[1]["properties"]["value"],
            json!({"type": "string", "pattern": "^(?:[0-9a-fA-F]{2})*$"})
        );
        assert_eq!(one_of[2]["properties"]["tag"]["const"], "Pair");
        assert_eq!(one_of[2]["required"], json!(["tag", "values"]));
        let tuple = &one_of[2]["properties"]["values"];
        assert_eq!(tuple["minItems"], 2);
        assert_eq!(tuple["maxItems"], 2);
        assert_eq!(tuple["items"], false);
        let option = &tuple["prefixItems"][0]["oneOf"];
        let result = &tuple["prefixItems"][1]["oneOf"];
        assert_eq!(option[0]["properties"]["tag"]["const"], "None");
        assert_eq!(option[1]["properties"]["tag"]["const"], "Some");
        assert_eq!(option[1]["properties"]["value"]["type"], "boolean");
        assert_eq!(result[0]["properties"]["tag"]["const"], "Ok");
        assert_eq!(result[0]["properties"]["value"]["type"], "string");
        assert_eq!(result[1]["properties"]["tag"]["const"], "Error");
        assert_eq!(result[1]["properties"]["value"]["minimum"], -128);

        let args = &drive.entries[0].args;
        let argument = |value: Value| schema_arguments(args, json!({"arg": value}));
        for (value, bytes) in [
            (json!({"tag": "Empty"}), vec![0, 0, 0, 0]),
            (
                json!({"tag": "Raw", "value": "00ff"}),
                vec![2, 0, 0, 0, 2, 0, 0, 0, 0, 255],
            ),
            (
                json!({"tag": "Pair", "values": [{"tag":"Some","value":true},{"tag":"Error","value":-2}]}),
                vec![3, 0, 0, 0, 1, 0, 0, 0, 1, 1, 0, 0, 0, 254],
            ),
            (
                json!({"tag": "Pair", "values": [{"tag":"None"},{"tag":"Ok","value":"a"}]}),
                vec![3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, b'a'],
            ),
        ] {
            assert_eq!(argument(value.clone()).unwrap(), bytes);
            assert_eq!(decode(args, &bytes).unwrap(), value);
        }
        for (value, reason) in [
            (
                json!({"tag":"Empty","value":0}),
                ".Empty: unexpected key \"value\"",
            ),
            (
                json!({"tag":"Drop"}),
                "value expected Choice, got {\"tag\":\"Drop\"}",
            ),
            (json!({"tag":"Raw"}), ".Raw: needs \"value\""),
            (
                json!({"tag":"Pair","values":[{"tag":"None"}]}),
                ".Pair: needs \"values\" with 2 items",
            ),
            (
                json!({"tag":"Pair","values":[{"tag":"Some"},{"tag":"Ok","value":"a"}]}),
                ".Pair[0]: Some needs \"value\"",
            ),
            (
                json!({"tag":"Pair","values":[{"tag":"None"},{"tag":"Error","value":128}]}),
                ".Pair[1].Error: 128 is outside -128..=127",
            ),
        ] {
            assert_eq!(argument(value).unwrap_err().to_string(), reason);
        }

        let bad = Schema::value(json!([99]), vec![]);
        assert_eq!(
            input_schema(&bad).unwrap_err().to_string(),
            "unsupported codec type"
        );
        drive.entries[0].args = bad;
        assert_eq!(
            drive.tool_list().unwrap_err().to_string(),
            "unsupported codec type"
        );
    }
}

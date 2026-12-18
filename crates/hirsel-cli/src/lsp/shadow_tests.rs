use super::{Client, driver, file_uri, folder, point};
use serde_json::{Value, json};
use std::fs;

const LIGHT: &str = "type Light = Red | Amber | Green(u64)\n";

const CASES: &str = concat!(
    "fn twice(l: Light) -> u64 { match l { Green(n) => n, Red => 1u64, Green(m) => m, Amber => 2u64 } }\n",
    "fn late(l: Light) -> u64 { match l { Red => 1u64, _ => 2u64, Amber => 3u64 } }\n",
    "fn guard(l: Light) -> u64 { match l { Green(n) if n > 3u64 => n, Green(m) => m, _ => 0u64 } }\n",
    "fn guardall(l: Light) -> u64 { match l { _ if true => 1u64, Red => 2u64, _ => 0u64 } }\n",
    "fn ranges(n: u8) -> u64 { match n { 0..=99 => 1u64, 10..=19 => 2u64, _ => 3u64 } }\n",
    "fn never(r: Result[u64, Never]) -> u64 { match r { Ok(n) => n, _ => 0u64, Error(_) => 1u64 } }\n",
    "fn generic[T](o: Option[T]) -> u64 { match o { Some(_) => 1u64, Some(_) => 2u64, None => 0u64 } }\n",
    "fn poisoned(l: Light) -> u64 { match l { Missing => 1u64, Red => 2u64, _ => 0u64 } }\n",
);

const LATE: &str = "fn late(l: Light) -> u64 { match l { Red => 1u64, _ => 2u64, Amber => 3u64 } }";
const LATE_FIXED: &str =
    "fn late(l: Light) -> u64 { match l { Red => 1u64, Amber => 3u64, _ => 2u64 } }";
const MISSING: &str = "fn missing(l: Light) -> u64 { match l { Red => 1u64, Red => 2u64 } }\n";
const COMPLETED: &str =
    "fn missing(l: Light) -> u64 { match l { Red => 1u64, Red => 2u64, _ => 0u64 } }\n";

fn row(source: &str, item: &str) -> usize {
    source
        .lines()
        .position(|line| line.starts_with(item))
        .unwrap()
}

fn range(source: &str, item: &str, (nth, needle): (usize, &str)) -> Value {
    let row = row(source, item);
    let line = source.lines().nth(row).unwrap();
    let start = line.match_indices(needle).nth(nth).unwrap().0;
    json!({
        "start": point(line, start, row, "utf-16"),
        "end": point(line, start + needle.len(), row, "utf-16"),
    })
}

fn advice(
    source: &str,
    uri: &str,
    item: &str,
    earlier: (usize, &str),
    later: (usize, &str),
) -> Value {
    json!({
        "range": range(source, item, later),
        "severity": 2,
        "tags": [1],
        "source": "hirsel",
        "code": "shadowed_arm",
        "message": "this arm never runs: an earlier arm matches every value it could",
        "relatedInformation": [{
            "location": {"uri": uri, "range": range(source, item, earlier)},
            "message": "the earlier arm matches first",
        }],
    })
}

struct Published {
    refusals: Vec<Value>,
    advice: Vec<Value>,
}

fn published(diagnostics: Value) -> Published {
    let (refusals, mut advice): (Vec<_>, Vec<_>) = diagnostics
        .as_array()
        .unwrap()
        .iter()
        .cloned()
        .partition(|d| d["code"] != "shadowed_arm");
    for d in &mut advice {
        // The fix generation the server stamps on every row of a file with offers.
        d.as_object_mut().unwrap().remove("data");
    }
    advice.sort_by_key(|d| d["range"]["start"]["line"].as_u64());
    Published { refusals, advice }
}

/// Opens the cases, then replaces the document with one that shifts every
/// item down a line, removes `late`'s shadowing and completes `missing`.
fn session(options: Option<Value>) -> (String, [Published; 2]) {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let workspace = root.join("workspace");
    fs::create_dir(&workspace).unwrap();
    let path = root.join("arms.hirsel");
    let mut client = Client::start(&driver(), &root, &root.join("cache"));
    let mut params = json!({"workspaceFolders": [folder(&workspace)]});
    if let Some(options) = options {
        params["initializationOptions"] = options;
    }
    client.request(1, "initialize", params);
    assert!(client.response(1)["result"].is_object());
    client.open(&path, &fresh());
    let first = published(client.diagnostics(&path, Some(1)));
    client.change(&path, 2, json!([{"text": updated()}]));
    let second = published(client.diagnostics(&path, Some(2)));
    client.shutdown(3);
    (file_uri(&path), [first, second])
}

fn fresh() -> String {
    format!("{LIGHT}{CASES}{MISSING}")
}

fn updated() -> String {
    format!(
        "fn first() -> u64 {{ 0u64 }}\n{LIGHT}{}{COMPLETED}",
        CASES.replace(LATE, LATE_FIXED)
    )
}

fn refused_rows(source: &str, refusals: &[Value]) -> Vec<(usize, String)> {
    let mut rows: Vec<_> = refusals
        .iter()
        .map(|d| {
            let line = d["range"]["start"]["line"].as_u64().unwrap() as usize;
            let item = source.lines().nth(line).unwrap();
            (line, item.split('(').next().unwrap().to_owned())
        })
        .collect();
    rows.sort();
    rows.dedup();
    rows
}

#[test]
fn stdio_shadowed_arm_advice_is_opt_in_and_follows_edits() {
    let (_, default) = session(None);
    let (uri, opted) = session(Some(json!({"shadowedArms": true})));
    for (plain, opted) in default.iter().zip(&opted) {
        assert!(
            plain.advice.is_empty(),
            "default advised: {:?}",
            plain.advice
        );
        assert_eq!(plain.refusals, opted.refusals, "opting in changed refusals");
    }

    // Every exclusion is a checked body: only the overlapping ranges, the
    // poisoned constructor and the missing case refuse, and their bodies stay silent.
    let (fresh, updated) = (fresh(), updated());
    assert_eq!(
        refused_rows(&fresh, &opted[0].refusals),
        [
            (row(&fresh, "fn ranges"), "fn ranges".into()),
            (row(&fresh, "fn poisoned"), "fn poisoned".into()),
            (row(&fresh, "fn missing"), "fn missing".into()),
        ],
        "{:?}",
        opted[0].refusals
    );
    assert!(
        opted[0]
            .refusals
            .iter()
            .any(|d| d["code"] == "LANG-17" && d["message"].as_str().unwrap().contains("missing")),
        "{:?}",
        opted[0].refusals
    );
    assert_eq!(
        opted[0].advice,
        [
            advice(&fresh, &uri, "fn twice", (0, "Green(n)"), (0, "Green(m)")),
            advice(&fresh, &uri, "fn late", (0, "_"), (0, "Amber")),
        ]
    );

    assert_eq!(
        refused_rows(&updated, &opted[1].refusals),
        [
            (row(&updated, "fn ranges"), "fn ranges".into()),
            (row(&updated, "fn poisoned"), "fn poisoned".into()),
        ],
        "{:?}",
        opted[1].refusals
    );
    assert_eq!(
        opted[1].advice,
        [
            advice(&updated, &uri, "fn twice", (0, "Green(n)"), (0, "Green(m)")),
            advice(&updated, &uri, "fn missing", (0, "Red"), (1, "Red")),
        ]
    );
}

use super::super::text::file_path;
use super::{
    Client, capture, cli, driver, file_uri, formatting_tests, manifest, point, range_text,
    source_manifest, write,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn apply_workspace_edits(
    workspace_edit: &Value,
    files: &BTreeMap<PathBuf, (Option<i64>, String)>,
    encoding: &str,
) -> (BTreeSet<PathBuf>, BTreeMap<PathBuf, String>) {
    let object = workspace_edit
        .as_object()
        .unwrap_or_else(|| panic!("expected WorkspaceEdit object: {workspace_edit}"));
    assert!(
        !object.contains_key("changes"),
        "expected versioned documentChanges only: {workspace_edit}"
    );
    let changes = object
        .get("documentChanges")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("missing documentChanges: {workspace_edit}"));
    let mut edited = BTreeSet::new();
    let mut after: BTreeMap<PathBuf, String> = files
        .iter()
        .map(|(path, (_, text))| (path.clone(), text.clone()))
        .collect();
    for change in changes {
        let uri = change["textDocument"]["uri"]
            .as_str()
            .unwrap_or_else(|| panic!("missing textDocument.uri: {change}"));
        let path = file_path(uri).unwrap_or_else(|| panic!("invalid file uri {uri}"));
        assert_eq!(uri, file_uri(&path), "{change}");
        assert!(
            edited.insert(path.clone()),
            "duplicate TextDocumentEdit for {}",
            path.display()
        );
        let (expected_version, before) = files
            .get(&path)
            .unwrap_or_else(|| panic!("unexpected edit path {}", path.display()));
        assert_eq!(
            change["textDocument"]["version"],
            json!(expected_version),
            "version mismatch for {}: {change}",
            path.display()
        );
        let edits = change["edits"]
            .as_array()
            .unwrap_or_else(|| panic!("missing edits array: {change}"));
        assert!(!edits.is_empty(), "empty edit list for {}", path.display());
        let updated = formatting_tests::apply_edits(before, &change["edits"], encoding);
        after.insert(path, updated);
    }
    (edited, after)
}

pub(super) fn assert_rename_refused(reply: &Value) {
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    assert!(
        reply.get("result").is_none(),
        "refused rename must not return partial edits: {reply}"
    );
}

fn query_at(path: &Path, source: &str, row: usize, offset: usize, encoding: &str) -> Value {
    let line = source.lines().nth(row).unwrap();
    json!({
        "textDocument": {"uri": file_uri(path)},
        "position": point(line, offset, row, encoding),
    })
}

fn definition_target(
    client: &mut Client,
    id: u64,
    path: &Path,
    source: &str,
    row: usize,
    offset: usize,
    encoding: &str,
) -> (String, Value) {
    client.request(
        id,
        "textDocument/definition",
        query_at(path, source, row, offset, encoding),
    );
    let reply = client.response(id);
    let hit = &reply["result"][0];
    let uri = hit
        .get("targetUri")
        .or_else(|| hit.get("uri"))
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing definition uri: {reply}"))
        .to_owned();
    let range = hit
        .get("targetSelectionRange")
        .or_else(|| hit.get("range"))
        .cloned()
        .unwrap_or_else(|| panic!("missing definition range: {reply}"));
    (uri, range)
}

#[test]
fn stdio_rename_applies_multifile_edits_preserves_text_and_resolution() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let workspace = root.join("workspace with spaces");
    let app_path = workspace.join("app/main.hirsel");
    let lib_path = workspace.join("lib/main.hirsel");
    let other_path = workspace.join("other/main.hirsel");
    write(
        &workspace.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"app\", \"lib\", \"other\"])\n",
    );
    let dep = "Path(package: \"fixture.test/lib\", major: 1, path: \"../lib\", authority: [])";
    let other =
        "Path(package: \"fixture.test/other\", major: 1, path: \"../other\", authority: [])";
    write(
        &workspace.join("app/hirsel.hcfg"),
        &manifest("local/app", "main").replace(
            "dependencies: []",
            &format!(r#"dependencies: [("dep", {dep}), ("second", {dep}), ("other", {other})]"#),
        ),
    );
    write(
        &workspace.join("lib/hirsel.hcfg"),
        &source_manifest("fixture.test/lib", "main", "lib"),
    );
    write(
        &workspace.join("other/hirsel.hcfg"),
        &source_manifest("fixture.test/other", "main", "other"),
    );

    let app_before = concat!(
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
        "type Boxed { value: u64 }\n",
        "// 😀 comment keeps value and dep.value() untouched\n",
        "fn use_dep() -> u64 { let _ = \"🚲 value\"; dep.value() + second.value() }\n",
        "fn local_value(b: Boxed) -> u64 { let value = 9u64; let _ = \"😀\"; value + b.value + other.value() }\n",
        "fn capture() -> u64 { let answer = 3u64; let item = answer; let _ = dep.value(); item }\n",
        "fn capture_outer() -> u64 { let answer = 3u64; let item = answer; let _ = dep.value(); item + answer }\n",
    );
    let lib_before = concat!(
        "// 😀 keep value in comment\n",
        "pub fn value() -> u64 { let _ = \"🚲 value\"; 42u64 }\n",
        "pub fn wrapper() -> u64 { let _ = \"😀\"; value() + value() }\n",
        "fn shadowed_call() -> u64 { let shadow = 1u64; wrapper() + shadow }\n",
    );
    let other_before = concat!(
        "// Unrelated member exporting the same symbol name.\n",
        "pub fn value() -> u64 { 7u64 }\n",
    );

    let app_after = concat!(
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
        "type Boxed { value: u64 }\n",
        "// 😀 comment keeps value and dep.value() untouched\n",
        "fn use_dep() -> u64 { let _ = \"🚲 value\"; dep.quantity() + second.quantity() }\n",
        "fn local_value(b: Boxed) -> u64 { let value = 9u64; let _ = \"😀\"; value + b.value + other.value() }\n",
        "fn capture() -> u64 { let answer = 3u64; let item = answer; let _ = dep.quantity(); item }\n",
        "fn capture_outer() -> u64 { let answer = 3u64; let item = answer; let _ = dep.quantity(); item + answer }\n",
    );
    let lib_after = concat!(
        "// 😀 keep value in comment\n",
        "pub fn quantity() -> u64 { let _ = \"🚲 value\"; 42u64 }\n",
        "pub fn wrapper() -> u64 { let _ = \"😀\"; quantity() + quantity() }\n",
        "fn shadowed_call() -> u64 { let shadow = 1u64; wrapper() + shadow }\n",
    );

    write(&app_path, app_before);
    write(&lib_path, lib_before);
    write(&other_path, other_before);
    cli(&driver, &root, &workspace, &["lock"], 0);

    let cache = root.join("cache");
    fs::create_dir(&cache).unwrap();
    let disk_before = capture(&workspace);
    let mut client = Client::start(&driver, &root, &cache);
    client.request(
        1,
        "initialize",
        json!({"rootUri": file_uri(&workspace), "capabilities": {}}),
    );
    assert_eq!(
        client.response(1)["result"]["capabilities"]["positionEncoding"],
        "utf-16"
    );
    client.open(&app_path, app_before);
    client.open(&lib_path, lib_before);
    client.open(&other_path, other_before);
    assert_eq!(client.diagnostics(&app_path, Some(1)), json!([]));
    assert_eq!(client.diagnostics(&lib_path, Some(1)), json!([]));
    assert_eq!(client.diagnostics(&other_path, Some(1)), json!([]));

    let lib_decl_before = (
        file_uri(&lib_path),
        range_text(lib_before.lines().nth(1).unwrap(), "value", 1, "utf-16"),
    );
    let use_dep_line = app_before.lines().nth(3).unwrap();
    let dep_value_col = use_dep_line.find("dep.value").unwrap() + "dep.".len();
    let second_value_col = use_dep_line.find("second.value").unwrap() + "second.".len();
    let local_line = app_before.lines().nth(4).unwrap();
    let local_use_col = local_line.find("value +").unwrap();
    let field_use_col = local_line.find("b.value").unwrap() + "b.".len();
    let other_use_col = local_line.find("other.value").unwrap() + "other.".len();
    let wrapper_line = lib_before.lines().nth(2).unwrap();
    let wrapper_first_col = wrapper_line.find("value()").unwrap();
    let wrapper_second_col = wrapper_line.rfind("value()").unwrap();

    assert_eq!(
        definition_target(
            &mut client,
            2,
            &app_path,
            app_before,
            3,
            dep_value_col,
            "utf-16"
        ),
        lib_decl_before
    );
    assert_eq!(
        definition_target(
            &mut client,
            3,
            &app_path,
            app_before,
            3,
            second_value_col,
            "utf-16"
        ),
        lib_decl_before
    );
    assert_eq!(
        definition_target(
            &mut client,
            4,
            &lib_path,
            lib_before,
            2,
            wrapper_first_col,
            "utf-16"
        ),
        lib_decl_before
    );
    assert_eq!(
        definition_target(
            &mut client,
            5,
            &lib_path,
            lib_before,
            2,
            wrapper_second_col,
            "utf-16"
        ),
        lib_decl_before
    );

    let local_def_before = definition_target(
        &mut client,
        6,
        &app_path,
        app_before,
        4,
        local_use_col,
        "utf-16",
    );
    let field_def_before = definition_target(
        &mut client,
        7,
        &app_path,
        app_before,
        4,
        field_use_col,
        "utf-16",
    );
    let other_def_before = definition_target(
        &mut client,
        8,
        &app_path,
        app_before,
        4,
        other_use_col,
        "utf-16",
    );
    assert_eq!(other_def_before.0, file_uri(&other_path));

    let prepare_query = query_at(&app_path, app_before, 3, dep_value_col, "utf-16");
    client.request(9, "textDocument/prepareRename", prepare_query.clone());
    assert_eq!(
        client.response(9)["result"],
        json!({
            "range": {
                "start": point(use_dep_line, dep_value_col, 3, "utf-16"),
                "end": point(use_dep_line, dep_value_col + "value".len(), 3, "utf-16"),
            },
            "placeholder": "value",
        })
    );

    let mut rename_query = prepare_query;
    rename_query["newName"] = json!("quantity");
    client.request(10, "textDocument/rename", rename_query);
    let reply = client.response(10);
    let before_files = BTreeMap::from([
        (app_path.clone(), (Some(1), app_before.to_owned())),
        (lib_path.clone(), (Some(1), lib_before.to_owned())),
        (other_path.clone(), (Some(1), other_before.to_owned())),
    ]);
    let (edited, after_files) = apply_workspace_edits(&reply["result"], &before_files, "utf-16");
    assert_eq!(edited, BTreeSet::from([app_path.clone(), lib_path.clone()]));
    assert_eq!(after_files[&app_path], app_after);
    assert_eq!(after_files[&lib_path], lib_after);
    assert_eq!(after_files[&other_path], other_before);

    client.change(&app_path, 2, json!([{"text": after_files[&app_path]}]));
    client.change(&lib_path, 2, json!([{"text": after_files[&lib_path]}]));
    assert_eq!(client.diagnostics(&app_path, Some(2)), json!([]));
    assert_eq!(client.diagnostics(&lib_path, Some(2)), json!([]));

    let lib_decl_after = (
        file_uri(&lib_path),
        range_text(lib_after.lines().nth(1).unwrap(), "quantity", 1, "utf-16"),
    );
    assert_eq!(lib_decl_after.0, lib_decl_before.0);
    assert_eq!(lib_decl_after.1["start"], lib_decl_before.1["start"]);

    let use_dep_after = app_after.lines().nth(3).unwrap();
    let dep_qty_col = use_dep_after.find("dep.quantity").unwrap() + "dep.".len();
    let second_qty_col = use_dep_after.find("second.quantity").unwrap() + "second.".len();
    let capture_after = app_after.lines().nth(5).unwrap();
    let capture_qty_col = capture_after.find("dep.quantity").unwrap() + "dep.".len();
    let outer_after = app_after.lines().nth(6).unwrap();
    let outer_qty_col = outer_after.find("dep.quantity").unwrap() + "dep.".len();
    let wrapper_after = lib_after.lines().nth(2).unwrap();
    let wrapper_first_qty = wrapper_after.find("quantity()").unwrap();
    let wrapper_second_qty = wrapper_after.rfind("quantity()").unwrap();

    for (id, path, source, row, col) in [
        (11, &app_path, app_after, 3, dep_qty_col),
        (12, &app_path, app_after, 3, second_qty_col),
        (13, &app_path, app_after, 5, capture_qty_col),
        (14, &app_path, app_after, 6, outer_qty_col),
        (15, &lib_path, lib_after, 2, wrapper_first_qty),
        (16, &lib_path, lib_after, 2, wrapper_second_qty),
    ] {
        assert_eq!(
            definition_target(&mut client, id, path, source, row, col, "utf-16"),
            lib_decl_after
        );
    }

    assert_eq!(
        definition_target(
            &mut client,
            17,
            &app_path,
            app_after,
            4,
            local_use_col,
            "utf-16"
        ),
        local_def_before
    );
    assert_eq!(
        definition_target(
            &mut client,
            18,
            &app_path,
            app_after,
            4,
            field_use_col,
            "utf-16"
        ),
        field_def_before
    );
    assert_eq!(
        definition_target(
            &mut client,
            19,
            &app_path,
            app_after,
            4,
            other_use_col,
            "utf-16"
        ),
        other_def_before
    );

    let mut refs_query = query_at(
        &lib_path,
        lib_after,
        1,
        lib_after.lines().nth(1).unwrap().find("quantity").unwrap(),
        "utf-16",
    );
    refs_query["context"] = json!({"includeDeclaration": true});
    client.request(20, "textDocument/references", refs_query);
    let refs = client.response(20)["result"].as_array().unwrap().clone();
    assert_eq!(refs.len(), 7);
    assert!(refs.iter().all(|hit| hit["uri"] != file_uri(&other_path)));

    let item_col = capture_after.rfind("item }").unwrap();
    let item_decl_before =
        definition_target(&mut client, 21, &app_path, app_after, 5, item_col, "utf-16");
    let mut shadow_ok = query_at(&app_path, app_after, 5, item_col, "utf-16");
    shadow_ok["newName"] = json!("answer");
    client.request(22, "textDocument/rename", shadow_ok);
    let shadow_reply = client.response(22);
    let v2_files = BTreeMap::from([
        (app_path.clone(), (Some(2), app_after.to_owned())),
        (lib_path.clone(), (Some(2), lib_after.to_owned())),
        (other_path.clone(), (Some(1), other_before.to_owned())),
    ]);
    let (shadow_edited, after_shadow) =
        apply_workspace_edits(&shadow_reply["result"], &v2_files, "utf-16");
    let app_after_shadow = app_after.replace(
        "fn capture() -> u64 { let answer = 3u64; let item = answer; let _ = dep.quantity(); item }",
        "fn capture() -> u64 { let answer = 3u64; let answer = answer; let _ = dep.quantity(); answer }",
    );
    assert_eq!(shadow_edited, BTreeSet::from([app_path.clone()]));
    assert_eq!(after_shadow[&app_path], app_after_shadow);
    assert_eq!(after_shadow[&lib_path], lib_after);

    client.change(&app_path, 3, json!([{"text": after_shadow[&app_path]}]));
    assert_eq!(client.diagnostics(&app_path, Some(3)), json!([]));
    let shadowed_line = app_after_shadow.lines().nth(5).unwrap();
    let shadowed_use_col = shadowed_line.rfind("answer }").unwrap();
    let shadowed_decl_after = definition_target(
        &mut client,
        23,
        &app_path,
        &app_after_shadow,
        5,
        shadowed_use_col,
        "utf-16",
    );
    assert_eq!(shadowed_decl_after.0, item_decl_before.0);
    assert_eq!(shadowed_decl_after.1["start"], item_decl_before.1["start"]);

    let outer_item_col = outer_after.find("item +").unwrap();
    let lib_qty_col = lib_after.lines().nth(1).unwrap().find("quantity").unwrap();
    let lib_wrapper_col = lib_after.lines().nth(2).unwrap().find("wrapper").unwrap();
    for (id, path, source, row, col, new_name) in [
        (
            24,
            &app_path,
            app_after_shadow.as_str(),
            5,
            shadowed_use_col,
            "dep",
        ),
        (
            25,
            &app_path,
            app_after_shadow.as_str(),
            6,
            outer_item_col,
            "answer",
        ),
        (26, &lib_path, lib_after, 1, lib_qty_col, "wrapper"),
        (27, &lib_path, lib_after, 2, lib_wrapper_col, "shadow"),
        (
            28,
            &app_path,
            app_after_shadow.as_str(),
            6,
            outer_item_col,
            "let",
        ),
        (
            29,
            &app_path,
            app_after_shadow.as_str(),
            6,
            outer_item_col,
            "_",
        ),
    ] {
        let mut query = query_at(path, source, row, col, "utf-16");
        query["newName"] = json!(new_name);
        client.request(id, "textDocument/rename", query);
        assert_rename_refused(&client.response(id));
    }

    client.shutdown(99);
    assert_eq!(capture(&workspace), disk_before);
    assert!(capture(&cache).is_empty());
}

#[test]
fn stdio_rename_refuses_generated_files_without_partial_edits() {
    let driver = driver();
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let workspace = root.join("workspace with spaces");
    let app = workspace.join("app/main.hirsel");
    let lib = workspace.join("lib/main.hirsel");
    write(
        &workspace.join("hirsel.hcfg"),
        "pkg_v1.Workspace(members: [\"app\", \"lib\"])\n",
    );
    let std = "Toolchain(package: \"std\", major: 1, authority: [])";
    let dep = "Path(package: \"fixture.test/lib\", major: 1, path: \"../lib\", authority: [])";
    write(
        &workspace.join("app/hirsel.hcfg"),
        &manifest("local/app", "main").replace(
            "dependencies: []",
            &format!(r#"dependencies: [("std", {std}), ("dep", {dep}), ("second", {dep})]"#),
        ),
    );
    write(
        &workspace.join("lib/hirsel.hcfg"),
        &source_manifest("fixture.test/lib", "main", "lib"),
    );

    let app_source = concat!(
        "type Wire: codec { count: u64 }\n",
        "pub fn main() -> Result[(), Exit] { Ok(()) }\n",
        "fn use_dep() -> u64 { let local = dep.value(); local }\n",
    );
    let lib_source = concat!(
        "pub fn value() -> u64 { helper() }\n",
        "fn helper() -> u64 { 42u64 }\n",
    );
    write(&app, app_source);
    write(&lib, lib_source);
    cli(&driver, &root, &workspace, &["lock"], 0);

    let cache = root.join("cache");
    fs::create_dir(&cache).unwrap();
    let disk_before = capture(&workspace);
    let mut client = Client::start(&driver, &root, &cache);
    client.request(
        1,
        "initialize",
        json!({"rootUri": file_uri(&workspace), "capabilities": {}}),
    );
    assert!(client.response(1)["result"].is_object());
    client.open(&app, app_source);
    client.open(&lib, lib_source);
    assert_eq!(client.diagnostics(&app, Some(1)), json!([]));
    assert_eq!(client.diagnostics(&lib, Some(1)), json!([]));

    let lib_value_col = lib_source.lines().next().unwrap().find("value").unwrap();
    let app_value_col = app_source.lines().nth(2).unwrap().find("value").unwrap();
    let app_wire_col = app_source.lines().next().unwrap().find("Wire").unwrap();
    let app_local_col = app_source.lines().nth(2).unwrap().rfind("local").unwrap();

    for (id, path, text, row, col, new_name) in [
        (2, &lib, lib_source, 0, lib_value_col, "quantity"),
        (4, &app, app_source, 2, app_value_col, "quantity"),
        (6, &app, app_source, 0, app_wire_col, "Packet"),
        (8, &app, app_source, 2, app_local_col, "total"),
    ] {
        let query = query_at(path, text, row, col, "utf-16");
        client.request(id, "textDocument/prepareRename", query.clone());
        assert_eq!(client.response(id)["result"], Value::Null);
        let mut rename = query;
        rename["newName"] = json!(new_name);
        client.request(id + 1, "textDocument/rename", rename);
        let reply = client.response(id + 1);
        assert_rename_refused(&reply);
        assert!(
            reply["error"]["message"]
                .as_str()
                .unwrap_or_default()
                .contains("generated declarations"),
            "{reply}"
        );
    }

    let helper_col = lib_source.lines().nth(1).unwrap().find("helper").unwrap();
    let helper_query = query_at(&lib, lib_source, 1, helper_col, "utf-16");
    client.request(10, "textDocument/prepareRename", helper_query.clone());
    assert_eq!(client.response(10)["result"]["placeholder"], "helper");
    let mut helper_rename = helper_query;
    helper_rename["newName"] = json!("compute");
    client.request(11, "textDocument/rename", helper_rename);
    let reply = client.response(11);
    let before = BTreeMap::from([
        (app.clone(), (Some(1), app_source.to_owned())),
        (lib.clone(), (Some(1), lib_source.to_owned())),
    ]);
    let (edited, after) = apply_workspace_edits(&reply["result"], &before, "utf-16");
    let lib_after = concat!(
        "pub fn value() -> u64 { compute() }\n",
        "fn compute() -> u64 { 42u64 }\n",
    );
    assert_eq!(edited, BTreeSet::from([lib.clone()]));
    assert_eq!(after[&lib], lib_after);
    assert_eq!(after[&app], app_source);

    client.change(&lib, 2, json!([{"text": after[&lib]}]));
    assert_eq!(client.diagnostics(&lib, Some(2)), json!([]));
    let call_col = lib_after.lines().next().unwrap().find("compute").unwrap();
    assert_eq!(
        definition_target(&mut client, 12, &lib, lib_after, 0, call_col, "utf-16"),
        (
            file_uri(&lib),
            range_text(lib_after.lines().nth(1).unwrap(), "compute", 1, "utf-16")
        )
    );
    client.shutdown(99);
    assert_eq!(capture(&workspace), disk_before);
    assert!(capture(&cache).is_empty());
}

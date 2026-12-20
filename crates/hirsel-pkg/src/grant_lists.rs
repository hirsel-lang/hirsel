//! The editable grant lists of a `hirsel.hcfg`, located by their declaration and edited in place.
use hirsel_data::Span;
use hirsel_host_tools::envelope::Edit;

/// The edit that appends `literal` to the grant list at `manifest_key` (`program.grants`,
/// `tests.grants`) of a `hirsel.hcfg`, or `None` when that list is not written as an
/// editable list. Its `module` is empty for the caller to name.
pub fn grant_insertion(bytes: &[u8], manifest_key: &str, literal: &str) -> Option<Edit> {
    let (span, has_items, editable) = grants_list(bytes, manifest_key)?;
    if !editable || span.end <= span.start + 1 {
        return None;
    }
    let insert_at = span.end - 1;
    let text = if has_items {
        format!(", {literal}")
    } else {
        literal.to_owned()
    };
    Some(Edit {
        module: String::new(),
        span: hirsel_host_tools::envelope::Span {
            start: insert_at,
            end: insert_at,
        },
        line: None,
        column: None,
        end_line: None,
        end_column: None,
        old: String::new(),
        text,
    })
}

/// A grant list a manifest edit changed, named by the declaration that holds it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct GrantChange {
    /// `program.grants`, `tests.grants` or `tests.runs[<test>].grants`.
    pub declaration: String,
    /// The test a `tests.runs` entry configures.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The `grant_change` variant of a `tests.runs` entry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant: Option<String>,
    pub before: Vec<String>,
    pub after: Vec<String>,
}

/// The editable grant lists of `before` that hold one of `edits`, with their
/// items before and in `after`.
pub fn grant_changes<'e>(
    before: &[u8],
    after: &[u8],
    edits: impl IntoIterator<Item = &'e Edit>,
) -> Vec<GrantChange> {
    let edits = edits.into_iter().collect::<Vec<_>>();
    let mut changes = Vec::new();
    for (declaration, run, variant, span) in grant_lists(before) {
        if !edits
            .iter()
            .any(|edit| edit.span.start >= span.start && edit.span.end < span.end)
        {
            continue;
        }
        let Some((after_span, _, true)) = grants_list(after, &declaration) else {
            continue;
        };
        changes.push(GrantChange {
            before: list_items(before, span),
            after: list_items(after, after_span),
            declaration,
            run,
            variant,
        });
    }
    changes
}

type GrantList = (String, Option<String>, Option<String>, Span);

fn grant_lists(bytes: &[u8]) -> Vec<GrantList> {
    let mut lists = Vec::new();
    for key in ["program.grants", "tests.grants"] {
        if let Some((span, _, true)) = grants_list(bytes, key) {
            lists.push((key.to_owned(), None, None, span));
        }
    }
    let Some(toks) = std::str::from_utf8(bytes)
        .ok()
        .and_then(hirsel_data::data_tokens)
    else {
        return lists;
    };
    let Some(runs) = find_top_call_parens(&toks)
        .and_then(|top| find_field_value(&toks, top, "tests"))
        .and_then(|tests| find_inner_parens(&toks, tests, "Tests"))
        .and_then(|inner| find_field_value(&toks, inner, "runs"))
    else {
        return lists;
    };
    for i in runs.0..runs.1 {
        let (token, _) = toks[i];
        let Some(test) = token
            .strip_prefix('"')
            .and_then(|rest| rest.strip_suffix('"'))
        else {
            continue;
        };
        if toks.get(i + 1).map(|t| t.0) != Some(",")
            || toks.get(i + 2).map(|t| t.0) != Some("TestRun")
        {
            continue;
        }
        let key = format!("tests.runs[{test}].grants");
        if let Some((span, _, true)) = grants_list(bytes, &key)
            && let Some(open) = toks.iter().position(|t| t.1.start == span.start)
            && open >= 2
            && toks[open - 1].0 == "("
        {
            let variant = toks[open - 2].0.to_owned();
            lists.push((key, Some(test.to_owned()), Some(variant), span));
        }
    }
    lists
}

fn list_items(bytes: &[u8], span: Span) -> Vec<String> {
    let inner = &bytes[span.start as usize + 1..span.end as usize - 1];
    let mut items = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, byte) in inner.iter().enumerate() {
        match byte {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                items.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&inner[start..]);
    items
        .into_iter()
        .map(|item| String::from_utf8_lossy(item).trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

/// The bracketed list at `manifest_key` (`program.grants`, `tests.grants`,
/// `tests.runs[<test>].grants`), whether it holds items and whether it is written as an
/// editable list.
pub fn grants_list(bytes: &[u8], manifest_key: &str) -> Option<(Span, bool, bool)> {
    let text = std::str::from_utf8(bytes).ok()?;
    let toks = hirsel_data::data_tokens(text)?;
    let top_parens = find_top_call_parens(&toks)?;
    if manifest_key == "tests.grants" {
        let tests_val = find_field_value(&toks, top_parens, "tests")?;
        let inner = find_inner_parens(&toks, tests_val, "Tests")?;
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let (span, has_items) = bracket_span(&toks, grants_val)?;
        return Some((span, has_items, true));
    }
    if manifest_key == "program.grants" {
        let prog_val = find_field_value(&toks, top_parens, "program")?;
        let inner = find_inner_parens(&toks, prog_val, "Program")?;
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let some_parens = find_inner_parens(&toks, grants_val, "Some")?;
        let (span, has_items) = bracket_span(&toks, some_parens)?;
        return Some((span, has_items, true));
    }
    if let Some(rest) = manifest_key.strip_prefix("tests.runs[")
        && let Some(test_name) = rest.strip_suffix("].grants")
    {
        let tests_val = find_field_value(&toks, top_parens, "tests")?;
        let inner = find_inner_parens(&toks, tests_val, "Tests")?;
        let runs_val = find_field_value(&toks, inner, "runs")?;
        if let Some(run_parens) = find_named_run_parens(&toks, runs_val, test_name)
            && let Some(gc_val) = find_field_value(&toks, run_parens, "grant_change")
        {
            for variant in ["ReplaceAll", "ReplaceNonDir", "Add"] {
                if let Some(var_parens) = find_inner_parens(&toks, gc_val, variant)
                    && let Some((span, has_items)) = bracket_span(&toks, var_parens)
                {
                    return Some((span, has_items, true));
                }
            }
            return Some((toks[gc_val.0].1, false, false));
        }
        let grants_val = find_field_value(&toks, inner, "grants")?;
        let (span, has_items) = bracket_span(&toks, grants_val)?;
        return Some((span, has_items, false));
    }
    None
}

fn match_close(toks: &[(&str, Span)], open: usize, open_ch: &str, close_ch: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (i, (t, _)) in toks.iter().enumerate().skip(open) {
        if *t == open_ch {
            depth += 1;
        } else if *t == close_ch {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn find_top_call_parens(toks: &[(&str, Span)]) -> Option<(usize, usize)> {
    let open = toks.iter().position(|(t, _)| *t == "(")?;
    let close = match_close(toks, open, "(", ")")?;
    Some((open + 1, close))
}

fn find_field_value(
    toks: &[(&str, Span)],
    range: (usize, usize),
    field: &str,
) -> Option<(usize, usize)> {
    let mut depth = 0usize;
    let mut i = range.0;
    while i < range.1 {
        let t = toks[i].0;
        if matches!(t, "(" | "[" | "{") {
            depth += 1;
        } else if matches!(t, ")" | "]" | "}") {
            depth = depth.saturating_sub(1);
        } else if depth == 0 && t == field && i + 1 < range.1 && toks[i + 1].0 == ":" {
            let start = i + 2;
            let mut end = start;
            let mut d = 0usize;
            while end < range.1 {
                let u = toks[end].0;
                if matches!(u, "(" | "[" | "{") {
                    d += 1;
                } else if matches!(u, ")" | "]" | "}") {
                    d = d.saturating_sub(1);
                } else if d == 0 && u == "," {
                    break;
                }
                end += 1;
            }
            return Some((start, end));
        }
        i += 1;
    }
    None
}

fn find_inner_parens(
    toks: &[(&str, Span)],
    range: (usize, usize),
    ctor: &str,
) -> Option<(usize, usize)> {
    for i in range.0..range.1 {
        if toks[i].0 == ctor && i + 1 < range.1 && toks[i + 1].0 == "(" {
            let close = match_close(toks, i + 1, "(", ")")?;
            return Some((i + 2, close));
        }
    }
    None
}

fn find_named_run_parens(
    toks: &[(&str, Span)],
    runs_val: (usize, usize),
    test_name: &str,
) -> Option<(usize, usize)> {
    let quoted = format!("\"{test_name}\"");
    for i in runs_val.0..runs_val.1 {
        if toks[i].0 == quoted {
            for j in (i + 1)..runs_val.1 {
                if toks[j].0 == "(" {
                    let close = match_close(toks, j, "(", ")")?;
                    return Some((j + 1, close));
                }
            }
        }
    }
    None
}

fn bracket_span(toks: &[(&str, Span)], range: (usize, usize)) -> Option<(Span, bool)> {
    let open = (range.0..range.1).find(|&i| toks[i].0 == "[")?;
    let close = match_close(toks, open, "[", "]")?;
    let has_items = close > open + 1;
    Some((
        Span {
            start: toks[open].1.start,
            end: toks[close].1.end,
        },
        has_items,
    ))
}

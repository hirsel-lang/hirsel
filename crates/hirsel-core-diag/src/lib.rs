use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Rule {
    pub id: &'static str,
    pub title: &'static str,
    pub spec_file: &'static str,
    pub anchor: &'static str,
    /// First prose paragraph of the rule, with source wrapping removed; Markdown retained.
    pub statement: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Example {
    pub path: &'static str,
    pub source: &'static str,
    pub assertions: &'static [&'static str],
}

const CATALOGUE_DATA: &str = include_str!(concat!("../catalogue.", "dat"));

struct Catalogue {
    inputs_sha256: &'static str,
    rules: Vec<Rule>,
    call_rules: Vec<(&'static str, Rule)>,
    examples: Vec<((&'static str, &'static str), Example)>,
}

fn take_usize(rest: &mut &'static str) -> Result<usize, &'static str> {
    let (head, tail) = rest.split_once('\n').ok_or("catalogue length")?;
    *rest = tail;
    head.parse().map_err(|_| "catalogue integer")
}

fn take_str(rest: &mut &'static str) -> Result<&'static str, &'static str> {
    let n = take_usize(rest)?;
    if n > rest.len() || !rest.is_char_boundary(n) {
        return Err("catalogue slice");
    }
    let (value, tail) = rest.split_at(n);
    *rest = tail.strip_prefix('\n').ok_or("catalogue newline")?;
    Ok(value)
}

fn take_rule(rest: &mut &'static str) -> Result<Rule, &'static str> {
    let rule = Rule {
        id: take_str(rest)?,
        title: take_str(rest)?,
        spec_file: take_str(rest)?,
        anchor: take_str(rest)?,
        statement: take_str(rest)?,
    };
    if rule.id.is_empty() || rule.statement.is_empty() {
        return Err("empty rule field");
    }
    Ok(rule)
}

fn parse_catalogue(data: &'static str) -> Result<Catalogue, &'static str> {
    let rest = data
        .strip_prefix("hirsel-diag-v1\ninputs ")
        .ok_or("hirsel-diag-v1 header")?;
    let (inputs_sha256, mut root) = rest.split_once('\n').ok_or("catalogue inputs digest")?;
    if inputs_sha256.len() != 64
        || !inputs_sha256
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err("invalid inputs sha256");
    }
    let mut r = take_str(&mut root)?;
    let mut e = take_str(&mut root)?;
    if !root.is_empty() {
        return Err("trailing catalogue bytes");
    }
    let rule_count = take_usize(&mut r)?;
    if rule_count == 0 {
        return Err("empty rule catalogue");
    }
    let mut rules = Vec::with_capacity(rule_count);
    for _ in 0..rule_count {
        let rule = take_rule(&mut r)?;
        if rules.last().is_some_and(|prev: &Rule| rule.id <= prev.id) {
            return Err("unsorted rules");
        }
        rules.push(rule);
    }
    let call_count = take_usize(&mut r)?;
    let mut call_rules = Vec::with_capacity(call_count);
    for _ in 0..call_count {
        call_rules.push((take_str(&mut r)?, take_rule(&mut r)?));
    }
    if !r.is_empty() {
        return Err("trailing rules bytes");
    }
    let source_count = take_usize(&mut e)?;
    let mut sources = Vec::with_capacity(source_count);
    for _ in 0..source_count {
        sources.push(take_str(&mut e)?);
    }
    let example_count = take_usize(&mut e)?;
    let mut examples: Vec<((&'static str, &'static str), Example)> =
        Vec::with_capacity(example_count);
    for _ in 0..example_count {
        let (id, shape, idx, path) = (
            take_str(&mut e)?,
            take_str(&mut e)?,
            take_usize(&mut e)?,
            take_str(&mut e)?,
        );
        let source = *sources.get(idx).ok_or("example source index")?;
        if examples
            .last()
            .is_some_and(|(prev, _)| (id, shape) <= *prev)
        {
            return Err("unsorted examples");
        }
        let assertion_count = take_usize(&mut e)?;
        let mut assertions = Vec::with_capacity(assertion_count);
        for _ in 0..assertion_count {
            assertions.push(take_str(&mut e)?);
        }
        examples.push((
            (id, shape),
            Example {
                path,
                source,
                assertions: assertions.leak(),
            },
        ));
    }
    if !e.is_empty() {
        return Err("trailing examples bytes");
    }
    Ok(Catalogue {
        inputs_sha256,
        rules,
        call_rules,
        examples,
    })
}

fn catalogue() -> &'static Catalogue {
    static LOADED: OnceLock<Catalogue> = OnceLock::new();
    LOADED.get_or_init(|| parse_catalogue(CATALOGUE_DATA).expect("valid diagnostic catalogue"))
}

pub fn inputs_sha256() -> &'static str {
    catalogue().inputs_sha256
}

pub fn rules() -> &'static [Rule] {
    &catalogue().rules
}

pub fn rule(id: &str) -> Option<&'static Rule> {
    let rules = rules();
    rules
        .binary_search_by_key(&id, |r| r.id)
        .ok()
        .map(|i| &rules[i])
}

pub fn rule_for(id: &str, shape: Option<&str>) -> Option<&'static Rule> {
    catalogue()
        .call_rules
        .iter()
        .find(|(s, r)| r.id == id && Some(*s) == shape)
        .map(|(_, r)| r)
        .or_else(|| rule(id))
}

pub fn example(id: &str) -> Option<&'static Example> {
    example_for(id, "")
}

pub fn example_for(id: &str, shape: &str) -> Option<&'static Example> {
    let examples = &catalogue().examples;
    examples
        .binary_search_by(|(key, _)| key.cmp(&(id, shape)))
        .ok()
        .map(|i| &examples[i].1)
}

pub fn explain_command(id: &str, shape: Option<&str>) -> String {
    match shape {
        Some(shape) => format!(
            "hirsel explain {id} --shape '{}'",
            shape.replace('\'', "'\\''")
        ),
        None => format!("hirsel explain {id}"),
    }
}

pub fn enrich(diag: &mut hirsel_envelope::Diagnostic, spec_url: impl Fn(&str, &str) -> String) {
    enrich_shape(diag, None, spec_url);
}

pub fn enrich_shape(
    diag: &mut hirsel_envelope::Diagnostic,
    shape: Option<String>,
    spec_url: impl Fn(&str, &str) -> String,
) {
    let Some(rule_id) = diag.rule.as_deref() else {
        return;
    };
    let Some(entry) = rule_for(rule_id, shape.as_deref()) else {
        return;
    };
    diag.explain = Some(hirsel_envelope::ExplainRef {
        command: explain_command(entry.id, shape.as_deref()),
        shape,
        spec_url: Some(spec_url(entry.spec_file, entry.anchor)),
        statement: Some(entry.statement.to_owned()),
    });
}

#[cfg(test)]
hirsel_guard::install!();
#[cfg(test)]
mod tests;

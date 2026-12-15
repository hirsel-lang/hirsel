use super::*;
use runner::Budget;

pub(super) struct Inputs<'a> {
    pub owner: &'a Path,
    pub path: &'a Path,
    pub state: &'a Tree,
    pub base: &'a Tree,
    pub local: &'a Tree,
    pub incoming: &'a Tree,
    pub cases: Vec<String>,
    pub git: Value,
}

struct Search<'a, 'b> {
    inputs: &'a Inputs<'b>,
    budget: &'a mut Budget,
    trials: Vec<Value>,
    seen: BTreeMap<(String, bool), usize>,
    choices: Vec<(Tree, usize)>,
}

impl Search<'_, '_> {
    fn attempt(&mut self, role: &str, tree: &Tree, stock: bool) -> Option<usize> {
        let key = (tree.root(), stock);
        if let Some(&index) = self.seen.get(&key) {
            self.trials[index]["roles"]
                .as_array_mut()?
                .push(json!(role));
            return Some(index);
        }
        if self.seen.len() as u64 >= self.budget.candidates || self.budget.expired() {
            self.budget.exhausted = true;
            return None;
        }
        let index = self.trials.len();
        let mut trial = match runner::trial(
            self.inputs.state,
            tree,
            stock,
            &self.inputs.cases,
            self.budget,
        ) {
            Ok((output, mut evidence)) => {
                evidence["output"] = json!(output.root());
                evidence
            }
            Err(e) => json!({"passed":false,"unavailable":e.to_string()}),
        };
        trial["roles"] = json!([role]);
        trial["source"] = json!(key.0);
        self.trials.push(trial);
        self.seen.insert(key, index);
        Some(index)
    }

    fn propose(&mut self, tree: &Tree, role: &str) -> Option<usize> {
        let i = self.inputs;
        let index = self.attempt(role, tree, tree == i.incoming)?;
        if let Err(e) = merge::eligible(i.base, i.local, i.incoming, tree) {
            self.trials[index]["ineligible"] = json!(e.to_string());
        } else if self.trials[index]["passed"] == true
            && !self.choices.iter().any(|(_, n)| *n == index)
        {
            self.choices.push((tree.clone(), index));
        }
        Some(index)
    }

    fn observation(&self, trial: Option<usize>, case: usize) -> Value {
        trial.map_or(Value::Null, |index| {
            self.trials[index]["observations"][case].clone()
        })
    }
}

fn repair(i: &Inputs<'_>, draft: &Tree, budget: &mut Budget) -> Result<Tree> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    resolve::prepare(i.state, draft, false, root)?;
    let dir = root.join("work");
    let before = Tree::read(&dir, budget.bytes)?;
    let run = budget.run(root, &["fix", "source", "--offline", "--json"])?;
    let after = Tree::read(&dir, budget.bytes)?;
    if before.changed(&after).iter().any(|k| {
        !matches!(k.as_str(), "hirsel.lock" | "hirsel.test.lock")
            && !(k.starts_with("source/") && k.ends_with(".hirsel"))
    }) {
        return Err("Checked repair would change a manifest, grant or observer.".into());
    }
    if run["success"] != true {
        return Err(format!("Checked repair refused: {run}").into());
    }
    Ok(after.sub("source"))
}

fn classify(previous: &Value, local: &Value, incoming: &Value) -> &'static str {
    if [previous, local, incoming].iter().any(|v| v.is_null()) {
        "unknown"
    } else if local == incoming {
        "agree"
    } else if previous == incoming {
        "preserve_local"
    } else if previous == local {
        "take_supplier"
    } else {
        "choose"
    }
}

pub(super) fn propose(
    i: &Inputs<'_>,
    opts: &Options,
    mut report: Value,
    budget: &mut Budget,
) -> Result<Value> {
    let mut search = Search {
        inputs: i,
        budget,
        trials: vec![],
        seen: BTreeMap::new(),
        choices: vec![],
    };
    let stock = search.propose(i.incoming, "incoming");
    let previous = search.attempt("previous", i.base, true);
    let local = search.attempt(
        "local",
        i.local,
        i.state.0.contains_key("stock.hpkg") && i.local == i.base,
    );
    let (carry, unresolved) = merge::carry(i.base, i.local, i.incoming, search.budget)?;
    let carried = search.propose(&carry, "carry");
    let mut draft = if let Some(path) = opts.draft.as_deref() {
        Tree::read(path, search.budget.bytes)?
    } else {
        carry.clone()
    };
    let selected = if opts.draft.is_some() || opts.repair {
        if opts.repair && !search.budget.expired() {
            match repair(i, &draft, search.budget) {
                Ok(fixed) => draft = fixed,
                Err(err) if search.budget.exhausted => report["repair"] = json!(err.to_string()),
                Err(err) => return Err(err),
            }
        }
        search.propose(&draft, "draft")
    } else {
        let mut groups = carry.changed(i.incoming).into_iter().collect::<Vec<_>>();
        groups.sort_by_key(|k| !k.ends_with(".hirsel"));
        if !carried.is_some_and(|n| search.choices.iter().any(|(_, idx)| *idx == n)) {
            for group in groups {
                if search.budget.expired() {
                    break;
                }
                let mut without = carry.clone();
                merge::take(&mut without, i.incoming, &group);
                search.propose(&without, &format!("without {group}"));
            }
        }
        None
    };
    let mut examples = vec![];
    let mut desired = vec![];
    for (n, input) in i.cases.iter().enumerate() {
        let a = search.observation(previous, n);
        let b = search.observation(local, n);
        let c = search.observation(stock, n);
        let decision = classify(&a, &b, &c);
        if decision == "preserve_local" {
            desired.push((n, b.clone()));
        }
        if decision == "take_supplier" {
            desired.push((n, c.clone()));
        }
        let answers: BTreeSet<_> = search
            .choices
            .iter()
            .map(|(_, idx)| search.observation(Some(*idx), n).to_string())
            .collect();
        examples.push(json!({"input":input,"previous":a,"local":b,"incoming":c,"carry":search.observation(carried,n),
            "policy":decision,"open":decision=="unknown" || (decision=="choose" && answers.len()>1)}));
    }
    let chosen = if opts.draft.is_some() || opts.repair {
        selected.and_then(|idx| search.choices.iter().find(|(_, n)| *n == idx))
    } else {
        let satisfies = |idx| {
            desired
                .iter()
                .all(|(n, v)| search.observation(Some(idx), *n) == *v)
        };
        let consistent = search.choices.iter().any(|(_, idx)| satisfies(*idx));
        let menu = search
            .choices
            .iter()
            .filter(|(_, idx)| !consistent || satisfies(*idx));
        // A disagreement keeps the local alternative on display. The owner
        // selects an outcome explicitly by accepting that exact draft.
        if examples.iter().any(|row| row["open"] == true) {
            menu.clone()
                .find(|(_, idx)| Some(*idx) == carried)
                .or_else(|| menu.into_iter().next())
        } else {
            menu.min_by_key(|(tree, _)| {
                merge::accounting(i.base, i.local, i.incoming, tree).1.len()
            })
        }
    };
    let mut checked = false;
    if let Some((tree, index)) = chosen {
        draft = tree.clone();
        checked = true;
        report["proposed_trial"] = json!(index);
        for (n, row) in examples.iter_mut().enumerate() {
            row["proposed"] = search.observation(Some(*index), n);
        }
    }
    if !checked && search.budget.exhausted {
        report["checked_alternatives"] =
            json!(search.choices.iter().map(|(_, n)| n).collect::<Vec<_>>());
    }
    report["example"] = examples
        .iter()
        .find(|r| r["open"] == true)
        .cloned()
        .unwrap_or(Value::Null);
    report["observations"] = json!(examples);
    report["unresolved"] = json!(unresolved);
    report["trials"] = json!(search.trials);
    report["checks_ran"] = json!(search.trials.iter().any(|t| !t["tests"].is_null()));
    report["search_unfinished"] = json!(search.budget.expired());
    report["commands"] = json!(search.budget.used);
    let (rows, removals) = merge::accounting(i.base, i.local, i.incoming, &draft);
    report["changes"] = json!(rows);
    report["removals"] = json!(removals);
    report["proposed_diff"] = json!(i.local.diff(&draft));
    report["candidate"] = json!(draft.root());
    report["state"] = json!(if checked { "checked" } else { "unchecked" });
    report["next"] = json!(if checked {
        "Review the complete diff. Accept its digest or edit source and recheck."
    } else {
        "Repair source and recheck. Acceptance is blocked."
    });
    report["location"] = json!(opts.output()?.join("source"));
    let bytes = serde_json::to_vec_pretty(&report)?;
    report["digest"] = json!(digest(&bytes));
    let mut output = Tree::default();
    output.replace("source", &draft);
    output.put("proposal.json", bytes);
    let mut paths = vec![i.owner, i.path];
    paths.extend(opts.draft.as_deref());
    i.fresh(search.budget.bytes)?;
    output.publish(opts.output()?, &paths)?;
    Ok(report)
}

impl Inputs<'_> {
    fn fresh(&self, limit: u64) -> Result<()> {
        if Tree::read(self.owner, limit)? != *self.state
            || Tree::read(self.path, limit)? != *self.incoming
            || git::expected(self.owner, self.git["reference"].as_str())? != self.git
        {
            return Err("The proposal is stale. Review the current inputs.".into());
        }
        Ok(())
    }
}

pub(super) fn accept(
    i: &Inputs<'_>,
    opts: &Options,
    report: Value,
    budget: &mut Budget,
) -> Result<Value> {
    let path = opts
        .draft
        .as_deref()
        .ok_or("Supply --draft REVIEW/source.")?;
    let dir = path
        .parent()
        .filter(|_| path.file_name().is_some_and(|s| s == "source"))
        .ok_or("Expected REVIEW/source.")?;
    let (review, tree) = read_review(dir, budget.bytes)?;
    let draft = tree.sub("source");
    if opts.accept.as_deref() != review["digest"].as_str()
        || review["state"] != "checked"
        || [
            "workspace",
            "git",
            "compiler",
            "incoming",
            "consumer",
            "supplier",
            "cases",
            "policy",
        ]
        .iter()
        .any(|k| review[k] != report[k])
    {
        return Err("The proposal is stale or unchecked. Try the update again.".into());
    }
    let (_, removals) = merge::accounting(i.base, i.local, i.incoming, &draft);
    if !removals.is_empty() && !opts.retire {
        return Err(
            format!("Review and approve removals with --approve-removals: {removals:?}.").into(),
        );
    }
    merge::eligible(i.base, i.local, i.incoming, &draft)?;
    let (mut output, trial) =
        runner::trial(i.state, &draft, &draft == i.incoming, &i.cases, budget)?;
    let n = review["proposed_trial"]
        .as_u64()
        .ok_or("Missing checked trial.")? as usize;
    let old = &review["trials"][n];
    if trial["passed"] != true
        || old["passed"] != true
        || old["source"] != draft.root()
        || old["output"] != output.root()
        || old["observations"] != trial["observations"]
        || old["graph"] != trial["graph"]
    {
        return Err("The checked result is stale, unstable or failed. Review a new trial.".into());
    }
    let mut origin = report["incoming"].clone();
    if opts.git.is_some() {
        git::record_modes(&mut origin, i.incoming);
    }
    record(&mut output, i.incoming, origin, &trial["graph"])?;
    let verify = || {
        i.fresh(budget.bytes)?;
        if Tree::read(dir, budget.bytes)? != tree {
            return Err("The reviewed source changed before acceptance.".into());
        }
        Ok(())
    };
    let mut result = json!({"schema":"source-review-v1","state":"accepted","supplier":report["incoming"],"candidate":draft.root(),"digest":opts.accept,
        "checks_ran":true,"trial":trial,"output":opts.output,"workspace":output.root(),"git":i.git});
    if opts.git.is_some() {
        if opts.output.is_some() {
            return Err("Choose --git-ref or --output.".into());
        }
        result["commit"] = json!(git::publish(i.owner, &output, &i.git, verify)?);
    } else {
        verify()?;
        output.publish(opts.output()?, &[i.owner, i.path, dir])?;
    }
    Ok(result)
}

pub(super) fn read_review(dir: &Path, limit: u64) -> Result<(Value, Tree)> {
    let tree = Tree::read(dir, limit)?;
    let bytes = tree.bytes("proposal.json")?;
    let mut review: Value = serde_json::from_slice(bytes)?;
    if review["schema"] != "source-review-v1" || review["candidate"] != tree.sub("source").root() {
        return Err(
            "The proposal is stale. Recheck the edited source with --try --draft DIR.".into(),
        );
    }
    review["digest"] = json!(digest(bytes));
    Ok((review, tree))
}

pub(super) fn review(dir: &Path, opts: &Options, limit: u64) -> Result<Value> {
    let (report, tree) = read_review(dir, limit)?;
    let Some(expected) = &opts.discard else {
        return Ok(report);
    };
    if report["digest"] != *expected
        || tree
            .0
            .keys()
            .any(|k| k != "proposal.json" && !k.starts_with("source/"))
        || dir.join(".git").exists()
        || Tree::read(dir, limit)? != tree
    {
        return Err("The proposal changed. Leave it intact for review.".into());
    }
    for key in tree.0.keys().filter(|k| k.starts_with("source/")) {
        let file = dir.join(key);
        fs::remove_file(&file)?;
        for parent in file.ancestors().skip(1).take_while(|p| *p != dir) {
            if fs::remove_dir(parent).is_err() {
                break;
            }
        }
    }
    fs::remove_file(dir.join("proposal.json"))?;
    let _ = fs::remove_dir(dir);
    Ok(json!({"schema":"source-review-v1","state":"discarded","digest":expected}))
}

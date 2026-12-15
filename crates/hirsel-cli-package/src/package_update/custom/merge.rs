use super::*;
use std::process::Command;

pub(super) fn take(tree: &mut Tree, from: &Tree, path: &str) {
    if let Some(blob) = from.0.get(path) {
        tree.0.insert(path.to_owned(), blob.clone());
    } else {
        tree.0.remove(path);
    }
}

pub(super) fn carry(
    base: &Tree,
    local: &Tree,
    incoming: &Tree,
    budget: &mut runner::Budget,
) -> Result<(Tree, Vec<String>)> {
    let mut result = incoming.clone();
    let mut unresolved = vec![];
    for path in base.changed(local) {
        if budget.expired() {
            unresolved.push(path);
            continue;
        }
        let old = base.0.get(&path);
        let here = local.0.get(&path);
        let new = incoming.0.get(&path);
        if here == new {
            continue;
        }
        if old == new {
            take(&mut result, local, &path);
            continue;
        }
        let (Some(a), Some(b), Some(c)) = (old, here, new) else {
            unresolved.push(path);
            continue;
        };
        let mut merged = c.clone();
        if a.mode == c.mode {
            merged.mode = b.mode;
        } else if b.mode != a.mode && b.mode != c.mode {
            unresolved.push(path);
            continue;
        }
        if a.bytes == c.bytes {
            merged.bytes = b.bytes.clone();
        } else if a.bytes != b.bytes && b.bytes != c.bytes {
            if [a, b, c]
                .iter()
                .any(|f| f.bytes.contains(&0) || std::str::from_utf8(&f.bytes).is_err())
            {
                unresolved.push(path);
                continue;
            }
            if budget.used >= budget.work {
                budget.exhausted = true;
                unresolved.push(path);
                continue;
            }
            budget.used += 1;
            let temp = tempfile::tempdir()?;
            for (file, blob) in [("local", b), ("base", a), ("incoming", c)] {
                fs::write(temp.path().join(file), &blob.bytes)?;
            }
            let out = Command::new("git")
                .current_dir(temp.path())
                .args(["merge-file", "-p", "local", "base", "incoming"])
                .output()?;
            if !out.status.success() {
                unresolved.push(path.clone());
                if budget.expired() || budget.used >= budget.work {
                    budget.exhausted = true;
                    continue;
                }
                budget.used += 1;
                let alternative = Command::new("git")
                    .current_dir(temp.path())
                    .args(["merge-file", "-p", "--ours", "local", "base", "incoming"])
                    .output()?;
                if !alternative.status.success() {
                    continue;
                }
                merged.bytes = alternative.stdout.into();
            } else {
                merged.bytes = out.stdout.into();
            }
        }
        result.0.insert(path, merged);
    }
    Ok((result, unresolved))
}

pub(super) fn accounting(
    base: &Tree,
    local: &Tree,
    incoming: &Tree,
    candidate: &Tree,
) -> (Vec<Value>, Vec<String>) {
    let mut rows = vec![];
    let mut removals = vec![];
    for path in base.changed(local) {
        let local_file = local.0.get(&path);
        let stock = incoming.0.get(&path);
        let draft = candidate.0.get(&path);
        let disposition = if local_file == stock && stock == draft {
            "identical"
        } else if local_file == draft {
            "carried"
        } else if stock == draft {
            "proposed_removal"
        } else {
            "replaced"
        };
        if disposition != "carried" {
            removals.push(path.clone());
        }
        rows.push(
            json!({"path":path,"disposition":disposition,"coverage":"unproven",
            "candidate":draft.map(tree::Blob::describe)}),
        );
    }
    (rows, removals)
}

pub(super) fn eligible(base: &Tree, local: &Tree, incoming: &Tree, draft: &Tree) -> Result<()> {
    if draft.bytes(MANIFEST)? != incoming.bytes(MANIFEST)? {
        return Err("Review manifest, identity and authority changes separately. Keep the incoming manifest in the draft.".into());
    }
    for path in base.changed(incoming) {
        if base.0.get(&path) == draft.0.get(&path) && local.0.get(&path) == base.0.get(&path) {
            return Err(format!("The draft reverts the incoming change to {path:?}.").into());
        }
    }
    if draft == base && incoming != base {
        return Err("The draft reverts the supplier release.".into());
    }
    Ok(())
}

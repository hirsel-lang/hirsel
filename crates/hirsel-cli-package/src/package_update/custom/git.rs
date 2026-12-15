use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

fn git(dir: &Path, args: &[&str], input: &[u8]) -> Result<String> {
    let mut child = Command::new("git")
        .current_dir(dir)
        .args(["--no-replace-objects", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let written = child
        .stdin
        .take()
        .ok_or("Missing Git input.")?
        .write_all(input);
    let out = child.wait_with_output()?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned().into());
    }
    written?;
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

pub(super) fn expected(dir: &Path, reference: Option<&str>) -> Result<Value> {
    if !dir.join(".git").exists() {
        if reference.is_some() {
            return Err("--git-ref needs a repository at the owner root.".into());
        }
        return Ok(Value::Null);
    }
    let head = git(dir, &["rev-parse", "--verify", "HEAD"], &[])?;
    let mut info = json!({"head":head});
    if let Some(name) = reference {
        if !name.starts_with("refs/hirsel/") {
            return Err("Use a private proposal ref under refs/hirsel/.".into());
        }
        git(dir, &["check-ref-format", name], &[])?;
        let old = git(dir, &["for-each-ref", "--format=%(objectname)", name], &[])?;
        info["reference"] = json!(name);
        info["expected"] = json!(if old.is_empty() {
            "0".repeat(head.len())
        } else {
            old
        });
    }
    Ok(info)
}

fn write_tree(dir: &Path, tree: &Tree) -> Result<String> {
    let mut body = Vec::new();
    let mut subdirs = BTreeSet::new();
    for (key, blob) in &tree.0 {
        if let Some((sub, _)) = key.split_once('/') {
            if subdirs.insert(sub) {
                let id = write_tree(dir, &tree.sub(sub))?;
                write!(body, "040000 tree {id}\t{sub}\0")?;
            }
        } else {
            let mode = if blob.mode & 0o111 != 0 {
                "100755"
            } else {
                "100644"
            };
            let id = git(dir, &["hash-object", "-w", "--stdin"], &blob.bytes)?;
            write!(body, "{mode} blob {id}\t{key}\0")?;
        }
    }
    git(dir, &["mktree", "-z"], &body)
}

pub(super) fn publish(
    dir: &Path,
    tree: &Tree,
    expected: &Value,
    verify: impl FnOnce() -> Result<()>,
) -> Result<String> {
    let field = |key: &str| expected[key].as_str().ok_or("Missing expected Git state.");
    let head = field("head")?;
    let reference = field("reference")?;
    let old = field("expected")?;
    let root = write_tree(dir, tree)?;
    let commit = git(
        dir,
        &[
            "commit-tree",
            &root,
            "-p",
            head,
            "-m",
            "Update the supplier release and preserve consumer checks",
        ],
        &[],
    )?;
    verify()?;
    let commands =
        format!("start\nverify HEAD {head}\nupdate {reference} {commit} {old}\nprepare\ncommit\n");
    git(
        dir,
        &["update-ref", "--no-deref", "--stdin"],
        commands.as_bytes(),
    )?;
    Ok(commit)
}

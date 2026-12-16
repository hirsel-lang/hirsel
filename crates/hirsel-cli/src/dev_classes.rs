//! The developer's approval of an App's dev classes. A checked plan requests each Hub
//! member's class lines; only the developer's recorded approval grants them. Before a session
//! starts anything, each requested line is reviewed against that record, and a line outside it
//! waits for an explicit approval of exactly the reviewed lines.
use super::Error;
use crate::launcher::session::Wire;
use crate::operator::{CeilingBinding, ClassCeiling, ClassLine, Code};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Write};
use std::path::PathBuf;

/// One requested field a member's approval does not cover.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Widening {
    pub(super) member: String,
    pub(super) class: String,
    pub(super) field: &'static str,
}

/// The developer's recorded class approval of each Hub member of one App in one workspace.
pub(super) trait Record {
    fn approved(&self, member: &str) -> Result<Vec<ClassLine>, Error>;
    /// Replace `member`'s approval with `lines`.
    fn approve(&mut self, member: &str, lines: &[ClassLine]) -> Result<(), Error>;
}

/// The record the session's launcher keeps in its Catalog state, read and written before
/// that Catalog starts.
pub(super) struct CatalogRecord {
    pub(super) state: PathBuf,
    /// The session's Place members, whom the Catalog's headroom covers beside the children.
    pub(super) members: u64,
}

impl Record for CatalogRecord {
    fn approved(&self, member: &str) -> Result<Vec<ClassLine>, Error> {
        Ok(crate::launcher::dev::dev_class_approval(
            &self.state,
            member,
        )?)
    }

    fn approve(&mut self, member: &str, lines: &[ClassLine]) -> Result<(), Error> {
        crate::launcher::dev::approve_dev_classes(&self.state, self.members, member, lines.to_vec())
            .map_err(|why| refusal(member, &why.to_string()))
    }
}

/// A binding is inside the approval only as one of its bindings, values and all, as the
/// Catalog binds a template's grant to a ceiling binding; dropping a whole binding narrows.
fn ceiling_widens(checked: &ClassCeiling, approved: &ClassCeiling) -> bool {
    let covered = |b: &CeilingBinding| approved.other.contains(b);
    !checked.other.iter().all(covered)
        || (checked.front.is_some() && checked.front != approved.front)
        || match (&checked.cores, &approved.cores) {
            (None, _) => false,
            (Some(c), Some(a)) => c.dedicated > a.dedicated,
            (Some(_), None) => true,
        }
}

/// Each field of `checked` that `approved`, the approved line of the same class, does not
/// cover, by the rule the Catalog enforces. Counts widen upward (a line with no `memory` is
/// unbounded), roots by any the approval lacks, the ceiling by any binding it lacks, `fork` to
/// true; room, origin, retirement and net allowances by any change.
pub(super) fn widened(checked: &ClassLine, approved: Option<&ClassLine>) -> Vec<&'static str> {
    let Some(approved) = approved else {
        return vec!["class"];
    };
    let mut fields = Vec::new();
    match (&checked.code, &approved.code) {
        (Code::Published(roots, publications), Code::Published(held, limit)) => {
            if !roots.iter().all(|r| held.contains(r)) {
                fields.push("roots");
            }
            if publications > limit {
                fields.push("publications");
            }
        }
        (Code::Pinned(root), Code::Pinned(held)) => {
            if root != held {
                fields.push("recipe");
            }
        }
        _ => return vec!["class"],
    }
    let pinned = matches!(checked.code, Code::Pinned(_));
    if (pinned && checked.ceiling != approved.ceiling)
        || ceiling_widens(&checked.ceiling, &approved.ceiling)
    {
        fields.push("ceiling");
    }
    if checked.children > approved.children {
        fields.push("children");
    }
    let memory = match (checked.memory, approved.memory) {
        (_, None) => false,
        (Some(c), Some(a)) => c > a,
        (None, Some(_)) => true,
    };
    if memory {
        fields.push("memory");
    }
    if checked.asset_bytes > approved.asset_bytes {
        fields.push("asset_bytes");
    }
    if checked.room != approved.room {
        fields.push("room");
    }
    if checked.fork == Some(true) && approved.fork != Some(true) {
        fields.push("fork");
    }
    if checked.origin != approved.origin {
        fields.push("origin");
    }
    if checked.retire != approved.retire {
        fields.push("retire");
    }
    if pinned && checked.delegation != approved.delegation {
        fields.push("delegation");
    } else if let Some(requested) = &checked.delegation
        && approved.delegation.as_ref().is_none_or(|held| {
            requested.depth > held.depth
                || requested.births > held.births
                || requested.retained_bytes > held.retained_bytes
                || requested.templates > held.templates
                || requested.builds > held.builds
                || requested
                    .rights
                    .iter()
                    .any(|right| !held.rights.contains(right))
        })
    {
        fields.push("delegation");
    }
    if checked.net_allowances != approved.net_allowances {
        fields.push("net_allowances");
    }
    fields
}

/// The review of a session's requested class lines against the record.
#[derive(Debug)]
pub(super) struct Review {
    /// Each member with a widened line, and every line it requests.
    pending: Vec<(String, Vec<ClassLine>)>,
    pub(super) widened: Vec<Widening>,
    /// A pinned review binds the full selection across preparation and launch.
    selected: Option<Vec<(String, Vec<ClassLine>)>>,
    pub(super) digest: String,
}

impl Review {
    /// Review `requests`, each Hub member with the class lines its checked plan requests.
    pub(super) fn new(
        record: &impl Record,
        requests: &[(String, Vec<ClassLine>)],
    ) -> Result<Self, Error> {
        let mut pending = Vec::new();
        let mut widenings = Vec::new();
        for (member, lines) in requests {
            let approved = record.approved(member)?;
            let mut found = Vec::new();
            for line in lines {
                let held = approved.iter().find(|a| a.param == line.param);
                found.extend(widened(line, held).into_iter().map(|field| Widening {
                    member: member.clone(),
                    class: line.param.clone(),
                    field,
                }));
            }
            if !found.is_empty() {
                widenings.extend(found);
                pending.push((member.clone(), lines.clone()));
            }
        }
        let selected = requests
            .iter()
            .any(|(_, lines)| {
                lines
                    .iter()
                    .any(|line| matches!(line.code, Code::Pinned(_)))
            })
            .then(|| requests.to_vec());
        let mut hash = Sha256::new();
        for (member, lines) in selected.as_ref().unwrap_or(&pending) {
            for part in
                std::iter::once(member.as_bytes().to_vec()).chain(lines.iter().map(Wire::encode))
            {
                hash.update((part.len() as u64).to_le_bytes());
                hash.update(&part);
            }
            hash.update(u64::MAX.to_le_bytes());
        }
        Ok(Self {
            selected,
            pending,
            widened: widenings,
            digest: hirsel_core_ids::hex::encode(&hash.finalize()),
        })
    }

    pub(super) fn is_clear(&self) -> bool {
        self.pending.is_empty()
    }

    /// The pending signal: a `class-approval` event that names each widened field.
    pub(super) fn event(&self) -> serde_json::Value {
        let pending = self
            .widened
            .iter()
            .map(|w| serde_json::json!({"member": w.member, "class": w.class, "field": w.field}))
            .collect::<Vec<_>>();
        serde_json::json!({"event": "class-approval", "digest": self.digest, "pending": pending, "lines": self.lines()})
    }

    fn lines(&self) -> Vec<String> {
        let mut out = Vec::new();
        for (member, lines) in self.selected.as_ref().unwrap_or(&self.pending) {
            for line in lines {
                let code = match &line.code {
                    Code::Published(roots, n) => format!("roots={} publications={n}", roots.len()),
                    Code::Pinned(root) => {
                        format!("pinned recipe={}", hirsel_core_ids::hex::encode(root))
                    }
                };
                out.push(format!(
                    "{member}/{}: {code} children={} memory={} retire={:?} room={:?} fork={} origin={:?} asset_bytes={} net_allowances={:?} delegation={:?} ceiling=[{}]",
                    line.param,
                    line.children,
                    line.memory.map_or("default".into(), |m| m.to_string()),
                    line.retire, line.room, line.fork.unwrap_or(false), line.origin, line.asset_bytes, line.net_allowances,
                    line.delegation,
                    line.ceiling.lines().collect::<Vec<_>>().join(", "),
                ));
            }
        }
        out
    }
}

/// How the developer answers a pending review.
pub(super) enum Answer<R, W> {
    /// `--approve-classes DIGEST`.
    Digest(String),
    /// The verdict prompt on a terminal.
    Prompt(R, W),
    /// No way to answer: the review refuses.
    None,
}

fn refusal(member: &str, why: &str) -> Error {
    Box::new(crate::app_cli::refusal("APP-APPROVAL", why, member, ""))
}

/// Settle `review` before anything starts. A clear review answers nothing. A pending one is
/// announced, then approved only by its exact digest or an explicit verdict, which records
/// each pending member's requested lines.
pub(super) fn settle<R: BufRead, W: Write>(
    review: &Review,
    record: &mut impl Record,
    answer: Answer<R, W>,
    announce: impl FnOnce(&Review) -> std::io::Result<()>,
) -> Result<(), Error> {
    if review.is_clear() {
        if review.selected.is_none() || !matches!(&answer, Answer::Digest(_)) {
            return Ok(());
        }
    } else {
        announce(review)?;
    }
    let approved = match answer {
        Answer::Digest(digest) if digest == review.digest => true,
        Answer::Digest(_) => {
            return Err(refusal(
                "",
                &format!(
                    "--approve-classes names another review; this review is {}",
                    review.digest
                ),
            ));
        }
        Answer::Prompt(mut reader, mut writer) => {
            for line in review.lines() {
                writeln!(writer, "{line}")?;
            }
            for w in &review.widened {
                writeln!(writer, "{}/{} widens {}", w.member, w.class, w.field)?;
            }
            hirsel_cli_output::input::read_verdict(&mut reader, &mut writer)?
                == hirsel_config_schema::host_v1::Verdict::Approve
        }
        Answer::None => false,
    };
    if !approved {
        let named = review
            .widened
            .iter()
            .map(|w| format!("{}/{} {}", w.member, w.class, w.field))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(refusal(
            "",
            &format!(
                "dev classes exceed the developer's approval ({named}); approve with --approve-classes {} or answer the prompt on a terminal",
                review.digest
            ),
        ));
    }
    for (member, lines) in &review.pending {
        record.approve(member, lines)?;
    }
    Ok(())
}

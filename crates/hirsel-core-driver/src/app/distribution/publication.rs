use super::{
    BTreeMap, BTreeSet, Digest, Hash, Output, PermissionOffer, Result, Sha256, capture::Files,
    hash, manifest::Manifests,
};
use crate::app::{Capture, CheckedPlan, ClassPolicy, Fact, Kind};
use hirsel_core_ids::launch::ClassFront;
use hirsel_pkg::{
    package_lock::{self, LockSource, RowKind},
    root_evidence::Submission,
};
use serde::Serialize;

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(tag = "code")]
pub enum PublicationCeiling {
    Published {
        count: u64,
        package: String,
        policy: ClassPolicy,
        grants: Vec<String>,
        front: Option<ClassFront>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct Publication {
    pub hub: String,
    pub param: String,
    /// Projected from the class and package already bound in the declaration.
    pub ceiling: PublicationCeiling,
    pub tree: Hash,
    pub assets: Option<Hash>,
    pub member_key: String,
    pub permissions: Vec<PermissionOffer>,
}

impl Publication {
    fn record(&self) -> Vec<u8> {
        let mut row = Output::default();
        row.text(&self.hub);
        row.text(&self.param);
        row.fixed(&self.tree);
        row.number(self.assets.is_some() as u64);
        if let Some(generation) = self.assets {
            row.fixed(&generation)
        }
        // The member key references the complete checked offers in the same D.
        row.text(&self.member_key);
        row.0
    }
}

pub(super) fn encode(rows: &[Publication], out: &mut Output) {
    out.sorted(rows.iter().map(Publication::record));
}

fn field(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(&(value.len() as u64).to_le_bytes());
    out.extend_from_slice(value);
}

fn tree_body(package: &str, grants: &[String], files: &BTreeMap<String, &[u8]>) -> Vec<u8> {
    let mut out = Vec::new();
    field(&mut out, package.as_bytes());
    out.extend_from_slice(&(grants.len() as u64).to_le_bytes());
    for grant in grants {
        field(&mut out, grant.as_bytes())
    }
    out.extend_from_slice(&(files.len() as u64).to_le_bytes());
    for (path, data) in files {
        field(&mut out, path.as_bytes());
        field(&mut out, data);
    }
    out
}

/// Exact input to the manager's existing Places interface. Paths are relative
/// to their named asset roots. A declared empty root is preserved.
pub struct PublicationInput<'a> {
    pub payload: Vec<u8>,
    pub assets: BTreeMap<String, BTreeMap<String, &'a [u8]>>,
}

impl super::Portable {
    /// Rebuild from the captured closure and its plan before site binding. The selected
    /// manager, parameter, member, tree and assets must all agree with D.
    pub fn publication_input(
        &self,
        capture: &Capture,
        plan: &CheckedPlan,
        hub: &str,
        param: &str,
    ) -> Result<PublicationInput<'_>> {
        let row = self
            .publications()
            .iter()
            .find(|p| p.hub == hub && p.param == param)
            .ok_or("unknown publication")?;
        let child = plan
            .provenance
            .iter()
            .map(|(r, _)| r)
            .find(|r| {
                r.kind == Kind::Publication
                    && r.key == hub
                    && r.slot == param
                    && r.peer == row.member_key
            })
            .ok_or("missing publication source")?;
        let class = class_of(plan, child)?;
        let (actual, input) = materialize(capture, plan, &self.files, child, class)?;
        if *row != actual {
            return Err("publication differs from the checked declaration".into());
        }
        Ok(input)
    }
}

fn generation<'a>(
    plan: &CheckedPlan,
    child: &str,
    files: &'a Files,
    limit: u64,
    input: &mut PublicationInput<'a>,
) -> Result<Option<Hash>> {
    let mut roots = BTreeSet::new();
    let mut assets = BTreeMap::new();
    let mut remaining = limit;
    for (r, _) in &plan.provenance {
        if r.kind != Kind::PlaceAssets || r.key != child {
            continue;
        }
        if !roots.insert(&r.slot) {
            return Err("duplicate publication asset root".into());
        }
        let root = input.assets.entry(r.slot.clone()).or_default();
        let prefix = format!("{}/", r.value);
        for (path, entry) in files.entries.range(prefix.clone()..) {
            let Some(name) = path.strip_prefix(&prefix) else {
                break;
            };
            let Some((digest, len)) = entry else { continue };
            root.insert(name.to_owned(), &files.blobs[digest]);
            remaining = remaining
                .checked_sub(*len as u64)
                .ok_or("publication exceeds class asset ceiling")?;
            if assets
                .insert(format!("{}/{name}", r.slot), (digest, *len as u64))
                .is_some()
            {
                return Err("duplicate publication asset".into());
            }
        }
    }
    if roots.is_empty() {
        return Ok(None);
    }
    let mut hash = Sha256::new();
    hash.update(b"hirsel.assets.generation\0");
    hash.update((roots.len() as u32).to_le_bytes());
    for name in roots {
        hash.update((name.len() as u32).to_le_bytes());
        hash.update(name.as_bytes());
    }
    hash.update((assets.len() as u32).to_le_bytes());
    for (path, (digest, len)) in assets {
        hash.update((path.len() as u32).to_le_bytes());
        hash.update(path.as_bytes());
        hash.update(digest);
        hash.update(len.to_le_bytes());
    }
    Ok(Some(hash.finalize().into()))
}

// Reconstruct the child's production workspace, including a lock derived from
// resolved edges. Acquisition locators and unrelated workspace members stay out.
fn tree(capture: &Capture, child: &Fact, files: &Files, grants: &[String]) -> Result<Vec<u8>> {
    let ws = &capture.resolution.workspace;
    let mut rows = hirsel_pkg_registry::package_lock::make_rows(&capture.resolution);
    let id = rows
        .iter()
        .find_map(|(id, row)| match &row.kind {
            RowKind::Member { dir, .. } if dir == &child.selector => Some(id.clone()),
            _ => None,
        })
        .ok_or("missing publication source member")?;
    let mut needed = vec![id];
    let mut closure = BTreeSet::new();
    let mut manifests = Manifests::new(ws.root_manifest().map_err(|e| e.to_string())?)?;
    let mut input = BTreeMap::new();
    while let Some(id) = needed.pop() {
        if !closure.insert(id.clone()) {
            continue;
        }
        let row = rows.get_mut(&id).ok_or("missing publication dependency")?;
        needed.extend(row.edges.iter().cloned());
        match &mut row.kind {
            RowKind::Toolchain => (),
            RowKind::Published { source, .. } => {
                *source = LockSource::Store;
                manifests.selections.insert(id.to_string());
            }
            RowKind::Member { dir, .. } => {
                manifests.members.insert(dir.clone());
                let member = ws.members.get(&id).ok_or("missing publication member")?;
                if !member.content.foreign.is_empty() {
                    return Err("unsupported publication foreign source".into());
                }
                let content = &member.content;
                for name in content
                    .files
                    .keys()
                    .chain(content.assets.keys())
                    .map(String::as_str)
                    .chain(["hirsel.hcfg"])
                {
                    let path = if dir == "." {
                        name.to_owned()
                    } else {
                        format!("{dir}/{name}")
                    };
                    let (digest, _) = files
                        .entries
                        .get(&path)
                        .copied()
                        .flatten()
                        .ok_or("missing publication file")?;
                    input.insert(path, files.blobs[&digest].as_slice());
                }
            }
        }
    }
    rows.retain(|id, _| closure.contains(id));
    let lock = package_lock::encode(&rows);
    let root = manifests.manifest(ws.root_manifest().map_err(|e| e.to_string())?)?;
    input.insert("hirsel.hcfg".into(), &root);
    input.insert("hirsel.lock".into(), lock.as_bytes());
    let body = tree_body(&child.selector, grants, &input);
    Submission::parse(&body)?;
    Ok(body)
}

fn class_of<'a>(plan: &'a CheckedPlan, child: &Fact) -> Result<&'a Fact> {
    plan.provenance
        .iter()
        .map(|(r, _)| r)
        .find(|r| r.kind == Kind::Class && r.key == child.key && r.slot == child.slot)
        .ok_or_else(|| "missing publication class".into())
}

fn materialize<'a>(
    capture: &Capture,
    plan: &CheckedPlan,
    files: &'a Files,
    child: &Fact,
    class: &Fact,
) -> Result<(Publication, PublicationInput<'a>)> {
    let permissions = plan
        .release
        .permissions
        .get(&child.peer)
        .ok_or("missing publication member")?;
    if !child.value.is_empty() {
        return Err("publication requires the package entry".into());
    }
    let ceiling = plan
        .class_ceilings
        .get(&class.peer)
        .ok_or("missing publication grant ceiling")?;
    let requested = plan
        .requested_grants
        .get(&child.peer)
        .ok_or("missing publication grants")?;
    let source = capture
        .resolution
        .workspace
        .members
        .values()
        .find(|m| {
            m.directory == std::path::Path::new(&child.selector)
                || (child.selector == "." && m.directory.as_os_str().is_empty())
        })
        .ok_or("missing publication member")?;
    let declared = source
        .package
        .program
        .as_ref()
        .and_then(|p| p.grants.as_ref())
        .ok_or("missing explicit publication grants")?;
    let allowed = crate::app::class_grants(declared)
        .filter(|g| requested.contains(&crate::app::grant_text(g)))
        .cloned()
        .collect::<Vec<_>>();
    if allowed
        .iter()
        .any(|g| !ceiling.contains(&crate::app::grant_text(g)))
    {
        return Err("publication grants exceed class ceiling".into());
    }
    let mut grants = crate::app::publication_grants(allowed);
    grants.sort();
    if grants.windows(2).any(|p| p[0] == p[1]) {
        return Err("duplicate publication grant".into());
    }
    let mut input = PublicationInput {
        payload: tree(capture, child, files, &grants)?,
        assets: BTreeMap::new(),
    };
    let policy = class
        .class_policy
        .as_ref()
        .ok_or("missing publication policy")?;
    let row = Publication {
        hub: child.key.clone(),
        param: child.slot.clone(),
        ceiling: PublicationCeiling::Published {
            count: class.publications,
            package: class.selector.clone(),
            policy: policy.clone(),
            grants: ceiling.clone(),
            front: super::capture::class_front(plan, class).cloned(),
        },
        tree: hash("hirsel.app-publication.v1", &input.payload),
        assets: generation(plan, &child.peer, files, policy.asset_bytes, &mut input)?,
        member_key: child.peer.clone(),
        permissions: permissions.clone(),
    };
    Ok((row, input))
}

pub(super) fn collect(
    capture: &Capture,
    plan: &CheckedPlan,
    files: &Files,
) -> Result<Vec<Publication>> {
    let facts = || plan.provenance.iter().map(|(r, _)| r);
    let mut mapped = BTreeSet::new();
    let mut rows = Vec::new();
    for child in facts().filter(|r| r.kind == Kind::Publication) {
        let class = class_of(plan, child)?;
        if !mapped.insert((&class.key, &class.slot))
            || facts().any(|r| r.kind == Kind::Class && r.peer == class.peer && r.required)
        {
            return Err("publication requires a unique exclusively Published class".into());
        }
        rows.push(materialize(capture, plan, files, child, class)?.0);
    }
    if !rows.is_empty()
        && facts()
            .any(|r| r.kind == Kind::Class && !r.required && !mapped.contains(&(&r.key, &r.slot)))
    {
        return Err("unmapped Published class".into());
    }
    rows.sort_by_cached_key(Publication::record);
    Ok(rows)
}

#[test]
fn publication_tree_matches_host_input() {
    for (contents, expected) in [
        (
            b"a",
            "8b8ab16632427952626cdbf0efcb51ccd4d30a2a6b56cfab8c54a7f10750c28d",
        ),
        (
            b"b",
            "cb62473a81aa7b421c3d972fa54a053e4d3c51b1716d76c3c7f7219746b7aec6",
        ),
    ] {
        let body = tree_body(
            ".",
            &[],
            &BTreeMap::from([("main.hirsel".into(), contents.as_slice())]),
        );
        assert_eq!(
            hirsel_core_ids::hex::encode(&hash("hirsel.app-publication.v1", &body)),
            expected
        );
    }
}

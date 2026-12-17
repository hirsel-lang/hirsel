use super::{BTreeMap, BTreeSet, Output, Result};
use crate::app::{Capture, CheckedPlan, Evaluator, Kind, Protocol};
use crate::{CheckRequest, Meter};
use hirsel_core_ids::{DefPath, PackageId};
use serde::Serialize;

mod source;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum PermissionKind {
    Compute,
    Transact,
    Query,
    Granted,
    Room,
    Event,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub enum PermissionRecovery {
    Recovered,
    Unrecovered,
    Participating,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct PermissionOffer {
    pub key: String,
    pub member: String,
    pub interface: String,
    pub identity: Vec<u8>,
    pub kind: PermissionKind,
    pub recovery: Option<PermissionRecovery>,
    pub args_fp: u64,
    pub result_fp: u64,
    pub args_max: u64,
    pub reply_max: u64,
    pub review: String,
}

type Members = BTreeMap<String, Vec<PermissionOffer>>;

pub(super) fn encode(members: &Members, out: &mut Output) {
    out.sorted(members.iter().map(|(name, rows)| {
        let mut row = Output::default();
        row.text(name);
        row.number(rows.len() as u64);
        for offer in rows {
            row.text(&offer.key);
            row.text(&offer.member);
            row.text(&offer.interface);
            row.bytes(&offer.identity);
            row.number(offer.kind as u64);
            row.number(offer.recovery.is_some() as u64);
            if let Some(recovery) = offer.recovery {
                row.number(recovery as u64)
            }
            for n in [
                offer.args_fp,
                offer.result_fp,
                offer.args_max,
                offer.reply_max,
            ] {
                row.number(n);
            }
            row.text(&offer.review);
        }
        row.0
    }));
}

fn name(s: &str) -> bool {
    let first = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    (1..=64).contains(&s.len())
        && first(s.as_bytes()[0])
        && s.bytes().all(|c| first(c) || b"_.-".contains(&c))
}

fn validate(member: &str, interfaces: &BTreeSet<&str>, rows: &[PermissionOffer]) -> Result<()> {
    if !name(member) {
        return Err(format!("invalid permission member {member}"));
    }
    if rows.len() > 64 {
        return Err("more than 64 permission offers".into());
    }
    let mut previous = None;
    for offer in rows {
        if offer.member != member
            || !name(&offer.interface)
            || !name(&offer.key)
            || !interfaces.contains(offer.interface.as_str())
        {
            return Err(format!(
                "invalid permission member, interface or key for {member}"
            ));
        }
        if !(1..=1024).contains(&offer.identity.len())
            || (offer.kind == PermissionKind::Transact) != offer.recovery.is_some()
            || !(1..=262144).contains(&offer.args_max)
            || !(291..=52371).contains(&offer.reply_max)
            || offer.review.len() > 512
            || offer.review.trim().is_empty()
            || offer.review.bytes().any(|b| b.is_ascii_control())
        {
            return Err(format!("invalid permission {}", offer.key));
        }
        let mut key = Output::default();
        key.text(&offer.key);
        key.text(&offer.interface);
        key.bytes(&offer.identity);
        if previous.as_ref().is_some_and(|p| p >= &key.0) {
            return Err(format!("duplicate or unordered permission {}", offer.key));
        }
        previous = Some(key.0);
    }
    Ok(())
}

impl Evaluator {
    pub(in crate::app) fn permissions(
        &mut self,
        capture: &Capture,
        plan: &CheckedPlan,
    ) -> Result<Members> {
        let mut members = Members::new();
        let ws = &capture.resolution.workspace;
        for (root, _) in &plan.provenance {
            if !matches!(root.kind, Kind::Host | Kind::Job | Kind::Local) {
                continue;
            }
            let (id, member) = ws
                .members
                .iter()
                .find(|(_, m)| {
                    if m.directory.as_os_str().is_empty() {
                        root.package == "."
                    } else {
                        m.directory == std::path::Path::new(&root.package)
                    }
                })
                .ok_or("missing permission owner")?;
            let rows = members.entry(root.key.clone()).or_default();
            let published = plan
                .provenance
                .iter()
                .any(|(r, _)| r.kind == Kind::Publication && r.peer == root.key);
            let declared = member
                .content
                .files
                .values()
                .any(|s| source::declared(&s.bytes));
            if !published && !declared {
                continue;
            }
            let dir = capture
                .resolution
                .package_dir(id, false, crate::installation::installed_packages)
                .map_err(|e| e.to_string())?;
            let package = dir.package.package.clone();
            let mut request =
                CheckRequest::from_app(dir, None, &self.store).map_err(|e| e.to_string())?;
            if !root.value.is_empty() {
                let mut entry = member.package.entry.clone();
                let mut segments: Vec<_> = root.value.split('.').map(str::to_owned).collect();
                entry.item_mut().name = segments.pop().ok_or("missing Place entry")?;
                if !segments.is_empty() {
                    entry.item_mut().modules = segments
                }
                request.entry = Some(entry);
            }
            let entry = request.entry.clone();
            let mut proof = Proof {
                package: package.clone(),
                entry,
                published,
                declared,
                offers: None,
            };
            self.check_member(request, &package, Some(&mut proof))
                .map_err(|e| e.to_string())?;
            *rows = proof.offers.ok_or("permission check incomplete")?;
            let interfaces = plan
                .provenance
                .iter()
                .filter_map(|(r, _)| {
                    (r.kind == Kind::Export
                        && r.protocol == Protocol::Runner
                        && r.key == root.key
                        && r.package == root.package)
                        .then_some(r.slot.as_str())
                })
                .collect();
            validate(&root.key, &interfaces, rows)?;
        }
        Ok(members)
    }

    pub(super) fn check_member(
        &mut self,
        mut request: CheckRequest,
        package: &PackageId,
        proof: Option<&mut dyn crate::checked::ProductProof>,
    ) -> std::io::Result<std::sync::Arc<crate::CheckProduct>> {
        let mut meter = Meter::new(false);
        request.use_image(self.image.clone())?;
        let shipped: Vec<_> =
            crate::installation::Installed::discover(&hirsel_host_tools::compiler_executable()?)?
                .map(|i| i.images())
                .into_iter()
                .collect();
        crate::image::use_package_images(
            self.compiler,
            &mut request,
            Some(package),
            &crate::image::ImageStores {
                checked: &shipped,
                produced: &self.store.join("images"),
            },
            None,
            &mut meter,
        )?;
        let checked = hirsel_core_ids::published::catch_io(|| {
            self.driver
                .check_inner::<false>(
                    request,
                    &mut meter,
                    None,
                    crate::AuthorityReport::None,
                    &[],
                    proof,
                    crate::checked::CheckReuse::Ordinary,
                )?
                .product()
        })?;
        if let Some(d) = checked.diagnostics.first() {
            return Err(std::io::Error::other(checked.render_refusal(d)?));
        }
        if !checked.accepted() {
            return Err(std::io::Error::other("permission source rejected"));
        }
        Ok(checked)
    }
}

struct Proof {
    package: PackageId,
    entry: Option<DefPath>,
    published: bool,
    declared: bool,
    offers: Option<Vec<PermissionOffer>>,
}

#[test]
fn permission_order_compares_encoded_binding_tuples() {
    let offer = |key: &str, interface: &str, n: usize| PermissionOffer {
        key: key.into(),
        member: "api".into(),
        interface: interface.into(),
        identity: vec![3; n],
        kind: PermissionKind::Compute,
        recovery: None,
        args_fp: 0,
        result_fp: 0,
        args_max: 1,
        reply_max: 8192,
        review: "Read".into(),
    };
    let interfaces = BTreeSet::from(["z", "aa"]);
    validate("api", &interfaces, &[]).unwrap();
    assert!(validate("-api", &interfaces, &[]).is_err());
    let valid = [
        offer("z", "z", 256),
        offer("z", "z", 255),
        offer("z", "aa", 256),
        offer("aa", "z", 256),
    ];
    validate("api", &interfaces, &valid).unwrap();
    for pair in valid.windows(2) {
        let [a, b] = pair else {
            unreachable!("windows(2) yields exactly two offers")
        };
        assert!(
            validate("api", &interfaces, &[b.clone(), a.clone()])
                .unwrap_err()
                .contains("unordered")
        );
    }
    let mut different = valid[0].clone();
    different.review = "Other limit".into();
    different.args_max = 2;
    assert!(
        validate("api", &interfaces, &[valid[0].clone(), different])
            .unwrap_err()
            .contains("duplicate")
    );
}

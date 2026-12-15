//! Which parts of an installed packed record a program takes. Every member
//! the program admits under another owner and every member with a changed
//! site seeds a walk over the reverse edges of members and parts; every
//! member the Place enters, which the program defines itself, seeds a walk
//! over the parts that define it or link against those. A Place's class
//! helpers are private copies, so the originals they project keep their
//! recorded code. A part survives when no walk reaches it; a lent module,
//! only when they reach none of its members and the program uses an export.
use super::*;
use std::collections::VecDeque;

/// Why a member cannot come from the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Blocker {
    Owner {
        expected: ContentHash,
        actual: ContentHash,
    },
    Entered,
    Site {
        file: String,
        expected: ContentHash,
        actual: ContentHash,
    },
}

/// A blocked member's edge path to the exact member that blocks it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Witness {
    pub(super) path: Vec<String>,
    pub(super) blocker: Blocker,
}

impl std::fmt::Display for Witness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "path={}", self.path.join(">"))?;
        match &self.blocker {
            Blocker::Owner { expected, actual } => {
                write!(f, " kind=owner expected={expected} actual={actual}")
            }
            Blocker::Entered => write!(f, " kind=entered role=placement"),
            Blocker::Site {
                file,
                expected,
                actual,
            } => write!(
                f,
                " kind=site file={file} expected={expected} actual={actual}"
            ),
        }
    }
}

/// What a program admits: each member's owner, given the one the record
/// bound, or none when it reaches no such member, each source file's digest,
/// and the sorted members its Place enters.
pub(super) struct Program<'a> {
    pub(super) owner: &'a dyn Fn(&Identity, ContentHash) -> io::Result<Option<ContentHash>>,
    pub(super) file: &'a dyn Fn(&str) -> Option<ContentHash>,
    pub(super) entered: &'a [Identity],
}

pub(super) struct Selection {
    pub(super) parts: Vec<bool>,
    pub(super) roots: Vec<bool>,
    pub(super) lent: Vec<bool>,
    pub(super) files: Vec<bool>,
    pub(super) blocked: Vec<(Identity, Witness)>,
}

impl Selection {
    pub(super) fn whole(record: &StdRecord) -> Self {
        Selection {
            parts: vec![true; record.parts.len()],
            roots: vec![true; record.roots.len()],
            lent: vec![true; record.modules.len()],
            files: vec![true; record.points.len()],
            blocked: Vec::new(),
        }
    }

    /// The selection's identity: the record's surviving roots, parts and
    /// loans, which together fix every byte a program takes from it.
    pub(super) fn key(&self, record: &StdRecord) -> Vec<ContentHash> {
        let mut rows: Vec<ContentHash> = (record.parts.iter().zip(&self.parts))
            .filter(|(_, kept)| **kept)
            .map(|(part, _)| part.key)
            .collect();
        rows.extend(
            (record.modules.iter().zip(&self.lent))
                .filter(|(_, kept)| **kept)
                .map(|(module, _)| module.lent.address),
        );
        rows.extend(
            (record.roots.iter().zip(&self.roots))
                .filter(|(_, kept)| **kept)
                .map(|(root, _)| root.code),
        );
        rows
    }
}

pub(super) fn select(record: &StdRecord, program: &Program<'_>) -> io::Result<Selection> {
    let units = record.units.len();
    let files = record_files(record);
    let changed_files: Vec<Option<ContentHash>> = (files.iter())
        .map(|(path, digest)| (program.file)(path).filter(|actual| actual != digest))
        .collect();
    let mut seeds = BTreeMap::new();
    let mut present = vec![false; units];
    for (at, unit) in record.units.iter().enumerate() {
        let owner = (program.owner)(&unit.identity, unit.owner)?;
        present[at] = owner.is_some();
        let changed = match owner {
            None => None,
            Some(actual) if actual != unit.owner => Some(Blocker::Owner {
                expected: unit.owner,
                actual,
            }),
            Some(_) => unit.files.iter().find_map(|&f| {
                let (file, expected) = files[f as usize];
                changed_files[f as usize].map(|actual| Blocker::Site {
                    file: file.to_owned(),
                    expected,
                    actual,
                })
            }),
        };
        let blocker = changed.or_else(|| {
            (program.entered.binary_search(&unit.identity).is_ok()).then_some(Blocker::Entered)
        });
        if let Some(blocker) = blocker {
            seeds.insert(at, blocker);
        }
    }
    let affected = reach(record, &seeds);
    let blocked = (record.roots.iter())
        .filter_map(|root| {
            let at = member(record, &root.identity);
            affected.via[at].filter(|_| present[at])?;
            let mut path = vec![node_name(record, at)];
            let mut node = at;
            while let Some(Some(next)) = affected.via[node] {
                path.push(node_name(record, next));
                node = next;
            }
            let blocker = seeds[&node].clone();
            Some((root.identity.clone(), Witness { path, blocker }))
        })
        .collect();
    let kept = |node: usize| affected.via[node].is_none();
    let roots: Vec<bool> = (record.roots.iter())
        .map(|root| kept(member(record, &root.identity)))
        .collect();
    // Linked parts can call other installed parts. Only the program's own
    // closure needs bitcode for inlining.
    let selected: BTreeSet<String> = (record.roots.iter().zip(&roots))
        .filter(|(root, kept)| **kept && present[member(record, &root.identity)])
        .map(|(root, _)| root.identity.symbol())
        .collect();
    Ok(Selection {
        parts: (0..record.parts.len()).map(|p| kept(units + p)).collect(),
        lent: (record.modules.iter())
            .map(|module| {
                module.lends
                    && module.members.iter().all(|&m| kept(m as usize))
                    && !module.exports.is_disjoint(&selected)
            })
            .collect(),
        roots,
        files: changed_files.iter().map(Option::is_none).collect(),
        blocked,
    })
}

fn member(record: &StdRecord, identity: &Identity) -> usize {
    record
        .units
        .binary_search_by(|unit| unit.identity.cmp(identity))
        .expect("a sound record's root is a member")
}

fn node_name(record: &StdRecord, node: usize) -> String {
    match record.units.get(node) {
        Some(unit)
            if unit.identity.closures.is_empty() && unit.identity.dictionaries.is_empty() =>
        {
            unit.identity.definition.to_string()
        }
        Some(unit) => format!("{}[{}]", unit.identity.definition, unit.identity.symbol()),
        None => match record.parts.get(node - record.units.len()) {
            Some(part) => format!("part:{}", part.def.name),
            None => {
                let module = node - record.units.len() - record.parts.len();
                format!("module:{}", record.modules[module].namespace)
            }
        },
    }
}

/// Each node the walk reaches, with the node it was reached from: `None` for
/// a node never reached, `Some(None)` for a seed.
struct Reached {
    via: Vec<Option<Option<usize>>>,
}

/// Nodes are members, then parts, then modules. A changed member reaches
/// its callers, the parts that define it, and its modules; a module reaches
/// the parts that consume it; a part reaches the parts that name it and the
/// member it defines. An entered member keeps its code but the program
/// defines it, so it reaches only the parts that define it, and a part only
/// the parts that name it and its member: a part that took its code inline
/// or through its module still holds that same code.
fn reach(record: &StdRecord, seeds: &BTreeMap<usize, Blocker>) -> Reached {
    let units = record.units.len();
    let modules = units + record.parts.len();
    let mut reverse = vec![Vec::new(); modules + record.modules.len()];
    for (at, unit) in record.units.iter().enumerate() {
        for &callee in &unit.edges {
            reverse[callee as usize].push(at);
        }
    }
    let mut consumed = vec![false; record.modules.len()];
    for part in &record.parts {
        if part.edges.contains(&Edge::Module) {
            consumed[part.def.module] = true;
        }
    }
    for (m, module) in record.modules.iter().enumerate() {
        if consumed[m] {
            for &member in &module.members {
                reverse[member as usize].push(modules + m);
            }
        }
    }
    let mut linked = vec![Vec::new(); modules];
    for (p, part) in record.parts.iter().enumerate() {
        for edge in &part.edges {
            let from = match *edge {
                Edge::Inlined(at) => at as usize,
                Edge::Module => modules + part.def.module,
                Edge::Private(q) | Edge::Shared(q) | Edge::Imported(q) => units + q as usize,
            };
            reverse[from].push(units + p);
            if !matches!(edge, Edge::Module) {
                linked[from].push(units + p);
            }
        }
        if let Some(at) = part.unit {
            reverse[units + p].push(at as usize);
            linked[units + p].push(at as usize);
        }
    }
    let mut via = vec![None; reverse.len()];
    // A changed member's walk runs first, so a seed it reaches keeps that
    // witness.
    for (entered, edges) in [(false, &reverse), (true, &linked)] {
        let mut queue = VecDeque::new();
        for (&seed, blocker) in seeds {
            if (*blocker == Blocker::Entered) == entered && via[seed].is_none() {
                via[seed] = Some(None);
                queue.push_back(seed);
            }
        }
        while let Some(node) = queue.pop_front() {
            for &consumer in edges.get(node).into_iter().flatten() {
                if via[consumer].is_none() {
                    via[consumer] = Some(Some(node));
                    queue.push_back(consumer);
                }
            }
        }
    }
    Reached { via }
}

#[cfg(test)]
mod laws {
    use super::*;

    fn id(name: &str) -> Identity {
        Identity::plain(DefPath::core(name))
    }

    fn digest(tag: &str) -> ContentHash {
        ContentHash::of_bytes(tag.as_bytes())
    }

    /// Two clients share `ctl` and call distinct callbacks; `other` is
    /// unrelated. Module 0 lends `client_a` with its private helper part,
    /// module 1 lends `client_b` and defines `ctl`'s part, module 2 lends
    /// `other`. `cb_b`'s site lies in `b.hirsel`.
    fn record() -> StdRecord {
        let mut ids: Vec<Identity> = ["cb_a", "cb_b", "client_a", "client_b", "ctl", "other"]
            .map(id)
            .into();
        ids.sort();
        let at = |name: &str| ids.iter().position(|i| *i == id(name)).unwrap() as u32;
        let sorted = |mut rows: Vec<u32>| {
            rows.sort_unstable();
            rows
        };
        let units = (ids.iter())
            .map(|identity| {
                let name = identity.definition.0.name.as_str();
                StdUnit {
                    identity: identity.clone(),
                    owner: digest(name),
                    member: Some(digest(&format!("member {name}"))),
                    files: if name == "cb_b" { vec![0] } else { Vec::new() },
                    edges: match name {
                        "client_a" => sorted(vec![at("cb_a"), at("ctl")]),
                        "client_b" => sorted(vec![at("cb_b"), at("ctl")]),
                        _ => Vec::new(),
                    },
                }
            })
            .collect();
        let module = |root: &str, members: &[&str]| StdModule {
            namespace: format!("$m{root}$std"),
            exports: BTreeSet::from([id(root).symbol()]),
            lends: true,
            lent: Bare::of(root.as_bytes()),
            members: sorted(members.iter().map(|m| at(m)).collect()),
        };
        let part = |name: String, module: usize, unit: Option<&str>, edges: Vec<Edge>| StdPart {
            key: digest(&format!("part {name}")),
            def: Part {
                name,
                strong: true,
                module,
            },
            unit: unit.map(at),
            edges,
            object: None,
        };
        let inlined = |name: &str| vec![Edge::Inlined(at(name))];
        let mut client_a = inlined("client_a");
        client_a.push(Edge::Private(3));
        StdRecord {
            schema: STD_SCHEMA,
            prebuilt: true,
            prepared: Some(digest("prepared")),
            requested: Vec::new(),
            roots: ["client_a", "client_b", "other"]
                .map(|name| StdRoot {
                    identity: id(name),
                    code: digest(&format!("code {name}")),
                    summary: Summary {
                        free: false,
                        opens_bound: true,
                        launches: true,
                        calls_values: 0,
                    },
                })
                .into(),
            units,
            points: BTreeMap::from([("b.hirsel".to_owned(), (digest("b"), Vec::new()))]),
            modules: vec![
                module("client_a", &["cb_a", "client_a", "ctl"]),
                module("client_b", &["cb_b", "client_b", "ctl"]),
                module("other", &["other"]),
            ],
            parts: vec![
                part(id("client_a").symbol(), 0, Some("client_a"), client_a),
                part(
                    id("client_b").symbol(),
                    1,
                    Some("client_b"),
                    inlined("client_b"),
                ),
                part(id("other").symbol(), 2, Some("other"), inlined("other")),
                part("private".into(), 0, None, vec![Edge::Module]),
                part(id("ctl").symbol(), 1, Some("ctl"), inlined("ctl")),
            ],
            shared: BTreeSet::new(),
        }
    }

    fn run(
        record: &StdRecord,
        owners: &[(&str, &str)],
        b_file: &str,
        entered: &[Identity],
    ) -> Selection {
        let owners: BTreeMap<Identity, ContentHash> = (owners.iter())
            .map(|(name, owner)| (id(name), digest(owner)))
            .collect();
        let owner =
            |identity: &Identity, _: ContentHash| io::Result::Ok(owners.get(identity).copied());
        let file = |path: &str| (path == "b.hirsel").then(|| digest(b_file));
        select(
            record,
            &Program {
                owner: &owner,
                file: &file,
                entered,
            },
        )
        .unwrap()
    }

    const ADMITTED: [(&str, &str); 6] = [
        ("cb_a", "cb_a"),
        ("cb_b", "cb_b"),
        ("client_a", "client_a"),
        ("client_b", "client_b"),
        ("ctl", "ctl"),
        ("other", "other"),
    ];

    #[test]
    fn only_a_reached_export_brings_its_bitcode_into_the_program() {
        let record = record();
        let subset = run(&record, &ADMITTED[..5], "b", &[]);
        let all = run(&record, &ADMITTED, "b", &[]);
        assert_eq!(subset.roots, all.roots);
        assert_eq!(subset.parts, all.parts);
        assert_eq!(subset.lent, [true, true, false]);
        assert_eq!(all.lent, [true, true, true]);
        assert_ne!(subset.key(&record), all.key(&record));
    }

    fn path(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| id(n).definition.to_string()).collect()
    }

    #[test]
    fn a_changed_callback_blocks_its_client_and_private_helper_only() {
        let record = record();
        let mut owners = ADMITTED;
        owners[0].1 = "cb_a changed";
        let chosen = run(&record, &owners, "b", &[]);
        assert_eq!(chosen.roots, [false, true, true]);
        assert_eq!(chosen.parts, [false, true, true, false, true]);
        assert_eq!(chosen.lent, [false, true, true]);
        assert_eq!(chosen.files, [true]);
        assert_eq!(
            chosen.blocked,
            [(
                id("client_a"),
                Witness {
                    path: path(&["client_a", "cb_a"]),
                    blocker: Blocker::Owner {
                        expected: digest("cb_a"),
                        actual: digest("cb_a changed"),
                    },
                },
            )]
        );
    }

    #[test]
    fn an_entered_member_never_comes_from_the_record() {
        let record = record();
        let chosen = run(&record, &ADMITTED, "b", &[id("client_b")]);
        assert_eq!(chosen.roots, [true, false, true]);
        assert_eq!(chosen.parts, [true, false, true, true, true]);
        assert_eq!(chosen.lent, [true, false, true]);
        assert_eq!(
            chosen.blocked,
            [(
                id("client_b"),
                Witness {
                    path: path(&["client_b"]),
                    blocker: Blocker::Entered,
                },
            )]
        );
    }

    #[test]
    fn an_entered_member_drops_only_the_parts_linking_its_definition() {
        let mut record = record();
        // `client_b`'s part calls `ctl`'s by name; `client_a`'s inlined it.
        record.parts[1].edges.push(Edge::Imported(4));
        let chosen = run(&record, &ADMITTED, "b", &[id("ctl")]);
        assert_eq!(chosen.roots, [true, false, true]);
        assert_eq!(chosen.parts, [true, false, true, true, false]);
        assert_eq!(chosen.lent, [false, false, true]);
        assert_eq!(
            chosen.blocked,
            [(
                id("client_b"),
                Witness {
                    path: vec![
                        id("client_b").definition.to_string(),
                        format!("part:{}", id("client_b").symbol()),
                        format!("part:{}", id("ctl").symbol()),
                        id("ctl").definition.to_string(),
                    ],
                    blocker: Blocker::Entered,
                },
            )]
        );
    }

    #[test]
    fn a_changed_site_blocks_its_consumers_and_drops_its_points() {
        let record = record();
        let chosen = run(&record, &ADMITTED, "b edited", &[]);
        assert_eq!(chosen.roots, [true, false, true]);
        assert_eq!(chosen.parts, [true, false, true, true, true]);
        assert_eq!(chosen.files, [false]);
        assert_eq!(
            chosen.blocked,
            [(
                id("client_b"),
                Witness {
                    path: path(&["client_b", "cb_b"]),
                    blocker: Blocker::Site {
                        file: "b.hirsel".into(),
                        expected: digest("b"),
                        actual: digest("b edited"),
                    },
                },
            )]
        );
    }

    #[test]
    fn a_changed_shared_control_member_blocks_both_clients() {
        let record = record();
        let mut owners = ADMITTED;
        owners[4].1 = "ctl changed";
        let chosen = run(&record, &owners, "b", &[]);
        assert_eq!(chosen.roots, [false, false, true]);
        assert_eq!(chosen.parts, [false, false, true, false, false]);
        assert_eq!(chosen.lent, [false, false, true]);
        let blocked: Vec<_> = chosen
            .blocked
            .iter()
            .map(|(id, w)| (id.clone(), w.path.len()))
            .collect();
        assert_eq!(blocked, [(id("client_a"), 2), (id("client_b"), 2)]);
    }
}

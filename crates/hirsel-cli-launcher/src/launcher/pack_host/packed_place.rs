//! The launcher's serving and Describe client of `libexec/hirsel/hirsel-packed-place`
//! (compiler/hirsel-packed-place/cli.hirsel), framed with the std codec types
//! of `crate::toolchain::packed_place`.
use crate::toolchain::packed_place::{Hash32, Limits, encode_closure_bundle};
use hirsel_client::codec::{CodecError, decode, encode};
use hirsel_code_admission::code_store::CodeStore;
use hirsel_code_admission::listing::listed_objects;
use hirsel_code_admission::stored::open_object;
use hirsel_code_admission::{AdmissionError, AdmissionLimits, ObjectKind};
use hirsel_core_ids::ContentHash;
use hirsel_core_ids::launch::{GRANT_NAMES, GrantKind};
use hirsel_core_net::{
    CredGrant, EnvPatterns, GrantRule, LaunchBinding, LaunchParameter, LaunchPlan, MaskedGrant,
    NetGrant, SecretGrant,
};
use std::io::Read;
use std::path::Path;

/// The recipe at `root` and every object its closure lists, framed as the
/// publication bundle the tool admits.
pub(in crate::launcher) fn recipe_frame(
    store: &CodeStore,
    root: ContentHash,
    limits: &AdmissionLimits,
) -> Result<Vec<u8>, AdmissionError> {
    let budget = hirsel_code_admission::limits::budget(limits, None);
    let held = budget.debit();
    let read = |kind, hash, len: u64| -> Result<Vec<u8>, AdmissionError> {
        let mut bytes = Vec::new();
        open_object(store, kind, hash)?
            .take(len)
            .read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    let recipe = read(ObjectKind::Recipe, root, limits.recipe_bytes as u64 + 1)?;
    let decoded =
        hirsel_code_admission::publication::decode_bundle_recipe(root, &recipe, limits, &held)?;
    let mut members = vec![(ObjectKind::Recipe, root, recipe)];
    for (key, entry) in listed_objects(root, &decoded, limits, &held)? {
        let bytes = read(key.kind, key.hash, entry.len)?;
        if bytes.len() as u64 != entry.len {
            return Err(AdmissionError::Hash(key.hash));
        }
        members.push((key.kind, key.hash, bytes));
    }
    Ok(encode_closure_bundle(root, members)?)
}

hirsel_client::wire! {
    struct Installed {
        target: String,
        pin: String,
        record: Vec<u8>,
    }
}

hirsel_client::wire! {
    struct Check {
        kind: u32,
        name: String,
        values: Vec<String>,
    }
}

hirsel_client::wire! {
    struct Verdict {
        check: Check,
        refusal: Option<String>,
    }
}

hirsel_client::wire! {
    struct ServingRequest {
        frame: Vec<u8>,
        root: Hash32,
        limits: Limits,
        packed: bool,
        installed: Vec<Installed>,
        verdicts: Vec<Verdict>,
    }
}

hirsel_client::wire! {
    enum Stop {
        0 => Needs(records: Vec<(String, String)>, checks: Vec<Check>),
        1 => Refused(why: String),
    }
}

hirsel_client::wire! {
    struct Parameter {
        index: u64,
        name: String,
        kind: u32,
        granted: bool,
        values: Vec<String>,
    }
}

hirsel_client::wire! {
    enum Executor {
        0 => Packed,
        1 => Dedicated(why: String),
    }
}

hirsel_client::wire! {
    struct WirePlan {
        parameters: Vec<Parameter>,
        net_rules: Vec<String>,
        unix_roots: Vec<(String, String)>,
        env_patterns: Option<String>,
        root_limit: u64,
        place_allowance: Option<u64>,
        accepts_place_links: bool,
        target: String,
        executor: Executor,
    }
}

hirsel_client::wire! {
    enum ServingReply {
        0 => Plan(plan: WirePlan),
        1 => Unplanned(stop: Stop),
    }
}

hirsel_client::wire! {
    struct DescribeRequest {
        release: ServingRequest,
        image: Vec<u8>,
        digest: Hash32,
        n_place: u64,
    }
}

hirsel_client::wire! {
    struct Evaluated {
        status: u8,
        stdout: Vec<u8>,
        stderr: Vec<u8>,
    }
}

hirsel_client::wire! {
    enum DescribeReply {
        0 => Described(evaluated: Evaluated),
        1 => Undescribed(stop: Stop),
    }
}

fn grant_kind(tag: u32) -> Option<GrantKind> {
    u8::try_from(tag).ok().and_then(GrantKind::from_tag)
}

impl Check {
    /// The host's verdict on the structured policy text of a Net, Secret, Cred
    /// or Exec binding: None admits it, Some names the refusal. These are the
    /// parsers a launch opens the grant with.
    fn verdict(&self) -> Option<String> {
        let invalid = || {
            let kind = GRANT_NAMES
                .get(self.kind as usize)
                .copied()
                .unwrap_or("unknown");
            Some(format!("invalid {kind} binding for {}", self.name))
        };
        match (grant_kind(self.kind), self.values.as_slice()) {
            (Some(GrantKind::Net), rows) => NetGrant::parse(rows).err(),
            (Some(GrantKind::Secret), [source, policy]) => {
                SecretGrant::new(&self.name, source, policy).map_or_else(invalid, |_| None)
            }
            (Some(GrantKind::Cred), [source, policy]) => CredGrant::new(&self.name, source, policy)
                .err()
                .map(str::to_owned),
            (Some(GrantKind::Exec), [file, names @ ..]) if !names.is_empty() => {
                hirsel_core_net::exec::Request::parse(&format!("{file} {}", names.join(",")))
                    .err()
                    .map(str::to_owned)
            }
            _ => invalid(),
        }
    }
}

/// The serving request of one release. Each exchange grows its installed
/// records and verdicts until the tool needs no more.
pub(in crate::launcher) struct Serving<'a> {
    request: ServingRequest,
    /// The toolchain root whose prepared host libraries the recipe may name.
    installation: Option<&'a Path>,
}

impl<'a> Serving<'a> {
    pub(in crate::launcher) fn new(
        frame: Vec<u8>,
        root: ContentHash,
        limits: &AdmissionLimits,
        packed: bool,
        installation: Option<&'a Path>,
    ) -> Self {
        Self {
            request: ServingRequest {
                frame,
                root: root.into(),
                limits: limits.into(),
                packed,
                installed: Vec::new(),
                verdicts: Vec::new(),
            },
            installation,
        }
    }

    /// Answer a `Needs`: read each named prepared record and give each check
    /// the host's verdict. A Needs that adds nothing ends the exchange.
    fn answer(&mut self, records: Vec<(String, String)>, checks: Vec<Check>) -> Result<(), String> {
        let request = &mut self.request;
        let before = (request.installed.len(), request.verdicts.len());
        for (target, pin) in records {
            if request
                .installed
                .iter()
                .any(|i| i.target == target && i.pin == pin)
            {
                continue;
            }
            let root = self
                .installation
                .ok_or("the recipe names prepared libraries and no toolchain holds them")?;
            let digest = hirsel_code_admission::parse_root(&pin).map_err(|e| e.to_string())?;
            let path = hirsel_code_admission::prepared::path(root, digest);
            let record = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            request.installed.push(Installed {
                target,
                pin,
                record,
            });
        }
        for check in checks {
            if request.verdicts.iter().any(|v| v.check == check) {
                continue;
            }
            let refusal = check.verdict();
            request.verdicts.push(Verdict { check, refusal });
        }
        if before == (request.installed.len(), request.verdicts.len()) {
            return Err("hirsel-packed-place asked again for what it was given".into());
        }
        Ok(())
    }

    /// Each round sends `verb` (with `args`) the bytes `request` frames and
    /// either returns the answer or answers the tool's Needs.
    fn exchange<R: hirsel_client::codec::Wire, T>(
        &mut self,
        verb: &'static str,
        args: &[&str],
        request: impl Fn(&ServingRequest) -> Result<Vec<u8>, CodecError>,
        answer: impl Fn(R) -> Result<T, Stop>,
    ) -> Result<T, String> {
        loop {
            let input = request(&self.request).map_err(|e| format!("{verb} request: {e}"))?;
            let reply = decode(&crate::packed_place_with(verb, args, input)?)
                .map_err(|e| format!("{verb} reply: {e}"))?;
            match answer(reply) {
                Ok(answer) => return Ok(answer),
                Err(Stop::Refused(why)) => return Err(why),
                Err(Stop::Needs(records, checks)) => self.answer(records, checks)?,
            }
        }
    }

    /// The launch plan of the release (`admit-serving`) and whether it serves
    /// packed.
    pub(in crate::launcher) fn admit(&mut self) -> Result<Admitted, String> {
        let plan = self.exchange("admit-serving", &[], encode, |reply| match reply {
            ServingReply::Plan(plan) => Ok(plan),
            ServingReply::Unplanned(stop) => Err(stop),
        })?;
        Admitted::new(plan).ok_or_else(|| "admit-serving: the launch plan does not parse".into())
    }

    /// The Describe output of the packed release run from its installed
    /// assembly `image` (`describe-packed`), or its Preview of `preview`
    /// (`describe-packed --preview`).
    pub(in crate::launcher) fn describe(
        &mut self,
        image: &[u8],
        digest: ContentHash,
        n_place: u64,
        preview: Option<&[u8]>,
    ) -> Result<Evaluated, String> {
        let args: &[&str] = if preview.is_some() {
            &["--preview"]
        } else {
            &[]
        };
        self.exchange(
            "describe-packed",
            args,
            |release| {
                let mut input = encode(&DescribeRequest {
                    release: release.clone(),
                    image: image.to_vec(),
                    digest: digest.into(),
                    n_place,
                })?;
                if let Some(preview) = preview {
                    input.extend(encode(&preview.to_vec())?);
                }
                Ok(input)
            },
            |reply| match reply {
                DescribeReply::Described(evaluated) => Ok(evaluated),
                DescribeReply::Undescribed(stop) => Err(stop),
            },
        )
    }
}

/// An admitted release's launch plan and its serving executor.
#[derive(Debug)]
pub(in crate::launcher) struct Admitted {
    pub plan: LaunchPlan,
    /// None serves packed; Some names why the release needs its own process.
    pub dedicated: Option<String>,
}

impl Admitted {
    fn new(plan: WirePlan) -> Option<Self> {
        let parameters = plan
            .parameters
            .into_iter()
            .map(|p| {
                let binding = binding(grant_kind(p.kind)?, p.granted, &p.name, &p.values)?;
                Some(LaunchParameter {
                    index: p.index,
                    name: p.name,
                    binding,
                })
            })
            .collect::<Option<_>>()?;
        let net_rules = plan
            .net_rules
            .iter()
            .map(|row| GrantRule::parse(row).ok())
            .collect::<Option<_>>()?;
        let env_patterns = match plan.env_patterns {
            Some(text) => Some(EnvPatterns::parse(&text)?),
            None => None,
        };
        Some(Self {
            plan: LaunchPlan {
                parameters,
                net_rules,
                unix_roots: plan.unix_roots.into_iter().collect(),
                env_patterns,
                root_limit: plan.root_limit,
                place_allowance: plan.place_allowance,
                accepts_place_links: plan.accepts_place_links,
                target: plan.target,
            },
            dedicated: match plan.executor {
                Executor::Packed => None,
                Executor::Dedicated(why) => Some(why),
            },
        })
    }
}

/// The launch binding of a parameter from the recipe values the plan carries
/// for it, as the launch reads them.
fn binding(kind: GrantKind, granted: bool, name: &str, values: &[String]) -> Option<LaunchBinding> {
    let first = || values.first().cloned();
    Some(match kind {
        GrantKind::Dir => LaunchBinding::Dir(first()),
        GrantKind::Loader => LaunchBinding::Loader(first()),
        GrantKind::Hub => LaunchBinding::Hub(first()),
        GrantKind::Secret => LaunchBinding::Secret(match values {
            [source, policy] => Some(SecretGrant::new(name, source, policy)?),
            [] => None,
            _ => return None,
        }),
        GrantKind::Cred => LaunchBinding::Cred(match values {
            [source, policy] => Some(CredGrant::new(name, source, policy).ok()?),
            [] => None,
            _ => return None,
        }),
        GrantKind::ChildCall => LaunchBinding::ChildCall(match values {
            [class, entry] => Some((class.clone(), entry.clone())),
            [] => None,
            _ => return None,
        }),
        GrantKind::Places => match values {
            [target] => LaunchBinding::DelegatedPlaces(target.clone()),
            [] => LaunchBinding::Places,
            _ => return None,
        },
        GrantKind::Cores => LaunchBinding::Cores(match values {
            [count] => Some(count.parse().ok()?),
            [] => None,
            _ => return None,
        }),
        GrantKind::Args => LaunchBinding::Args,
        GrantKind::Foreign => LaunchBinding::Foreign,
        GrantKind::Exec => LaunchBinding::Exec,
        GrantKind::Seed => LaunchBinding::Seed,
        GrantKind::TelemetrySource => LaunchBinding::TelemetrySource,
        masked => LaunchBinding::Masked {
            kind: MaskedGrant::from_kind(masked)?,
            granted,
        },
    })
}

use super::{AdmissionError, Limit, LimitContext, ObjectKind};
use hirsel_core_ids::{CompilerIdentity, ContentHash, PackageId};
use hirsel_core_ir::{
    decode::{Debit, DecodeBudget, DecodeLimits},
    normal::MemberAbi,
    release_recipe::{BodyRef, Recipe},
};
use hirsel_pkg::installed::registration::Registration;
use std::{
    io::Read,
    path::{Path, PathBuf},
};

mod record;
pub use record::{Bound, Constant, Debits, Edge, GroupRow, Member, MemberRow, Supplier, encode};

pub const VERSION: u32 = 9;

pub fn digest(compiler: ContentHash, target: &str, bytes: &[u8]) -> ContentHash {
    ContentHash::of_parts(
        "hirsel.prepared-library.v9",
        [compiler.0.as_slice(), target.as_bytes(), bytes],
    )
}

pub struct PreparedIndex {
    pub(crate) digest: ContentHash,
    layout: record::Layout,
    len: usize,
}

impl PreparedIndex {
    fn at(&self, pair: &BodyRef) -> Option<usize> {
        let layout = &self.layout;
        let at = layout.bodies.binary_search(&pair.body.hash).ok()?;
        let row = layout.refs[at];
        (layout.annexes[row.annex as usize] == pair.annex.hash
            && row.body_len == pair.body.len
            && row.annex_len == pair.annex.len)
            .then_some(at)
    }

    /// The installed record of exactly this body and annex pair.
    pub fn member(&self, pair: &BodyRef) -> Option<&Member> {
        self.at(pair).map(|at| &self.layout.members[at])
    }

    pub fn image(&self) -> ContentHash {
        self.layout.image
    }

    pub fn projected(&self, group: ContentHash) -> Option<impl Iterator<Item = ContentHash> + '_> {
        let at = self.layout.groups.binary_search(&group).ok()?;
        Some(
            self.layout.projections[at]
                .iter()
                .map(|&n| self.layout.groups[n as usize]),
        )
    }

    /// The body hashes of `pairs` this library installs with the same annex
    /// and lengths.
    pub fn covered_pairs<'a>(
        &'a self,
        pairs: impl Iterator<Item = &'a BodyRef> + 'a,
    ) -> impl Iterator<Item = ContentHash> + 'a {
        pairs.filter_map(|pair| self.at(pair).map(|_| pair.body.hash))
    }

    pub fn group_hashes(&self) -> impl Iterator<Item = ContentHash> + '_ {
        self.layout.groups.iter().copied()
    }

    pub fn covers_pair(&self, pair: &BodyRef) -> bool {
        self.at(pair).is_some()
    }

    pub fn index_len(&self) -> usize {
        self.len
    }

    pub fn contains(&self, kind: ObjectKind, hash: ContentHash) -> bool {
        let rows = match kind {
            ObjectKind::Group => &self.layout.groups,
            ObjectKind::Body => &self.layout.bodies,
            ObjectKind::Annex => &self.layout.annexes,
            _ => return false,
        };
        rows.binary_search(&hash).is_ok()
    }

    /// Whether the library was prepared with `package` supplied by the
    /// toolchain, or `None` when its image did not hold the package.
    pub fn supplied(&self, package: &PackageId) -> Option<bool> {
        let suppliers = &self.layout.suppliers;
        let at = suppliers
            .binary_search_by(|row| row.package.cmp(package))
            .ok()?;
        Some(suppliers[at].toolchain)
    }

    /// Refuse a recipe that claims toolchain authority for a package this
    /// library was prepared without.
    pub fn refuse_elevation(&self, toolchain: &[PackageId]) -> Result<(), AdmissionError> {
        if toolchain
            .iter()
            .any(|package| self.supplied(package) == Some(false))
        {
            return Err(AdmissionError::Binding("prepared library supplier"));
        }
        Ok(())
    }

    /// One key per installed member over all of its validated evidence.
    pub fn member_keys(&self) -> impl Iterator<Item = (ContentHash, ContentHash)> + '_ {
        let layout = &self.layout;
        layout.bodies.iter().enumerate().map(move |(at, &body)| {
            let row = layout.refs[at];
            let supplier = layout.suppliers.get(row.supplier as usize);
            let supplier =
                hirsel_core_ids::encoding::encode_fixed(&supplier).expect("supplier row encodes");
            let member = hirsel_core_ids::encoding::encode_fixed(&layout.members[at])
                .expect("member row encodes");
            let key = ContentHash::of_parts(
                "hirsel.prepared-member.v9",
                [
                    body.0.as_slice(),
                    &layout.annexes[row.annex as usize].0,
                    &row.body_len.to_le_bytes(),
                    &row.annex_len.to_le_bytes(),
                    &supplier,
                    &member,
                ],
            );
            (body, key)
        })
    }
}

/// An installed member as one admission replays it.
pub struct InstalledMember<'a> {
    pub abi: MemberAbi,
    pub member: &'a Member,
}

#[derive(Clone, Copy)]
pub struct PreparedEvidence<'a>(pub &'a [PreparedIndex]);

impl<'a> PreparedEvidence<'a> {
    pub(crate) fn contains(self, kind: ObjectKind, hash: ContentHash) -> bool {
        self.0.iter().any(|library| library.contains(kind, hash))
    }

    pub fn member(self, pair: &BodyRef) -> Option<&'a Member> {
        self.0
            .iter()
            .find_map(|library| library.member(pair))
            .filter(|member| !member.has_entry_params)
    }

    pub(crate) fn projected(
        self,
        group: ContentHash,
    ) -> Option<impl Iterator<Item = ContentHash> + 'a> {
        self.0.iter().find_map(|library| library.projected(group))
    }

    /// Charge the member's recorded decode debits and decode its ABI. A
    /// budget too shallow for the recorded depth leaves the pair uncovered.
    pub fn installed(
        self,
        pair: &BodyRef,
        budget: &Debit<'_>,
    ) -> Result<Option<InstalledMember<'a>>, AdmissionError> {
        let Some(member) = self.member(pair) else {
            return Ok(None);
        };
        let debits = member.debits;
        if budget.limit_depth() < debits.depth as usize {
            return Ok(None);
        }
        let debit = |n: u64| {
            usize::try_from(n).map_err(|_| AdmissionError::Binding("prepared library layout"))
        };
        budget.charge_members(debit(debits.members)?)?;
        budget.charge_slots(debit(debits.slots)?)?;
        budget.charge_bytes(debit(debits.bytes)?)?;
        let local = DecodeBudget::new(DecodeLimits {
            bytes: debit(debits.bytes)?,
            members: usize::MAX,
            slots: usize::MAX,
            depth: debits.depth as usize,
            deadline: None,
        });
        let abi = MemberAbi::decode(&member.abi, &local.debit())
            .map_err(|_| AdmissionError::Binding("prepared library layout"))?;
        Ok(Some(InstalledMember { abi, member }))
    }
}

impl PreparedIndex {
    pub fn read(
        path: &Path,
        compiler: ContentHash,
        target: &str,
        expected: ContentHash,
        image: ContentHash,
        budget: &Debit<'_>,
    ) -> Result<Self, AdmissionError> {
        let mut file = std::fs::File::open(path)?;
        let raw_len = file.metadata()?.len();
        let len = usize::try_from(raw_len).map_err(|_| {
            AdmissionError::limit_with(
                Limit::DecodeBytes,
                LimitContext {
                    hash: Some(expected),
                    used: Some(raw_len),
                    limit: Some(budget.limit_bytes() as u64),
                    ..Default::default()
                },
            )
        })?;
        let mut bytes = Vec::new();
        budget.reserve(&mut bytes, len)?;
        bytes.resize(len, 0);
        file.read_exact(&mut bytes)?;
        if file.read(&mut [0])? != 0 || digest(compiler, target, &bytes) != expected {
            return Err(AdmissionError::Binding("prepared library digest"));
        }
        let layout = record::decode(&bytes, budget)?;
        if layout.image != image || layout.compiler != compiler || layout.target != target {
            return Err(AdmissionError::Binding("prepared library layout"));
        }
        Ok(PreparedIndex {
            digest: expected,
            layout,
            len,
        })
    }
}

/// Refuse a recipe naming a library none of whose pairs it uses.
pub fn check_used(
    recipe: &Recipe,
    libraries: &[PreparedIndex],
    budget: &Debit<'_>,
) -> Result<(), AdmissionError> {
    let mut used = vec![false; libraries.len()];
    for body in &recipe.bodies {
        budget.check()?;
        for (library, flag) in libraries.iter().zip(&mut used) {
            if !*flag && library.covers_pair(body) {
                *flag = true;
            }
        }
        if used.iter().all(|&flag| flag) {
            return Ok(());
        }
    }
    Err(AdmissionError::Binding("unused prepared library"))
}

pub fn path(root: &Path, digest: ContentHash) -> PathBuf {
    hirsel_pkg::installed::prepared_directory(root).join(digest.to_string())
}

pub fn load_index(
    root: &Path,
    registration: &Registration,
    compiler: CompilerIdentity,
    target: &str,
    expected: ContentHash,
    budget: &Debit<'_>,
) -> Result<PreparedIndex, AdmissionError> {
    let selection = registration
        .prepared
        .get(target)
        .into_iter()
        .flatten()
        .find(|selection| selection.record == expected)
        .ok_or(AdmissionError::Binding("prepared library digest"))?;
    PreparedIndex::read(
        &path(root, expected),
        compiler.0,
        target,
        expected,
        selection.image,
        budget,
    )
}

/// Load the libraries a recipe names from `root` and check that the recipe
/// uses each and claims no authority beyond what each was prepared with.
pub fn resolve_in(
    root: &Path,
    registration: &Registration,
    compiler: CompilerIdentity,
    recipe: &Recipe,
    budget: &Debit<'_>,
) -> Result<Vec<PreparedIndex>, AdmissionError> {
    let mut libraries = Vec::new();
    budget.reserve(&mut libraries, recipe.prepared.len())?;
    for &digest in &recipe.prepared {
        let library = load_index(
            root,
            registration,
            compiler,
            &recipe.launch.target,
            digest,
            budget,
        )?;
        library.refuse_elevation(&recipe.toolchain)?;
        libraries.push(library);
    }
    Ok(libraries)
}

pub fn resolve_publication(
    compiler: CompilerIdentity,
    recipe: &Recipe,
    budget: &Debit<'_>,
) -> Result<Vec<PreparedIndex>, AdmissionError> {
    if recipe.prepared.is_empty() {
        return Ok(Vec::new());
    }
    let (root, registration) = Registration::discover(&hirsel_host_tools::compiler_executable()?)?
        .ok_or(AdmissionError::Binding("prepared library digest"))?;
    resolve_in(&root, &registration, compiler, recipe, budget)
}

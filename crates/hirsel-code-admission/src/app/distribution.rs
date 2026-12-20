//! The canonical App release records a distribution signs, reviews and reopens.
use hirsel_core_ids::hirsel_version::Core;
use hirsel_pkg::{
    origin::Origin,
    package_manifest::name::{self, Version},
};
use std::collections::{BTreeMap, BTreeSet};

pub mod permissions;
pub mod publication;
mod wire;
pub use permissions::{PermissionKind, PermissionOffer, PermissionRecovery};
pub use publication::{Publication, PublicationCeiling};
pub use wire::{Input, Output};

pub type Hash = [u8; 32];
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AppRoot(pub Hash);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeclarationDigest(pub Hash);

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Requirements {
    pub language: Core,
    pub compiler: Core,
    pub std: Hash,
    pub packages: BTreeMap<String, Hash>,
    pub protocols: BTreeSet<String>,
}

impl Requirements {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Output::default();
        out.text(&self.language.to_string());
        out.text(&self.compiler.to_string());
        out.fixed(&self.std);
        out.sorted(self.packages.iter().map(|(key, value)| {
            let mut row = Output::default();
            row.text(key);
            row.fixed(value);
            row.0
        }));
        out.sorted(self.protocols.iter().map(|p| Output::string(p)));
        out.0
    }

    pub fn read(input: &mut Input<'_>) -> Result<Self> {
        let language = Core::parse(input.text()?).ok_or("invalid language minimum")?;
        let compiler = Core::parse(input.text()?).ok_or("invalid compiler minimum")?;
        let std = input.array()?;
        let mut packages = BTreeMap::new();
        for _ in 0..input.count(4096)? {
            let name = input.text()?;
            if name.is_empty() || packages.insert(name.into(), input.array()?).is_some() {
                return Err("invalid toolchain requirement".into());
            }
        }
        let mut protocols = BTreeSet::new();
        for _ in 0..input.count(4096)? {
            let name = input.text()?;
            if name.is_empty() || !protocols.insert(name.into()) {
                return Err("invalid protocol requirement".into());
            }
        }
        Ok(Self {
            language,
            compiler,
            std,
            packages,
            protocols,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lineage {
    pub origin: Origin,
    pub scope: String,
    pub genesis: Hash,
}

impl Lineage {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Output::default();
        out.text(&self.origin.to_string());
        out.text(&self.scope);
        out.fixed(&self.genesis);
        out.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseStatement {
    pub lineage: Lineage,
    pub scoped_name: String,
    pub version: String,
    pub root: AppRoot,
    pub declarations: DeclarationDigest,
    pub requirements: Requirements,
}

pub fn precedence(text: &str) -> Result<Version> {
    let (version, build) = text
        .split_once('+')
        .map_or((text, None), |(v, b)| (v, Some(b)));
    if text.len() > 255
        || build.is_some_and(|b| {
            b.split('.').any(|p| {
                !(1..=64).contains(&p.len())
                    || !p.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            })
        })
    {
        return Err("invalid App build metadata".into());
    }
    Version::parse(version).ok_or_else(|| "invalid App SemVer".into())
}

impl ReleaseStatement {
    pub fn encode(&self) -> Result<Vec<u8>> {
        precedence(&self.version)?;
        if !name::scoped(&self.scoped_name)
            || self.scoped_name.rsplit_once('/').map(|x| x.0) != Some(&self.lineage.scope)
        {
            return Err("App name outside publisher scope".into());
        }
        let mut out = Output::default();
        out.number(1);
        out.fixed(&self.lineage.encode());
        out.text(&self.scoped_name);
        out.text(&self.version);
        out.fixed(&self.root.0);
        out.fixed(&self.declarations.0);
        out.fixed(&self.requirements.encode());
        Ok(out.0)
    }
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut input = Input(bytes);
        input.version()?;
        let lineage = Lineage {
            origin: Origin::parse(input.text()?)?,
            scope: input.text()?.into(),
            genesis: input.array()?,
        };
        let result = Self {
            lineage,
            scoped_name: input.text()?.into(),
            version: input.text()?.into(),
            root: AppRoot(input.array()?),
            declarations: DeclarationDigest(input.array()?),
            requirements: Requirements::read(&mut input)?,
        };
        if result.encode()? != bytes {
            return Err("noncanonical App release".into());
        }
        Ok(result)
    }
}

mod sites;
pub use sites::SiteSlot;

use super::*;
use hirsel_compiler::workspace::Reader;
use hirsel_pkg::package_content::{Content, Library};
use hirsel_pkg::package_manifest::capability_mask;
use hirsel_pkg::package_store::Libraries;
use hirsel_pkg_registry::registry_route::Routes;

fn invalid() -> Refusal {
    Refusal::Rejected("invalid dependency request".into())
}

struct Input<'a> {
    fields: Reader<'a>,
    raw: u64,
}

impl<'a> Input<'a> {
    fn bytes(&mut self) -> Result<&'a [u8], Refusal> {
        let bytes = self.fields.component().map_err(|_| invalid())?;
        if bytes.len() as u64 > self.raw {
            return Err(Refusal::Limit(Limit::Input));
        }
        Ok(bytes)
    }

    fn text(&mut self) -> Result<&'a str, Refusal> {
        std::str::from_utf8(self.bytes()?).map_err(|_| invalid())
    }

    fn path(&mut self) -> Result<&'a str, Refusal> {
        let path = self.text()?;
        Self::validate_path(path)
    }

    fn validate_path(path: &str) -> Result<&str, Refusal> {
        if path.contains(['\0', '\\']) || path.split('/').any(|p| matches!(p, "" | "." | "..")) {
            return Err(Refusal::Rejected(format!("invalid logical path {path:?}")));
        }
        Ok(path)
    }

    fn root(&mut self) -> Result<Root, Refusal> {
        hirsel_core_ids::hex::decode_lower_32(self.text()?)
            .map(Root)
            .ok_or_else(invalid)
    }
}

pub(super) fn read(bytes: &[u8], raw: u64, packages: u64) -> Result<Request, Refusal> {
    let mut input = Input {
        fields: Reader(bytes),
        raw,
    };
    let member = input.text()?;
    let member = if member == "." {
        PathBuf::new()
    } else {
        PathBuf::from(Input::validate_path(member)?)
    };
    let mut files = Files::new();
    let mut manifests = 0u64;
    for _ in 0..input.fields.word()? {
        let path = PathBuf::from(input.path()?);
        manifests += u64::from(path.ends_with(MANIFEST));
        if files.insert(path, input.bytes()?.into()).is_some() {
            return Err(Refusal::Rejected("duplicate workspace path".into()));
        }
    }
    let count = input.fields.word()?;
    if count.saturating_add(manifests) > packages {
        return Err(Refusal::Limit(Limit::Input));
    }
    let mut libraries = Libraries::new();
    for _ in 0..count {
        let root = input.root()?;
        let bytes = input.bytes()?;
        if Root::of(bytes) != root {
            return Err(Refusal::Rejected(format!("content does not match {root}")));
        }
        let encoded = bytes.to_vec().into();
        let content = Content::decode_as(&encoded, false).map_err(Refusal::Rejected)?;
        if libraries
            .insert(root, Library { content, encoded })
            .is_some()
        {
            return Err(Refusal::Rejected(format!("duplicate pin {root}")));
        }
    }
    let mut edits = Vec::new();
    let mut seen = BTreeSet::new();
    for _ in 0..input.fields.word()? {
        let tag = input.fields.byte()?;
        let alias = input.text()?.to_owned();
        if tag > 3 || !name::alias(&alias) || !seen.insert(alias.clone()) {
            return Err(Refusal::Rejected(format!(
                "invalid or repeated dependency edit {alias:?}"
            )));
        }
        let root = input.root()?;
        let binding = if tag < 2 {
            let origin = input.text()?;
            let locator = if origin.is_empty() {
                None
            } else {
                Some(SourceLocation::Registry(
                    hirsel_pkg::origin::Origin::parse(origin).map_err(Refusal::Rejected)?,
                ))
            };
            let mut allow = Vec::new();
            for _ in 0..input.fields.word()? {
                let kind = input.text()?;
                if kind.contains(',') {
                    return Err(invalid());
                }
                allow.push(kind);
            }
            let mask = if allow.is_empty() {
                0
            } else {
                capability_mask(&allow.join(",")).map_err(Refusal::Rejected)?
            };
            Some((locator, mask))
        } else {
            None
        };
        edits.push(Edit {
            alias,
            root,
            binding,
            table: if tag & 1 != 0 {
                edit::Table::Tests
            } else {
                edit::Table::Package
            },
        });
    }
    let mut proofs = BTreeMap::new();
    let (config, now) = match input.fields.byte()? {
        0 => (None, 0),
        1 => {
            let config = hirsel_config_schema::user_config::decode(input.bytes()?)
                .map_err(Refusal::Rejected)?;
            if !config.git_auth.is_empty() {
                return Err(Refusal::Rejected(
                    "registry policy cannot include credentials".into(),
                ));
            }
            let now = input.fields.word()?;
            for _ in 0..input.fields.word()? {
                let name = input.text()?.to_owned();
                let mut objects = BTreeMap::new();
                for _ in 0..input.fields.word()? {
                    if objects
                        .insert(input.path()?.to_owned(), input.bytes()?.to_vec())
                        .is_some()
                    {
                        return Err(Refusal::Rejected("duplicate registry object".into()));
                    }
                }
                if proofs.insert(name, objects).is_some() {
                    return Err(Refusal::Rejected("duplicate registry proof".into()));
                }
            }
            (Some(config), now)
        }
        _ => return Err(invalid()),
    };
    input.fields.finish()?;
    let routes = Routes::from_supplied(config).map_err(Refusal::Rejected)?;
    let store = PackageSources::from_content(libraries, routes);
    let registry =
        Registry::from_proofs(&store, now, proofs).map_err(|e| Refusal::Rejected(e.to_string()))?;
    Ok(Request {
        member,
        files,
        registry,
        edits,
        packages: packages.saturating_sub(count) as usize,
    })
}

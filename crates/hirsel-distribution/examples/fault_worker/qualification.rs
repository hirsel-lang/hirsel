use hirsel_distribution::{
    Code, ENVELOPE_LIMIT, Failure, Hooks, ReleaseSource, Result,
    launcher::{Authority, Mirror, Provenance, run_at, run_with},
    selection::Release,
};
use std::{
    ffi::OsString,
    io::Read,
    path::{Path, PathBuf},
};

struct Attestations(PathBuf);

impl Provenance for Attestations {
    fn verify(&self, _archive: &Path, release: &Release, _token: Option<&str>) -> Result<()> {
        #[derive(serde::Deserialize)]
        struct Statement {
            sha256: hirsel_distribution::Digest,
            commit: String,
        }
        let name = release.tag.asset(&release.host);
        let accepted = std::fs::read(self.0.join(format!("{name}.attestation.json")))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Statement>(&bytes).ok())
            .is_some_and(|s| s.sha256 == release.archive && s.commit == release.commit);
        if accepted {
            return Ok(());
        }
        Err(Failure {
            field: Some("verify".into()),
            ..Failure::new(
                Code::IntegrityFailure,
                format!("{name} has no accepted build attestation"),
            )
        })
    }
}

pub(super) struct Fixture {
    root: PathBuf,
    grants: PathBuf,
    catalog: PathBuf,
    assets: PathBuf,
    argv: Vec<OsString>,
}

impl Fixture {
    pub(super) fn explicit(args: &[OsString]) -> Result<Self> {
        let [root, grants, catalog, assets, separator, argv @ ..] = args else {
            return Err(Failure::input(
                "qualification",
                "expected ROOT GRANTS CATALOG ASSETS -- ARGV",
            ));
        };
        if separator != "--" {
            return Err(Failure::input("qualification", "missing --"));
        }
        Ok(Self {
            root: root.into(),
            grants: grants.into(),
            catalog: catalog.into(),
            assets: assets.into(),
            argv: argv.to_vec(),
        })
    }

    pub(super) fn run(&self, hooks: &dyn Hooks) -> Result<i32> {
        let read = |path: &Path, limit: usize| {
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .and_then(|file| file.take(limit as u64 + 1).read_to_end(&mut bytes))
                .map_err(|e| Failure::input("qualification", e.to_string()))?;
            if bytes.len() > limit {
                return Err(Failure::input(
                    "qualification",
                    "oversize qualification input",
                ));
            }
            Ok(bytes)
        };
        let root = read(&self.root, 32)?
            .try_into()
            .map_err(|_| Failure::input("qualification", "root must be 32 bytes"))?;
        let grants = read(&self.grants, ENVELOPE_LIMIT)?;
        let catalog = Mirror::new(&self.catalog)?;
        let published = self.argv.first().is_some_and(|flag| flag == "--published");
        let args = &self.argv[usize::from(published)..];
        let assets = if published {
            ReleaseSource::published()
        } else {
            ReleaseSource::pinned_directory(&self.assets)?
        };
        let provenance = Attestations(self.assets.clone());
        let authority = Authority {
            root: &root,
            grants: &grants,
            catalog: &catalog,
            assets: &assets,
            hooks,
            provenance: if published { &assets } else { &provenance },
        };
        if let [flag, argv @ ..] = args
            && flag == "--as-worker"
        {
            return hirsel_distribution::worker::run(argv.to_vec(), &authority);
        }
        if let [flag, launcher, argv @ ..] = args
            && flag == "--as-launcher"
        {
            return run_at(&authority, Path::new(launcher), argv.to_vec());
        }
        run_with(&authority, args.to_vec())
    }
}

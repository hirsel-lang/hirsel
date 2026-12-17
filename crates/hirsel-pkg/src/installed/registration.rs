pub use hirsel_config_schema::install_layout::registration::{
    Engine, Flavour, NativeKitRow, NativeKitSide, Observation, PlatformSelection,
    PreparedSelection, check_runtime_rows, check_runtime_slot, read_prepared, runtime_path,
};
use hirsel_config_schema::install_layout::registration::{
    RegistrationFile, RuntimeRow, VERSION, check_native_kits, source_targets,
};
use hirsel_config_schema::install_layout::{REGISTRATION as FILE, registration_roots};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Registration {
    pub prepared: BTreeMap<String, Vec<PreparedSelection>>,
    pub products: BTreeMap<String, PathBuf>,
    pub platform: BTreeMap<String, PlatformSelection>,
    pub runtimes: BTreeMap<(Flavour, String), PathBuf>,
    pub native_kits: Vec<NativeKitRow>,
    pub exec_helpers: BTreeMap<String, PathBuf>,
    /// Each linked target's recipe, relative to the root.
    pub links: BTreeMap<String, PathBuf>,
}

impl Registration {
    pub fn select(&mut self, target: &str, selection: PreparedSelection) {
        let rows = self.prepared.entry(target.to_owned()).or_default();
        match rows.binary_search_by_key(&selection.image, |s| s.image) {
            Ok(at) => rows[at] = selection,
            Err(at) => rows.insert(at, selection),
        }
    }

    pub fn discover(executable: &Path) -> io::Result<Option<(PathBuf, Self)>> {
        hirsel_host_tools::require_named_compiler(executable)?;
        let directory = executable
            .parent()
            .ok_or_else(|| io::Error::other("compiler has no installation directory"))?;
        for root in registration_roots(directory) {
            if let Some(registration) = Self::read(root)? {
                return Ok(Some((root.to_path_buf(), registration)));
            }
        }
        Ok(None)
    }

    pub fn read(root: &Path) -> io::Result<Option<Self>> {
        let Some(file) = RegistrationFile::read(root)? else {
            return Ok(None);
        };
        let runtimes = file
            .runtimes
            .into_iter()
            .map(|row| ((row.flavour, row.target), row.path))
            .collect();
        Ok(Some(Self {
            products: file.products,
            platform: file.platform,
            prepared: file.prepared,
            runtimes,
            native_kits: file.native_kits,
            exec_helpers: file.exec_helpers,
            links: file.links,
        }))
    }

    pub fn write(self, root: &Path) -> io::Result<()> {
        check_native_kits(&self.native_kits)?;
        check_runtime_rows(
            self.runtimes
                .iter()
                .map(|((flavour, target), path)| (*flavour, target.as_str(), path.as_path())),
        )?;
        let file = RegistrationFile {
            version: VERSION,
            source_targets: source_targets(),
            products: self.products,
            platform: self.platform,
            prepared: self.prepared,
            native_kits: self.native_kits,
            runtimes: self
                .runtimes
                .into_iter()
                .map(|((flavour, target), path)| RuntimeRow {
                    target,
                    flavour,
                    path,
                })
                .collect(),
            exec_helpers: self.exec_helpers,
            links: self.links,
        };
        let mut temp = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer_pretty(&mut temp, &file).map_err(io::Error::other)?;
        temp.write_all(b"\n")?;
        let (_, staged) = temp.into_parts();
        hirsel_durable_publish::durable_publish(&staged, &root.join(FILE))?;
        staged.keep()?;
        Ok(())
    }
}

#[cfg(test)]
mod laws {
    use super::*;
    use hirsel_core_ids::ContentHash;
    use hirsel_core_layout::Target;

    const FLAVOURS: [Flavour; 7] = [
        Flavour::PLAIN,
        Flavour::RECORDING,
        Flavour::PROF,
        Flavour::PROF_RECORDING,
        Flavour::OBSERVED,
        Flavour::OBSERVED_RECORDING,
        Flavour::EMBEDDED,
    ];

    fn row(flavour: Flavour, target: Target, tag: &str) -> (Flavour, &'static str, PathBuf) {
        let triple = target.triple();
        let digest = ContentHash::of_bytes(format!("{triple}/{tag}").as_bytes());
        (flavour, triple, runtime_path(triple, digest))
    }

    fn inventory() -> Vec<(Flavour, &'static str, PathBuf)> {
        let mut rows = Vec::new();
        for target in Target::ALL {
            let desktop = match target {
                Target::X86_64Linux | Target::Aarch64Linux | Target::Aarch64Darwin => true,
                Target::Aarch64Ios | Target::Aarch64IosSim => false,
            };
            for (n, flavour) in FLAVOURS.into_iter().enumerate() {
                if !desktop && flavour != Flavour::EMBEDDED {
                    continue;
                }
                rows.push(row(flavour, target, &format!("base{n}")));
            }
        }
        rows
    }

    fn check(rows: &[(Flavour, &'static str, PathBuf)]) -> Result<(), String> {
        check_runtime_rows(rows.iter().map(|(f, t, p)| (*f, *t, p.as_path())))
            .map_err(|e| e.to_string())
    }

    #[test]
    fn the_full_inventory_registers_and_each_broken_row_is_refused() {
        let rows = inventory();
        assert_eq!(rows.len(), 23);
        assert_eq!(check(&rows), Ok(()));

        let darwin = Target::Aarch64Darwin;
        let ios = Target::Aarch64Ios;

        let mut aliased = rows.clone();
        let first = aliased
            .iter()
            .position(|(f, t, _)| *f == Flavour::PLAIN && *t == darwin.triple())
            .unwrap();
        let second = aliased
            .iter()
            .position(|(f, t, _)| *f == Flavour::RECORDING && *t == darwin.triple())
            .unwrap();
        aliased[second].2 = aliased[first].2.clone();
        assert!(
            check(&aliased)
                .unwrap_err()
                .starts_with("one runtime archive registered under two slots")
        );

        let mut duplicated = rows.clone();
        duplicated.push(row(Flavour::PLAIN, darwin, "again"));
        assert_eq!(
            check(&duplicated),
            Err("duplicate runtime in core toolchain registration".into())
        );

        let mut misplaced = rows.clone();
        misplaced[0].2 = Path::new("runtime")
            .join(misplaced[0].1)
            .join("libhirsel_core_rt.a");
        assert!(
            check(&misplaced)
                .unwrap_err()
                .ends_with("<digest>/libhirsel_core_rt.a")
        );

        let mut cross_target = rows.clone();
        let linux = Target::X86_64Linux.triple();
        let linux = cross_target
            .iter()
            .position(|(_, t, _)| *t == linux)
            .unwrap();
        cross_target[linux].2 = runtime_path(darwin.triple(), ContentHash::of_bytes(b"elsewhere"));
        assert!(
            check(&cross_target)
                .unwrap_err()
                .ends_with("<digest>/libhirsel_core_rt.a")
        );

        let mut ios_plain = rows;
        ios_plain.push(row(Flavour::PLAIN, ios, "plain"));
        assert_eq!(
            check(&ios_plain),
            Err("iOS targets have only an embed runtime slot".into())
        );
    }
}

//! Private distribution of native kits. The registration supplies artifacts,
//! never the authority to use them.

use hirsel_config_schema::install_layout::{
    REGISTRATION,
    registration::{
        NativeKitRow, NativeKitSide, RegistrationFile, VERSION, check_native_kits, source_targets,
    },
};
use hirsel_core_layout::Target;
use hirsel_rt_host::native_kit::{
    BuildEdge, Grant, GrantSet, Kit, KitInput, KitPin, Role, Side, admit_edge,
    inventory::{InventoryTag, KitFiles},
};
use rustix::fs::{Mode, OFlags, open, openat};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

#[cfg(test)]
mod laws;

#[derive(Clone, Copy)]
pub struct KitRequest<'a> {
    pub role: Role,
    pub host: Target,
    pub output: Target,
    pub edge: &'a BuildEdge,
}

pub struct KitSource<'a> {
    pub kit: &'a Kit,
    pub files: &'a KitFiles,
}

#[derive(Debug)]
pub struct InstalledKits {
    pub producer: Kit,
    pub target: Option<Kit>,
    pub shell: Option<Vec<u8>>,
}

impl KitRequest<'_> {
    fn matches(self, row: &NativeKitRow) -> bool {
        row.role == self.role.inventory_tag()
            && row.producer.triple == self.host.triple()
            && row.target.as_ref().map(|kit| kit.triple.as_str())
                == self.role.uses_target_kit().then_some(self.output.triple())
    }

    fn directory(self, root: &Path) -> PathBuf {
        let target = if self.role.uses_target_kit() {
            self.output
        } else {
            self.host
        };
        root.join(format!(
            "native-kit-{}-{}-{}",
            self.host.triple(),
            self.role.inventory_tag(),
            target.triple()
        ))
    }

    fn admit(self, producer: &Kit, target: Option<&Kit>) -> io::Result<()> {
        admit_edge(
            self.role,
            self.host,
            self.output,
            self.edge,
            producer,
            target,
        )
        .map(|_| ())
        .map_err(|error| io::Error::other(format!("native kit refused: {error:?}")))
    }
}

fn empty_registration() -> RegistrationFile {
    RegistrationFile {
        version: VERSION,
        source_targets: source_targets(),
        products: BTreeMap::new(),
        platform: BTreeMap::new(),
        prepared: BTreeMap::new(),
        runtimes: Vec::new(),
        native_kits: Vec::new(),
        exec_helpers: BTreeMap::new(),
        links: BTreeMap::new(),
    }
}

fn registration(root: &Path) -> io::Result<RegistrationFile> {
    RegistrationFile::read(root)?.ok_or_else(|| io::Error::other("missing toolchain registration"))
}

fn publish(root: &Path, file: &RegistrationFile) -> io::Result<()> {
    check_native_kits(&file.native_kits)?;
    let mut temp = tempfile::NamedTempFile::new_in(root)?;
    serde_json::to_writer_pretty(&mut temp, file).map_err(io::Error::other)?;
    temp.write_all(b"\n")?;
    let (_, staged) = temp.into_parts();
    hirsel_host_tools::durable_publish(&staged, &root.join(REGISTRATION))?;
    staged.keep()?;
    Ok(())
}

fn grants(set: &GrantSet) -> Vec<u8> {
    set.iter().map(InventoryTag::inventory_tag).collect()
}

fn name(side: Side, tag: u8) -> PathBuf {
    let owner = match side {
        Side::Producer => "producer",
        Side::Target => "target",
    };
    PathBuf::from(format!("{owner}-{tag}"))
}

fn stage(dir: &Path, side: Side, pin: &KitPin, source: KitSource<'_>) -> io::Result<NativeKitSide> {
    let KitSource { kit, files } = source;
    if files.target != pin.target || files.inputs.keys().ne(kit.inputs.keys()) {
        return Err(io::Error::other(
            "native kit files differ from supplied inventory",
        ));
    }
    for (input, path) in &files.inputs {
        fs::copy(path, dir.join(name(side, input.inventory_tag())))?;
    }
    Ok(NativeKitSide {
        triple: kit.target.triple().into(),
        origin: kit.origin,
        abi: pin.abi,
        inventory: pin.inventory,
        grants: grants(&pin.grants),
        operation_table: kit.operation_table.clone(),
        approved: kit
            .approved
            .iter()
            .map(|(role, set)| (role.inventory_tag(), grants(set)))
            .collect(),
        inputs: kit
            .inputs
            .iter()
            .map(|(input, digest)| (input.inventory_tag(), *digest))
            .collect(),
    })
}

/// Publish a new, self-contained native prefix. Neither its files nor its
/// registration may become visible until both reopen against the original edge.
pub fn compose(
    root: &Path,
    request: KitRequest<'_>,
    producer: KitSource<'_>,
    target: Option<KitSource<'_>>,
) -> io::Result<()> {
    let parent = root
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(parent)?;
    publish(stage.path(), &empty_registration())?;
    write(stage.path(), request, producer, target)?;
    read(stage.path(), request)?;
    hirsel_host_tools::durable_publish_new(stage.path(), root)
}

fn write(
    root: &Path,
    request: KitRequest<'_>,
    producer: KitSource<'_>,
    target: Option<KitSource<'_>>,
) -> io::Result<()> {
    let mut registration = registration(root)?;
    if registration
        .native_kits
        .iter()
        .any(|row| request.matches(row))
    {
        return Err(io::Error::other("native kit already registered"));
    }
    request.admit(producer.kit, target.as_ref().map(|src| src.kit))?;
    let staged = tempfile::tempdir_in(root)?;
    let target = match (&request.edge.target, target) {
        (Some(pin), Some(source)) => Some(stage(staged.path(), Side::Target, pin, source)?),
        (None, None) => None,
        _ => return Err(io::Error::other("unexpected target kit")),
    };
    let row = NativeKitRow {
        role: request.role.inventory_tag(),
        producer: stage(
            staged.path(),
            Side::Producer,
            &request.edge.producer,
            producer,
        )?,
        target,
    };
    present(staged.path(), request, &row)?;
    registration.native_kits.push(row);
    hirsel_host_tools::durable_publish(staged.path(), &request.directory(root))?;
    publish(root, &registration)
}

fn tagged<T: InventoryTag>(values: &[T], tag: u8) -> io::Result<T> {
    values
        .iter()
        .copied()
        .find(|value| value.inventory_tag() == tag)
        .ok_or_else(|| io::Error::other("unknown native kit inventory tag"))
}

fn inventory(
    dir: &File,
    side: Side,
    row: &NativeKitSide,
    pin: &KitPin,
    shell: &mut Option<Vec<u8>>,
) -> io::Result<Kit> {
    if row.triple != pin.target.triple()
        || row.origin != pin.origin
        || row.abi != pin.abi
        || row.inventory != pin.inventory
        || row.grants != grants(&pin.grants)
    {
        return Err(io::Error::other(
            "installed native kit differs from authorized pin",
        ));
    }
    let mut approved = BTreeMap::new();
    for (tag, tags) in &row.approved {
        let role = tagged(&Role::ALL, *tag)?;
        let set = tags
            .iter()
            .map(|tag| tagged(&Grant::ALL, *tag))
            .collect::<io::Result<Vec<_>>>()?;
        approved.insert(role, GrantSet::of(&set));
    }
    let mut files = KitFiles {
        target: pin.target,
        inputs: BTreeMap::new(),
    };
    for &(tag, _) in &row.inputs {
        files
            .inputs
            .insert(tagged(&KitInput::ALL, tag)?, name(side, tag));
    }
    let kit = files
        .inventory_with(
            side,
            row.origin,
            row.operation_table.clone(),
            approved,
            |input, path| {
                let fd = openat(
                    dir,
                    path,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
                    Mode::empty(),
                )?;
                let mut file = File::from(fd);
                if !file.metadata()?.is_file() {
                    return Err(io::Error::other("native kit input must be a regular file"));
                }
                let mut bytes = Vec::new();
                file.read_to_end(&mut bytes)?;
                if input == KitInput::TargetShell && pin.role.consumes(side).contains(&input) {
                    *shell = Some(bytes.clone());
                }
                Ok(bytes)
            },
        )
        .map_err(|error| io::Error::other(format!("native kit inventory refused: {error:?}")))?;
    if kit
        .inputs
        .iter()
        .map(|(input, digest)| (input.inventory_tag(), *digest))
        .ne(row.inputs.iter().copied())
    {
        return Err(io::Error::other(
            "native kit input differs from registration",
        ));
    }
    Ok(kit)
}

fn present(path: &Path, request: KitRequest<'_>, row: &NativeKitRow) -> io::Result<InstalledKits> {
    let dir = File::from(open(
        path,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    let mut shell = None;
    let producer = inventory(
        &dir,
        Side::Producer,
        &row.producer,
        &request.edge.producer,
        &mut shell,
    )?;
    let target = match (&row.target, &request.edge.target) {
        (Some(row), Some(pin)) => Some(inventory(&dir, Side::Target, row, pin, &mut shell)?),
        (None, None) => None,
        _ => {
            return Err(io::Error::other(
                "native kit target binding differs from edge",
            ));
        }
    };
    request.admit(&producer, target.as_ref())?;
    Ok(InstalledKits {
        producer,
        target,
        shell,
    })
}

pub fn read(root: &Path, request: KitRequest<'_>) -> io::Result<InstalledKits> {
    let registration = registration(root)?;
    let row = registration
        .native_kits
        .iter()
        .find(|row| request.matches(row))
        .ok_or_else(|| io::Error::other("missing native kit role and targets"))?;
    present(&request.directory(root), request, row)
}

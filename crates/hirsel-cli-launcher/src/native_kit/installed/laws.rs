use super::*;
use crate::native_kit_laws::edge;
use hirsel_config_schema::install_layout::REGISTRATION;
use hirsel_core_driver::host::HOST_TARGET;
use hirsel_rt_host::native_kit::{Engine, digest, operation_table, shell::image::read_shell_image};
use std::os::unix::fs::{MetadataExt, symlink};
use std::time::Duration;

const X86: Target = Target::X86_64Linux;
const ARM: Target = Target::Aarch64Linux;
const STANDALONE: Role = Role::DirectLayout { standalone: true };

struct Fixture {
    files: KitFiles,
    kit: Kit,
}

impl Fixture {
    fn new(role: Role, side: Side, target: Target, path: impl Fn(KitInput) -> PathBuf) -> Self {
        let files = KitFiles {
            target,
            inputs: role
                .consumes(side)
                .into_iter()
                .map(|input| (input, path(input)))
                .collect(),
        };
        let kit = files
            .inventory(
                side,
                digest(target.triple().as_bytes()),
                operation_table(&[role.operation()]),
                [(role, role.authority(side))].into(),
            )
            .unwrap();
        Self { files, kit }
    }

    fn source(&self) -> KitSource<'_> {
        KitSource {
            files: &self.files,
            kit: &self.kit,
        }
    }
}

fn prefix(root: &Path) {
    fs::create_dir(root).unwrap();
    Registration::default().write(root).unwrap();
    let doc: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(REGISTRATION)).unwrap()).unwrap();
    assert_eq!(doc["version"], 12);
    assert!(doc.get("native_kits").is_none());
}

fn synthetic(dir: &Path, role: Role, side: Side, target: Target) -> Fixture {
    Fixture::new(role, side, target, |input| {
        let path = dir.join(name(side, input.inventory_tag()));
        fs::write(&path, format!("{side:?}/{target:?}/{input:?}")).unwrap();
        path
    })
}

#[test]
fn authorized_roles_require_every_file_on_its_own_side() {
    for role in Role::ALL.into_iter().filter(|role| *role != STANDALONE) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("prefix");
        let p = synthetic(tmp.path(), role, Side::Producer, X86);
        let t = synthetic(tmp.path(), role, Side::Target, ARM);
        let pins = edge(role, &p.kit, &t.kit);
        let request = KitRequest {
            role,
            host: X86,
            output: ARM,
            edge: &pins,
        };
        assert!(read(&root, request).is_err());
        prefix(&root);
        assert!(read(&root, request).is_err());
        let target = role.uses_target_kit().then_some(t.source());
        write(&root, request, p.source(), target).unwrap();
        let opened = read(&root, request).unwrap();
        assert_eq!(opened.producer.inputs, p.kit.inputs);
        assert_eq!(
            opened.target.map(|kit| kit.inputs),
            role.uses_target_kit().then_some(t.kit.inputs)
        );
        assert!(opened.shell.is_none());
        for entry in fs::read_dir(request.directory(&root)).unwrap() {
            let path = entry.unwrap().path();
            let original = fs::read(&path).unwrap();
            fs::remove_file(&path).unwrap();
            assert!(
                read(&root, request)
                    .unwrap_err()
                    .to_string()
                    .contains("NotFound")
            );
            fs::write(&path, b"unrelated archive").unwrap();
            assert_eq!(
                read(&root, request).unwrap_err().to_string(),
                "native kit input differs from registration"
            );
            fs::write(&path, original).unwrap();
        }
        read(&root, request).unwrap();
    }
}

#[test]
fn registration_and_files_cannot_authorize_each_other() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("prefix");
    prefix(&root);
    let role = Role::ModuleGen {
        engine: Engine::Llvm,
    };
    let mut p = synthetic(tmp.path(), role, Side::Producer, X86);
    let t = synthetic(tmp.path(), role, Side::Target, ARM);
    let pins = edge(role, &p.kit, &t.kit);
    let request = KitRequest {
        role,
        host: X86,
        output: ARM,
        edge: &pins,
    };
    let record = root.join(REGISTRATION);
    let empty = fs::read(&record).unwrap();
    let provider = KitInput::Provider;
    let original = p
        .files
        .inputs
        .insert(provider, t.files.inputs[&provider].clone())
        .unwrap();
    assert!(write(&root, request, p.source(), Some(t.source())).is_err());
    p.files.inputs.insert(provider, original);
    assert!(write(&root, request, p.source(), None).is_err());
    assert_eq!(fs::read(&record).unwrap(), empty);
    assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    write(&root, request, p.source(), Some(t.source())).unwrap();
    assert!(write(&root, request, p.source(), Some(t.source())).is_err());
    assert!(
        read(
            &root,
            KitRequest {
                role: Role::DirectEmit,
                ..request
            }
        )
        .is_err()
    );
    assert!(
        read(
            &root,
            KitRequest {
                output: X86,
                ..request
            }
        )
        .is_err()
    );
    assert!(
        read(
            &root,
            KitRequest {
                host: ARM,
                ..request
            }
        )
        .is_err()
    );

    let pristine = fs::read(&record).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&pristine).unwrap();
    let row = &doc["native_kits"][0];
    let mut duplicate = doc.clone();
    duplicate["native_kits"]
        .as_array_mut()
        .unwrap()
        .push(row.clone());
    fs::write(&record, duplicate.to_string()).unwrap();
    assert_eq!(
        read(&root, request).unwrap_err().to_string(),
        "duplicate native kit role and targets"
    );
    for pointer in [
        "/role",
        "/producer/origin/0",
        "/target/abi/0",
        "/producer/operation_table/0",
        "/target/inventory/0",
        "/producer/grants/0",
        "/producer/approved/0/1/0",
        "/producer/inputs/0/0",
        "/target/inputs/0/1/0",
    ] {
        let mut changed = doc.clone();
        let byte = changed["native_kits"][0].pointer_mut(pointer).unwrap();
        *byte = (byte.as_u64().unwrap() ^ 1).into();
        fs::write(&record, changed.to_string()).unwrap();
        assert!(read(&root, request).is_err(), "{pointer}");
    }
    let mut swapped = doc.clone();
    swapped["native_kits"][0]["producer"] = row["target"].clone();
    swapped["native_kits"][0]["target"] = row["producer"].clone();
    fs::write(&record, swapped.to_string()).unwrap();
    assert!(read(&root, request).is_err());

    let engine = KitInput::Engine(Engine::Llvm);
    let path = request
        .directory(&root)
        .join(name(Side::Producer, engine.inventory_tag()));
    let mut forged = doc;
    let substitution = b"other engine";
    fs::write(&path, substitution).unwrap();
    let index = p.kit.inputs.keys().position(|k| *k == engine).unwrap();
    forged["native_kits"][0]["producer"]["inputs"][index][1] =
        serde_json::json!(digest(substitution));
    fs::write(&record, forged.to_string()).unwrap();
    assert!(
        read(&root, request)
            .unwrap_err()
            .to_string()
            .contains("Inventory { side: Producer }")
    );
    fs::write(&record, pristine).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&p.files.inputs[&engine], &path).unwrap();
    assert!(read(&root, request).is_err());
}

fn real_file(side: Side, target: Target, input: KitInput) -> PathBuf {
    let variable = match (side, target, input) {
        (Side::Producer, _, KitInput::Kernel) => "HIRSEL_KIT_KERNEL",
        (Side::Producer, _, KitInput::Provider) => "HIRSEL_KIT_PROVIDER",
        (Side::Producer, _, KitInput::Supervisor) => "HIRSEL_KIT_SUPERVISOR",
        (Side::Producer, _, KitInput::Loader) => "HIRSEL_KIT_LOADER",
        (Side::Producer, _, KitInput::Engine(Engine::Cranelift)) => "HIRSEL_KIT_CRANELIFT",
        (Side::Producer, _, KitInput::Engine(Engine::Llvm)) => "HIRSEL_KIT_LLVM",
        (Side::Producer, _, KitInput::Engine(Engine::Wasm)) => "HIRSEL_KIT_WASM",
        (Side::Target, X86, KitInput::Provider) => "HIRSEL_KIT_PROVIDER_X86_64",
        (Side::Target, ARM, KitInput::Provider) => "HIRSEL_KIT_PROVIDER_AARCH64",
        (Side::Target, X86, KitInput::TargetShell) => "HIRSEL_TARGET_SHELL_X86_64",
        (Side::Target, ARM, KitInput::TargetShell) => "HIRSEL_TARGET_SHELL_AARCH64",
        _ => panic!("unexpected {input:?}"),
    };
    Path::new("../..").join(std::env::var_os(variable).unwrap())
}

fn run_relocated_standalone(request: KitRequest<'_>, root: &Path, capacity: u64) {
    use crate::native_kit::{NativeOutcome, NativeRun, NativeRunRefusal, run_native_operation};
    use crate::native_kit_laws::{Provider, listing};
    use crate::native_kit_shell_fill_laws::effect_program;

    let out = tempfile::tempdir().unwrap();
    let run = |edge: &BuildEdge| {
        let mut provider = Provider::honest();
        let result = run_native_operation(
            NativeRun {
                role: request.role,
                host: request.host,
                output: request.output,
                edge,
                request: 1,
                sequence: 0,
                settings: [0; 32],
                output_limit: 4 * 1024 * 1024,
                items: vec![effect_program(capacity as usize)],
            },
            root,
            &mut provider,
            out.path(),
        );
        assert!(provider.calls.is_empty());
        result
    };
    let mut swapped = request.edge.clone();
    swapped.target.as_mut().unwrap().origin[0] ^= 1;
    let Err(NativeRunRefusal::Registration(error)) = run(&swapped) else {
        panic!("wrong target origin reached standalone layout");
    };
    assert_eq!(
        error.to_string(),
        "installed native kit differs from authorized pin"
    );
    assert!(listing(out.path()).is_empty());
    let path = out.path().join("item-0");
    assert_eq!(
        run(request.edge).unwrap(),
        NativeOutcome::Published(vec![path.clone()])
    );
    let result = std::process::Command::new(path).output().unwrap();
    assert_eq!(result.status.code(), Some(42), "{result:?}");
    assert_eq!(result.stdout, b"OK\n");
    assert!(result.stderr.is_empty());
    eprintln!("relocated Direct x86-64 padding={capacity} stdout=OK exit=42");
}

#[test]
#[ignore = "run //:installed-native-kits"]
fn real_kits_relocate_with_new_mtimes_and_no_relinks() {
    for (role, output) in [(STANDALONE, X86), (STANDALONE, ARM)]
        .into_iter()
        .chain(Engine::ALL.map(|engine| (Role::ModuleGen { engine }, HOST_TARGET)))
    {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("prefix");
        prefix(&root);
        let p = Fixture::new(role, Side::Producer, HOST_TARGET, |input| {
            real_file(Side::Producer, HOST_TARGET, input)
        });
        let t = Fixture::new(role, Side::Target, output, |input| {
            real_file(Side::Target, output, input)
        });
        let pins = edge(role, &p.kit, &t.kit);
        let request = KitRequest {
            role,
            host: HOST_TARGET,
            output,
            edge: &pins,
        };
        write(&root, request, p.source(), Some(t.source())).unwrap();
        let before = read(&root, request).unwrap();
        let moved = tmp.path().join("other prefix");
        fs::rename(&root, &moved).unwrap();
        assert!(!root.exists());
        let mut stamps = Vec::new();
        for entry in fs::read_dir(request.directory(&moved)).unwrap() {
            let path = entry.unwrap().path();
            let file = File::open(&path).unwrap();
            let prior = file.metadata().unwrap();
            let changed = prior.modified().unwrap() + Duration::from_secs(60);
            file.set_modified(changed).unwrap();
            stamps.push((path, prior.ino(), changed));
        }
        let after = read(&moved, request).unwrap();
        assert_eq!(before.shell, after.shell);
        assert_eq!(after.producer.inputs, p.kit.inputs);
        assert_eq!(after.target.as_ref().unwrap().inputs, t.kit.inputs);
        if role == STANDALONE {
            let bytes = after.shell.as_deref().unwrap();
            let descriptor = read_shell_image(output, bytes).unwrap();
            assert_eq!(descriptor.digest(), t.kit.inputs[&KitInput::TargetShell]);
            assert_eq!(
                descriptor.image,
                digest(&fs::read(&t.files.inputs[&KitInput::TargetShell]).unwrap())
            );
            if output == X86 && HOST_TARGET == X86 {
                run_relocated_standalone(request, &moved, descriptor.patchable[1].len);
            }
        } else {
            assert!(after.shell.is_none());
        }
        for (path, ino, modified) in stamps {
            let current = fs::metadata(path).unwrap();
            assert_eq!(
                (current.ino(), current.modified().unwrap()),
                (ino, modified)
            );
        }
        let (side, input) = match role {
            Role::ModuleGen { engine } => (Side::Producer, KitInput::Engine(engine)),
            _ => (Side::Target, KitInput::TargetShell),
        };
        let file = request
            .directory(&moved)
            .join(name(side, input.inventory_tag()));
        fs::remove_file(&file).unwrap();
        fs::write(&file, b"substitute").unwrap();
        assert!(read(&moved, request).is_err());
    }
}

fn registered_program(units: &[(&str, &[u8])], grants: &[&str], out: &Path) -> PathBuf {
    let compiler = PathBuf::from(std::env::var_os("HIRSEL_DIRECT_COMPILER").unwrap());
    compile_registered(&compiler, units, grants, out)
}

fn compile_registered(
    compiler_path: &Path,
    units: &[(&str, &[u8])],
    grants: &[&str],
    out: &Path,
) -> PathBuf {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut compiler = Command::new(compiler_path)
        .arg("native-object")
        .args(grants)
        .args(
            units
                .iter()
                .map(|(name, data)| format!("{name}:{}", data.len())),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = compiler.stdin.take().unwrap();
    for (_, data) in units {
        input.write_all(data).unwrap();
    }
    drop(input);
    let object = compiler.wait_with_output().unwrap();
    assert!(object.status.success(), "{:?}", object.status);

    publish_object(object.stdout, out, 4 * 1024 * 1024)
}

fn publish_object(object: Vec<u8>, out: &Path, output_limit: u64) -> PathBuf {
    use crate::native_kit::{NativeOutcome, NativeRun, NativeRunRefusal, run_native_operation};
    use crate::native_kit_laws::{Provider, listing};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("prefix");
    prefix(&root);
    let fixture = |side| Fixture::new(STANDALONE, side, X86, |input| real_file(side, X86, input));
    let p = fixture(Side::Producer);
    let t = fixture(Side::Target);
    let pins = edge(STANDALONE, &p.kit, &t.kit);
    let request = KitRequest {
        role: STANDALONE,
        host: X86,
        output: X86,
        edge: &pins,
    };
    write(&root, request, p.source(), Some(t.source())).unwrap();
    let run = |edge: &BuildEdge| {
        let mut provider = Provider::honest();
        let result = run_native_operation(
            NativeRun {
                role: STANDALONE,
                host: X86,
                output: X86,
                edge,
                request: 1,
                sequence: 0,
                settings: [0; 32],
                output_limit,
                items: vec![object.clone()],
            },
            &root,
            &mut provider,
            out,
        );
        assert!(provider.calls.is_empty());
        result
    };
    let mut other = pins.clone();
    other.target.as_mut().unwrap().origin[0] ^= 1;
    let Err(NativeRunRefusal::Registration(error)) = run(&other) else {
        panic!("wrong target origin reached standalone layout");
    };
    assert_eq!(
        error.to_string(),
        "installed native kit differs from authorized pin"
    );
    assert!(listing(out).is_empty());
    let path = out.join("item-0");
    assert_eq!(
        run(&pins).unwrap(),
        NativeOutcome::Published(vec![path.clone()])
    );
    path
}

#[test]
#[ignore = "requires HIRSEL_DIRECT_COMPILER and the x86-64 standalone kit"]
fn source_map_program_runs_through_registered_shell() {
    use std::process::Command;

    let lex = fs::read("../../compiler/hirsel-source/lex.hirsel").unwrap();
    let main = fs::read("../../tools/target-shell/identifiers.hirsel").unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = registered_program(&[("lex", &lex), ("main", &main)], &[], out.path());
    let observe = |args: &[&str], code: i32, stdout: &[u8]| {
        let result = Command::new(&path).args(args).output().unwrap();
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        assert_eq!(result.stdout, stdout);
        assert!(result.stderr.is_empty());
    };
    observe(
        &["fn greet(first: String) { greet(first) }"],
        0,
        b"greet=2\nfirst=2\nString=1\n",
    );
    let names = (0..129).map(|i| format!("name_{i} ")).collect::<String>();
    let counts = (0..129)
        .map(|i| format!("name_{i}=2\n"))
        .collect::<String>();
    observe(&[&names.repeat(2)], 0, counts.as_bytes());
    observe(&["\"bad"], 65, b"");
    observe(&[], 64, b"");
}

#[test]
#[ignore = "requires HIRSEL_DIRECT_COMPILER and the x86-64 standalone kit"]
fn source_capabilities_run_through_registered_shell() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::process::Command;

    let source = fs::read("../../tools/target-shell/capabilities.hirsel").unwrap();
    let out = tempfile::tempdir().unwrap();
    let path = registered_program(
        &[("main", &source)],
        &[
            "--dir",
            "root",
            "--grant",
            "Env=BUILD_*,INVALID",
            "--grant",
            "ReadOnlyDir=root",
        ],
        out.path(),
    );
    let cwd = tempfile::tempdir().unwrap();
    let root = cwd.path().join("root");
    let child = root.join("child");
    fs::create_dir_all(&child).unwrap();
    for dir in [&root, &child] {
        fs::write(dir.join("protected"), b"unchanged").unwrap();
    }
    symlink("../protected", child.join("link")).unwrap();
    symlink("..", child.join("middle")).unwrap();
    let run = |arg: &str| {
        Command::new(&path)
            .current_dir(cwd.path())
            .env_clear()
            .env("PRIVATE", "excluded")
            .env("INVALID", OsStr::from_bytes(&[0xff]))
            .env("BUILD_OTHER", "other")
            .env("BUILD_INPUT", "from snapshot\n")
            .arg(arg)
            .output()
            .unwrap()
    };
    let result = run("observed");
    assert_eq!(result.status.code(), Some(0), "{result:?}");
    assert_eq!(result.stdout, b"from snapshot\n");
    assert!(result.stderr.is_empty());
    assert_eq!(fs::read(child.join("observed")).unwrap(), result.stdout);
    assert!(!cwd.path().join("observed").exists());
    for dir in [&root, &child] {
        assert_eq!(fs::read(dir.join("protected")).unwrap(), b"unchanged");
    }
    fs::rename(&root, cwd.path().join("moved")).unwrap();
    let refused = run("never");
    assert_eq!(refused.status.code(), Some(103), "{refused:?}");
    assert!(refused.stdout.is_empty());
    assert!(!cwd.path().join("moved/child/never").exists());
}

#[test]
#[ignore = "requires the self-compiled entry object and x86-64 standalone kit"]
fn self_compiled_compiler_runs_through_registered_shell() {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};

    let work = PathBuf::from(std::env::var_os("HIRSEL_SELF_COMPILE").unwrap());
    let object = fs::read(work.join("compiler.o")).unwrap();
    let out = work.join("published");
    fs::create_dir(&out).unwrap();
    let compiler = publish_object(object, &out, 16 * 1024 * 1024);
    let invoke = |mode: &str, text: &[u8]| {
        let mut child = Command::new(&compiler)
            .arg(mode)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(text).unwrap();
        child.wait_with_output().unwrap()
    };
    let source = b"fn twice(x: i64) -> i64 { x + x }\nfn main() -> i64 { twice(21) }\n";
    let check = invoke("check", source);
    assert!(check.status.success(), "{check:?}");
    assert_eq!(check.stdout, b"accepted: 2 functions\n");
    let refused = invoke("check", b"fn f() -> u8 { 256u8 }\n");
    assert_eq!(refused.status.code(), Some(65), "{refused:?}");
    assert!(refused.stdout.is_empty());
    assert!(refused.stderr.starts_with(b"1:16: "), "{refused:?}");
    let result = invoke("native", source);
    assert!(result.status.success(), "{result:?}");
    assert!(result.stderr.is_empty());
    let program = work.join("twice");
    fs::write(&program, result.stdout).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(Command::new(program).status().unwrap().code(), Some(42));

    let classes = fs::read("../../compiler/hirsel-size-class/classes.hirsel").unwrap();
    let main = fs::read("../../compiler/hirsel-size-class/main.hirsel").unwrap();
    let dest = tempfile::tempdir().unwrap();
    let generator = compile_registered(
        &compiler,
        &[("classes", &classes), ("main", &main)],
        &[],
        dest.path(),
    );
    let table = Command::new(generator).output().unwrap();
    assert!(table.status.success(), "{table:?}");
    assert!(table.stderr.is_empty());
    assert_eq!(
        table.stdout,
        fs::read("../hirsel-rt-kernel/src/size_class/small_classes.bin").unwrap()
    );

    registered_source_reader(&compiler, &work.join("reference-reader"));
    registered_workers(&compiler, &work);
}

fn compile_with_source(
    compiler: &Path,
    worker: &[(&str, &str)],
    main: &[u8],
    out: &Path,
) -> PathBuf {
    // The path dependency first, then the worker, in manifest order.
    let sources = [
        ("source.lex", "source/lex"),
        ("source.number", "source/number"),
        ("source.hcfg", "source/hcfg"),
        ("source.hcfg", "source/keys"),
        ("source.syntax", "source/syntax"),
        ("source.syntax", "source/syntax_items"),
        ("source.syntax", "source/syntax_copy"),
    ]
    .iter()
    .chain(worker)
    .map(|&(name, file)| {
        (
            name,
            if name == "core.sha3" {
                fs::read("../../core/core/sha3.hirsel").unwrap()
            } else if name.starts_with("std.") {
                fs::read(format!("../../core/std/{file}.hirsel")).unwrap()
            } else {
                fs::read(format!("../../compiler/hirsel-{file}.hirsel")).unwrap()
            },
        )
    })
    .collect::<Vec<_>>();
    let mut units: Vec<_> = sources
        .iter()
        .map(|(name, data)| (*name, data.as_slice()))
        .collect();
    units.push(("main", main));
    compile_registered(compiler, &units, &[], out)
}

fn registered_workers(compiler: &Path, work: &Path) {
    let groups = fs::read_to_string(work.join("worker-groups")).unwrap();
    for group in groups.lines() {
        let names = fs::read_to_string(work.join(format!("{group}.units"))).unwrap();
        let mut sources = vec![
            ("registry.manifest", "registry-check/manifest"),
            ("registry.manifest", "registry-check/closure"),
            ("registry.manifest", "registry-check/reply"),
        ];
        sources.extend(names.lines().map(|line| line.split_once(' ').unwrap()));
        let main = fs::read(work.join(format!("{group}.hirsel"))).unwrap();
        let dest = work.join(format!("published-{group}"));
        fs::create_dir(&dest).unwrap();
        compile_with_source(compiler, &sources, &main, &dest);
    }
}

fn registered_source_reader(compiler: &Path, reference: &Path) {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let sources = [
        ("content", "read-source/content"),
        ("exports", "read-source/exports"),
        ("query", "read-source/query"),
    ];
    let main = fs::read("../../compiler/hirsel-read-source/main.hirsel").unwrap();
    let dest = tempfile::tempdir().unwrap();
    let reader = compile_with_source(compiler, &sources, &main, dest.path());

    // Encoding 7, two ordered members sharing a directory. Only the second has text.
    let text = "// 猫\n// α\n".as_bytes();
    let archive = [
        b"\x07\x00\x06\x00\x17github.com/example/leaf\x01\x00\x00\x00\x09charge-v1".as_slice(),
        b"\0\0\0\0\0\x02\x10src/empty.hirsel\x01\x05empty\0",
        b"\x0esrc/one.hirsel\x01\x04leaf\x0d",
        text,
        b"\0\0",
    ]
    .concat();
    let member = |path: &str, limit: u64, content: &[u8]| {
        let n = content.len() as u64;
        let mut frame: Vec<_> = [n, limit, 1 + path.len() as u64, n, 0, 6, 0]
            .into_iter()
            .flat_map(u64::to_le_bytes)
            .collect();
        frame.push(0);
        frame.extend_from_slice(path.as_bytes());
        frame.extend_from_slice(content);
        frame
    };
    let observe = |frame: &[u8], code: i32, stdout: &[u8]| {
        for worker in [reference, &reader] {
            let mut child = Command::new(worker)
                .arg("__read-source")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(frame).unwrap();
            let result = child.wait_with_output().unwrap();
            assert_eq!(result.status.code(), Some(code), "{worker:?}: {result:?}");
            assert_eq!(result.stdout, stdout, "{worker:?}");
            assert!(result.stderr.is_empty(), "{worker:?}: {result:?}");
        }
    };
    let path = "src/one.hirsel";
    let exact = member(path, 13, &archive);
    observe(&exact, 0, text);
    observe(&member("src/empty.hirsel", 0, &archive), 0, b"");
    observe(&member(path, 12, &archive), 77, b"");
    observe(&member("src/two.hirsel", 13, &archive), 75, b"");
    observe(&member("../one.hirsel", 13, &archive), 74, b"");
    observe(&exact[..exact.len() - 1], 2, b"");

    let first = archive.windows(4).position(|w| w == b"src/").unwrap();
    let mut invalid = archive.clone();
    invalid[first] = b'S'; // Same directory, different spelling.
    observe(&member(path, 13, &invalid), 76, b"");
    invalid[first] = b's';
    invalid[first + 4] = b'z'; // Members out of byte order.
    observe(&member(path, 13, &invalid), 76, b"");

    registered_source_pin(
        compiler,
        &reader,
        &reference.with_file_name("reference-pin"),
    );
}

fn registered_source_pin(compiler: &Path, reader: &Path, reference: &Path) {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    use std::process::{Command, Stdio};

    let sha = fs::read("../../core/std/sha256.hirsel").unwrap();
    let main = fs::read("../../compiler/hirsel-pin-source/main.hirsel").unwrap();
    let dest = tempfile::tempdir().unwrap();
    let pin = compile_registered(
        compiler,
        &[("std.sha256", &sha), ("main", &main)],
        &[],
        dest.path(),
    );
    let marker = b"HIRSEL-SRC-PIN\0\x01";
    let empty = [marker.as_slice(), &[0; 32]].concat();
    let observe =
        |worker: &[u8], binary: &[u8], size: usize, code: i32, stdout: &[u8], stderr: &[u8]| {
            for program in [reference, &pin] {
                let mut child = Command::new(program)
                    .arg(worker.len().to_string())
                    .arg(size.to_string())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut input = child.stdin.take().unwrap();
                input.write_all(worker).unwrap();
                input.write_all(binary).unwrap();
                drop(input);
                let result = child.wait_with_output().unwrap();
                assert_eq!(result.status.code(), Some(code), "{program:?}: {result:?}");
                assert_eq!(result.stdout, stdout, "{program:?}");
                assert_eq!(result.stderr, stderr, "{program:?}");
            }
        };
    // Frame length is 32 bytes. Cross both padding and block boundaries,
    // then bind the actual registered source reader, spanning stdin reads.
    let reader = fs::read(reader).unwrap();
    for worker in [&reader[..23], &reader[..24], &reader[..32], &empty, &reader] {
        let digest = Sha256::new()
            .chain_update(16u64.to_le_bytes())
            .chain_update(b"hirsel.worker.v1")
            .chain_update((worker.len() as u64).to_le_bytes())
            .chain_update(worker)
            .finalize();
        let image =
            |slot: &[u8]| [b"\x7fELFH".as_slice(), marker, slot, b"\xff", marker, slot].concat();
        let binary = image(&[0; 32]);
        let stamped = image(&digest);
        observe(worker, &binary, binary.len(), 0, &stamped, b"");
    }
    let diagnostic = b"expected source worker pins, all empty\n";
    let mut dirty = empty.clone();
    *dirty.last_mut().unwrap() = 1;
    let mixed = [empty.as_slice(), &dirty].concat();
    for bad in [b"none".as_slice(), &empty[..empty.len() - 1], &mixed] {
        observe(b"x", bad, bad.len(), 65, b"", diagnostic);
    }
    for size in [empty.len() - 1, empty.len() + 1] {
        observe(b"x", &empty, size, 65, b"", b"");
    }
    observe(b"", b"", 1, 64, b"", b"");
}

#[test]
#[ignore = "requires HIRSEL_DIRECT_COMPILER and the x86-64 standalone kit"]
fn source_process_runs_through_registered_shell() {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use std::os::fd::AsRawFd;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};

    let child = fs::read("../../tools/target-shell/child.hirsel").unwrap();
    let source = fs::read("../../tools/target-shell/process.hirsel").unwrap();
    let tool_dir = tempfile::tempdir().unwrap();
    let tool = registered_program(
        &[("main", &child)],
        &["--dir", ".", "--grant", "Env=INPUT,FIXED"],
        tool_dir.path(),
    );
    let pin = Sha256::digest(fs::read(&tool).unwrap());
    let hex = pin.iter().map(|b| format!("{b:02X}")).collect::<String>();
    let grant = format!(
        "Exec=tool:{hex}:tool:?:INPUT,FIXED=assigned:work;second:{hex}:alternate:=env:INPUT,FIXED=assigned:work"
    );
    let out = tempfile::tempdir().unwrap();
    let path = registered_program(
        &[("main", &source)],
        &[
            "--grant", "Process", "--grant", &grant, "--grant", "Clock", "--dir", ".",
        ],
        out.path(),
    );
    let cwd = tempfile::tempdir().unwrap();
    let anchor = tempfile::tempdir().unwrap();
    let runs = anchor.path().join("runs");
    fs::create_dir(anchor.path().join("nested")).unwrap();
    let launch = |image: &Path| {
        let slot = |file: &Path| {
            crate::launcher::above_launch_slots(fs::File::open(file).unwrap().as_raw_fd()).unwrap()
        };
        let image = slot(image);
        let directory = slot(anchor.path());
        let mut command = Command::new(&path);
        command
            .current_dir(cwd.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // SAFETY: descriptors are owned across fork and dup2 is async-signal-safe.
        unsafe {
            command.pre_exec(move || {
                for (file, target) in [(&image, 3), (&directory, 4), (&image, 5), (&directory, 6)] {
                    if libc::dup2(file.as_raw_fd(), target) < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                }
                let limit = libc::rlimit {
                    rlim_cur: 32,
                    rlim_max: 32,
                };
                if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        command
    };
    let wrong = launch(&path).output().unwrap();
    assert_eq!(wrong.status.code(), Some(103), "{wrong:?}");
    assert!(wrong.stdout.is_empty());
    assert!(!runs.exists());
    let mut parent = launch(&tool).spawn().unwrap();
    let mut observed = [0; 5];
    if let Err(error) = parent.stdout.as_mut().unwrap().read_exact(&mut observed) {
        panic!("{error}: {:?}", parent.wait_with_output().unwrap());
    }
    assert_eq!(&observed, b"hello");
    assert_eq!(fs::read(&runs).unwrap(), b"argument");
    assert_eq!(fs::read(anchor.path().join("nested/runs")).unwrap(), b"env");
    assert!(!cwd.path().join("runs").exists());
    assert_eq!(fs::read(cwd.path().join("held")).unwrap(), b"");
    let pid = parent.id();
    assert!(parent.try_wait().unwrap().is_none());
    // SAFETY: this is our own unreaped child, still waiting in host.stopped.
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGTERM) }, 0);
    let result = parent.wait_with_output().unwrap();
    assert_eq!(result.status.code(), Some(23), "{result:?}");
    assert!(result.stdout.is_empty() && result.stderr.is_empty());
}

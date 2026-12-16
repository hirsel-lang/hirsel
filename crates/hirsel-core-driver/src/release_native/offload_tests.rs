use super::*;
use hirsel_compiler_id::IDENTITY;
use hirsel_core_net::key_wrap;
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const CHILD: &str = "HIRSEL_REMOTE_RELEASE_TEST_CHILD";
const CASE: &str = "native::release::offload::tests::fresh_builder_reproduces_release_and_a_second_caller_only_reads";

struct Producer {
    signer: Remote,
    calls: AtomicUsize,
}

impl build::Executor for Producer {
    fn execute(&self, request: &[u8]) -> io::Result<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let work = tempfile::tempdir()?;
        fs::write(work.path().join("request"), request)?;
        let result = Command::new(std::env::current_exe()?)
            .current_dir(work.path())
            .args(["--exact", CASE, "--nocapture"])
            .env(CHILD, partition_bound(false).to_string())
            .output()?;
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let result = fs::read(work.path().join("result"))?;
        let mut wrong = request.to_vec();
        *wrong.last_mut().unwrap() ^= 1;
        assert!(build::publish(&self.signer, &wrong, &result).is_err());
        build::publish(&self.signer, request, &result)
    }
}

fn depot(dir: &Path) -> impl Fn(&str, bool) -> Remote {
    let key = key_wrap::ed25519_generate();
    let path = dir.join("builder.pk8");
    fs::write(&path, &key).unwrap();
    let public = hirsel_core_ids::hex::encode(&key_wrap::ed25519_public(&key).unwrap());
    let endpoint = format!("file://{}", dir.join("depot").display());
    move |name: &str, sign: bool| {
        let config = hirsel_config_schema::user_config::decode(format!(
            "user_v1.Config(routes: [], cache: Some(Remote(url: {endpoint:?}, trusted: [{public:?}], trusted_checkers: [], trusted_testers: [], verdict_epochs: [], settings: Some(RemoteSettings(record_bytes: Some(1048576), blob_bytes: Some(1048576), work_bytes: Some(4194304))))))"
        ).as_bytes()).unwrap();
        let mut config = config.cache.unwrap();
        config.signing_key = sign.then(|| path.to_str().unwrap().to_owned());
        Remote::new(
            config,
            &hirsel_pkg::package_store::Transport::online(),
            Default::default(),
            IDENTITY,
            &dir.join(name),
        )
        .unwrap()
        .unwrap()
    }
}

#[test]
fn checked_clone_cursor_refuses_remote_compilation_and_its_reconstruction() {
    use crate::code_admission::limits::local_admission_limits;
    use hirsel_core_ir::paired_work;
    let dir = tempfile::tempdir().unwrap();
    let (mut options, store, root) = recipe_build::clone_recipe(&dir, Backend::Llvm);
    let publication = Publication::open(IDENTITY, &store, root, &local_admission_limits()).unwrap();
    let module = publication
        .units
        .iter()
        .filter(|(id, _)| id.definition.to_string() == "core@1/core/$clone")
        .map(|(_, unit)| unit.unbound())
        .find(|m| paired_work::uses_cursors(m))
        .unwrap();
    assert!(!module.toolchain_cursors);
    // Even an otherwise compatible request cannot delegate cursor authority.
    let plan = Plan {
        target: options.target.clone(),
        profile: options.codegen,
        llvm: crate::tool_inputs::llvm_library().unwrap(),
        runtime: hirsel_mod::abi(),
        std: ContentHash([0; 32]),
        lent: vec![],
        entry: FuncId(0),
        entered: vec![],
        closed: true,
        teardown: options.store_teardown,
        bound: partition_bound(false),
    };
    let mut input = Evidence::default();
    encoding::write_compact(
        &mut input,
        &(
            &plan,
            &*module,
            &module.descriptor_revisions,
            DebugRows::of(&module),
        ),
    )
    .unwrap();
    let body = hirsel_zstd::encode(&input.0, 3).unwrap();
    let err = compile(IDENTITY, &[], &body).unwrap_err();
    assert_eq!(err.to_string(), "untrusted core work cursor");
    drop(module);

    let session = depot(dir.path());
    let producer = Arc::new(Producer {
        signer: session("writer", true),
        calls: AtomicUsize::new(0),
    });
    let remote = Arc::new(session("reader", false));
    remote.set_executor(producer.clone()).unwrap();
    options.remote = Some(remote);
    assert!(eligible(&options));
    let output = options.output.clone();
    let err = publication
        .assemble(&options, Default::default())
        .err()
        .expect("a cold cursor partition is not compiled locally under --remote");
    assert!(format!("{err:?}").contains("core cursors"), "{err:?}");
    assert!(!output.exists());
}

#[test]
fn ordinary_signed_release_is_a_remote_build_hit() {
    let dir = tempfile::tempdir().unwrap();
    RELEASE_JOBS.set(Some(1));
    for (i, bound) in [None, Some(128)].into_iter().enumerate() {
        RELEASE_PARTITION.set(bound);
        let root = dir.path().join(i.to_string());
        fs::create_dir(&root).unwrap();
        let session = depot(&root);
        let producer = Arc::new(Producer {
            signer: session("builder", true),
            calls: AtomicUsize::new(0),
        });
        let writer = Arc::new(session("writer", true));
        let (_, unit, record, held) = release(&root.join("writer-cas"), Some(writer.clone()));
        assert!(held.iter().all(|h| h.compiled));
        assert!(writer.finish_uploads());
        let reader = Arc::new(session("reader", false));
        reader.set_executor(producer.clone()).unwrap();
        RELEASE_LOWERED.set(0);
        let (_, read_unit, read, got) = release(&root.join("reader-cas"), Some(reader));
        assert_eq!(producer.calls.load(Ordering::SeqCst), 0);
        assert_eq!(RELEASE_LOWERED.get(), 0);
        assert!(got.iter().all(|h| !h.compiled));
        assert_eq!(
            pack(read_unit.parts, &read, &got).unwrap()[32..],
            pack(unit.parts, &record, &held).unwrap()[32..]
        );
    }
    RELEASE_PARTITION.set(None);
}

#[test]
fn fresh_builder_reproduces_release_and_a_second_caller_only_reads() {
    if let Ok(bound) = std::env::var(CHILD) {
        RELEASE_PARTITION.set(Some(bound.parse().unwrap()));
        RELEASE_JOBS.set(Some(2));
        let request = fs::read("request").unwrap();
        let result = build::compile(IDENTITY, &request).unwrap();
        let mut wrong = request.clone();
        wrong[44..76].fill(0);
        let err = build::compile(IDENTITY, &wrong).unwrap_err();
        assert!(err.to_string().contains("derived keys"), "{err}");
        fs::write("result", result).unwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let session = depot(dir.path());
    let producer = Arc::new(Producer {
        signer: session("writer", true),
        calls: AtomicUsize::new(0),
    });
    RELEASE_JOBS.set(Some(1));
    for (i, bound) in [None, Some(128)].into_iter().enumerate() {
        RELEASE_PARTITION.set(bound);
        let assemble = |name: &str, remote: bool| {
            let remote = remote.then(|| {
                let reader = Arc::new(session(name, false));
                reader.set_executor(producer.clone()).unwrap();
                reader
            });
            let cache = dir.path().join(format!("{name}-{i}"));
            let (options, unit, record, held) = release(&cache, remote.clone());
            let store = Store::cas(&cache).unwrap();
            let remote = remote.is_some();
            assert!(!held.is_empty());
            assert!(held.iter().all(|h| h.compiled != remote));
            assert_eq!(
                crate::remote::bind(&options, unit.parts) != unit.parts,
                remote
            );
            assert_eq!(store.get(unit.parts).unwrap().is_none(), remote);
            pack(unit.parts, &record, &held).unwrap()
        };
        RELEASE_LOWERED.set(0);
        let local = assemble("local", false);
        if bound.is_some() {
            assert!(RELEASE_LOWERED.replace(0) >= 2);
        }
        assert_eq!(local, assemble("remote", true));
        assert_eq!(producer.calls.load(Ordering::SeqCst), i + 1);
        assert_eq!(local, assemble("repeat", true));
        assert_eq!(producer.calls.load(Ordering::SeqCst), i + 1);
        assert_eq!(RELEASE_LOWERED.get(), 0);
    }
}

fn release(
    cache: &Path,
    remote: Option<Arc<Remote>>,
) -> (NativeOptions, ReleaseUnit, Parts, Vec<Held>) {
    let mut options = NativeOptions::development(
        IDENTITY,
        crate::host::HOST_TARGET.triple().to_owned(),
        PathBuf::new(),
        Link::Driver(PathBuf::new()),
        PathBuf::new(),
        cache.to_owned(),
    );
    options.backend = Backend::Llvm;
    options.codegen = CodegenProfile::Speed;
    options.remote = remote;
    let module = hirsel_core_ir::text::parse(&format!(
        "core v1
sig g0 = () -> (u64)
inst n0 = app@1/main/start [] []
inst n1 = lib@1/main/value [] []
fn f0 = n0 g0 {{
b0:
  step
  v0: u64 = call f1 g0 ()
  {chain}
  return v160
}}
fn f1 = n1 g0 {{
b0:
  v0: u64 = const 43
  return v0
}}
",
        chain = (1..=160)
            .map(|id| format!("v{id}: u64 = add v{}, v0\n  ", id - 1))
            .collect::<String>()
    ))
    .unwrap();
    let entry = module.identity(module.functions[0].instance);
    let std = crate::native::std_release::std_side(&BTreeMap::new(), &entry, None, &options, &[])
        .unwrap();
    let store = Store::cas(cache).unwrap();
    let spool = Spool::new(&store);
    let (unit, record, held) = emit_release_image(
        &entry,
        &[],
        &[],
        (module, FuncId(0)),
        &[],
        &options,
        hirsel_mod::abi(),
        &store,
        true,
        &std,
        None,
        &spool,
        None,
    )
    .unwrap();
    (options, unit, record, held)
}

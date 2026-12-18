use super::case_runs::case_request;
use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{Driver, Meter, native::Backend, native::NativeOptions, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::run_clean;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn core_ops_options(backend: Backend, dir: &Path) -> NativeOptions {
    let mut options = native_options(backend, dir);
    options.instance_limit = 64;
    options
}

fn runtime_source(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(format!("core/front/runtime/{name}.hirsel"))).unwrap()
}

fn build(
    backend: Backend,
    dir: &Path,
    source: &str,
    configure: impl FnOnce(&mut NativeOptions),
) -> PathBuf {
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(case_request(source, dir), &mut Meter::new(false))
        .unwrap();
    let mut options = native_options(backend, dir);
    configure(&mut options);
    product
        .build(&DefPath::from_full("app@1/main/main").unwrap(), &options)
        .unwrap_or_else(|e| panic!("{e:?}"))
        .executable
}

fn core_runtime(backend: Backend, name: &str, root_limit: u64, grants: u64, exit: i32) {
    let dir = tempfile::tempdir().unwrap();
    let executable = build(backend, dir.path(), &runtime_source(name), |o| {
        o.instance_limit = 64;
        o.root_limit = root_limit;
        o.grant_mask = grants;
    });
    let output = Command::new(executable).output().unwrap();
    assert_eq!(output.status.code(), Some(exit), "{name}: {output:?}");
    assert!(output.stdout.is_empty(), "{name}: {output:?}");
    if exit == 101 {
        assert!(output.stderr.starts_with(b"Bounds"), "{name}: {output:?}");
    } else {
        assert!(output.stderr.is_empty(), "{name}: {output:?}");
    }
}

fn core_operations(backend: Backend) {
    for (name, root_limit, grants, exit) in [
        ("core-channel-fifo", 1_048_576, 0, 0),
        ("core-channel-full-closed", 1_048_576, 0, 0),
        ("core-channel-capacity", 380, 0, 0),
        ("core-channel-zero-bounds", 1_048_576, 0, 101),
        ("core-spawn-scalar", 1_048_576, 1 << 9, 0),
        ("core-spawn-unit", 1_048_576, 1 << 9, 0),
        ("core-spawn-aggregate", 1_048_576, 1 << 9, 0),
        ("core-spawn-capacity", 647, 1 << 9, 0),
        ("core-join-failed", 1_048_576, 1 << 9, 0),
        ("core-cancel-check", 1_048_576, 1 << 9, 0),
        ("core-helper-root-refund", 1_048_576, 1 << 9, 0),
        ("core-arc-share-refund", 1_048_576, 1 << 9, 0),
        ("core-arc-pending-refund", 1_048_576, 1 << 9, 0),
    ] {
        core_runtime(backend, name, root_limit, grants, exit);
    }
}

#[test]
#[ignore = "explicit native integration target"]
fn core_operations_cranelift() {
    core_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn core_operations_llvm() {
    core_operations(Backend::Llvm);
}

fn counted_operations(backend: Backend) {
    for (name, room) in [
        ("counted-box-u64", 8),
        ("counted-box-unit", 0),
        ("counted-box-refusal", 7 + 32),
        ("counted-box-bound-zero", 1000),
        ("counted-channel-resource-refusal", 71 + 32),
        ("counted-box-resource-refusal", 55 + 32),
        ("counted-rc-unwrap", 16),
        ("counted-rc-boxed-refusal", 31 + 32),
        ("counted-rc-box", 24),
        ("counted-arc-unwrap", 16),
        ("counted-arc-boxed-refusal", 31 + 32),
        ("counted-arc-box", 24),
    ] {
        core_runtime(backend, name, 288 + room, 0, 0);
    }
}

#[test]
#[ignore = "explicit native integration target"]
fn counted_operations_cranelift() {
    counted_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn counted_operations_llvm() {
    counted_operations(Backend::Llvm);
}

fn args_operations(backend: Backend, len_only: bool) {
    for (name, argv) in [
        ("args-len", vec![]),
        ("args-empty", vec![]),
        ("args-values", vec!["word", "beta", ""]),
    ] {
        if (name == "args-len") != len_only {
            continue;
        }
        let dir = tempfile::tempdir().unwrap();
        let executable = build(backend, dir.path(), &runtime_source(name), |o| {
            o.instance_limit = 64
        });
        let result = Command::new(executable).args(argv).output().unwrap();
        assert_eq!(
            result.status.code(),
            Some(0),
            "{name}: {:?}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            result.stdout.is_empty() && result.stderr.is_empty(),
            "{name}"
        );
    }
}

#[test]
#[ignore = "explicit native provider target, after args exports and engine rows land"]
fn args_len_cranelift() {
    args_operations(Backend::Cranelift, true);
}
#[test]
#[ignore = "explicit native provider target, after args exports and engine rows land"]
fn args_len_llvm() {
    args_operations(Backend::Llvm, true);
}
#[test]
#[ignore = "explicit native provider target, after args exports and engine rows land"]
fn args_values_cranelift() {
    args_operations(Backend::Cranelift, false);
}
#[test]
#[ignore = "explicit native provider target, after args exports and engine rows land"]
fn args_values_llvm() {
    args_operations(Backend::Llvm, false);
}

fn stream_operations(backend: Backend) {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};
    use std::process::Stdio;
    for (name, argv, stdout, stderr, closed, mask) in [
        ("streams", vec![], "out", "err", 0, (1 << 4) | (1 << 5)),
        (
            "args-print",
            vec!["alpha", "beta", ""],
            "alphabeta",
            "",
            0,
            1 << 4,
        ),
        ("stdout-closed", vec![], "", "", 1, 1 << 4),
        ("stderr-closed", vec![], "", "", 2, 1 << 5),
        ("stdout-line", vec![], "hi\n", "", 0, 1 << 4),
        ("stderr-line", vec![], "", "hi\n", 0, 1 << 5),
        ("stdout-cancel", vec![], "", "", 0, (1 << 4) | (1 << 9)),
        ("stderr-cancel", vec![], "", "", 0, (1 << 5) | (1 << 9)),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let executable = build(backend, dir.path(), &runtime_source(name), |o| {
            o.instance_limit = 64;
            o.grant_mask = mask;
        });
        let mut command = Command::new(executable);
        command.args(argv);
        if closed != 0 {
            let (writer, reader) = UnixStream::pair().unwrap();
            drop(reader);
            let fd: OwnedFd = writer.into();
            if closed == 1 {
                command.stdout(Stdio::from(fd));
            } else {
                command.stderr(Stdio::from(fd));
            }
        }
        let output = command.output().unwrap();
        assert_eq!(
            output.status.code(),
            Some(0),
            "{name}: {:?}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, stdout.as_bytes(), "{name}");
        assert_eq!(output.stderr, stderr.as_bytes(), "{name}");
    }
}
#[test]
#[ignore = "explicit native integration target"]
fn stream_operations_cranelift() {
    stream_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn stream_operations_llvm() {
    stream_operations(Backend::Llvm);
}

fn stdout_line_alloc(backend: Backend) {
    let dir = tempfile::tempdir().unwrap();
    let executable = build(
        backend,
        dir.path(),
        &runtime_source("stdout-line-alloc"),
        |o| {
            o.instance_limit = 64;
            o.root_limit = 288 + 296 + 32 + 16;
            o.grant_mask = (1 << 4) | (1 << 9);
        },
    );
    let output = Command::new(executable).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"abcdefgh\n");
    assert!(output.stderr.is_empty());
}
#[test]
#[ignore = "explicit native integration target"]
fn stdout_line_alloc_cranelift() {
    stdout_line_alloc(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn stdout_line_alloc_llvm() {
    stdout_line_alloc(Backend::Llvm);
}

fn stdout_line_tasks(backend: Backend) {
    let dir = tempfile::tempdir().unwrap();
    let executable = build(
        backend,
        dir.path(),
        &runtime_source("stdout-line-tasks"),
        |o| {
            o.instance_limit = 64;
            o.grant_mask = (1 << 4) | (1 << 9);
        },
    );
    let output = Command::new(executable).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.ends_with('\n'), "{text:?}");
    let mut first = 0usize;
    let mut second = 0usize;
    for line in text[..text.len() - 1].split('\n') {
        match line {
            "aaaa" => first += 1,
            "bbbb" => second += 1,
            other => panic!("line {other:?} is not whole"),
        }
    }
    assert_eq!((first, second), (1000, 1000));
}
#[test]
#[ignore = "explicit native integration target"]
fn stdout_line_tasks_cranelift() {
    stdout_line_tasks(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn stdout_line_tasks_llvm() {
    stdout_line_tasks(Backend::Llvm);
}

fn finalizer_cancel(backend: Backend, optimize: bool) {
    let dir = tempfile::tempdir().unwrap();
    let executable = build(
        backend,
        dir.path(),
        include_str!("finalizer_cancel.hirsel"),
        |o| {
            o.instance_limit = 64;
            o.codegen = hirsel_core_ids::CodegenProfile::native_default(optimize);
            o.grant_mask = ["Clock", "Stdout", "Tasks"]
                .into_iter()
                .fold(0, |mask, kind| {
                    mask | 1 << hirsel_pkg::grant::kind(kind).unwrap()
                });
        },
    );
    let output = Command::new(executable).output().unwrap();
    assert_eq!(
        (output.status.code(), output.stdout.as_slice()),
        (Some(0), b"BDJ".as_slice()),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn finalizer_cancel_cranelift() {
    finalizer_cancel(Backend::Cranelift, false);
}
#[test]
#[ignore = "explicit native integration target"]
fn finalizer_cancel_llvm() {
    finalizer_cancel(Backend::Llvm, false);
}
#[test]
#[ignore = "explicit native integration target"]
fn finalizer_cancel_llvm_release() {
    finalizer_cancel(Backend::Llvm, true);
}

fn clone_body_operations(backend: Backend) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let source = "pub fn main() -> Result[(),Exit] { if list.proof_clone_run()==522u64 { Ok(()) } else { Error(Exit(status:1)) } }\n";
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let module = request.inputs.packages[1]
        .sources
        .iter_mut()
        .find(|s| s.modules == ["list"])
        .unwrap();
    let mut text = std::fs::read_to_string(&module.file).unwrap();
    text.push_str(
        r#"
pub type ProofCopy[T] { xs: List[T], n: u64 }
clone[T](p: ProofCopy[T]) { ProofCopy(xs: clone(p.xs), n: p.n + 1) }
pub fn proof_clone_run() -> u64 {
    let mut xs: List[u64] = with_capacity(2)
    push(mut xs, 7)
    push(mut xs, 9)
    let p = ProofCopy(xs: take xs, n: 4)
    let q: ProofCopy[u64] = clone(p)
    q.n * 100 + len(q.xs) * 10 + len(p.xs)
}
"#,
    );
    module.file = dir.path().join("list.hirsel");
    std::fs::write(&module.file, text).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut options = native_options(backend, dir.path());
    options.instance_limit = 64;
    let built = product.build(&entry, &options).unwrap();
    let output = Command::new(built.executable).output().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn clone_body_cranelift() {
    clone_body_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn clone_body_llvm() {
    clone_body_operations(Backend::Llvm);
}

fn string_carrier_operations(backend: Backend) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let source = r#"scoped type BytesHolder { value:View[Bytes] }
fn stored(b:Bytes)->BytesHolder in b { BytesHolder(value:string.as_bytes(string.proof_view(b))) }
fn forwarded(b:Bytes)->BytesHolder in b { stored(b) }
pub fn main() -> Result[(),Exit] {
        let empty = string.new()
        if string.byte_len(empty)!=0u64 { return Error(Exit(status:1)) }
        let borrowed = string.proof_view(string.as_bytes("abc"))
        if string.byte_len(borrowed)!=3u64 { return Error(Exit(status:2)) }
        let bs = string.as_bytes(borrowed)
        if list.len(bs)!=3u64 || bs[1]!=b'b' { return Error(Exit(status:3)) }
        if string.proof_moves()!=4u64 { return Error(Exit(status:4)) }
        let buffer:Bytes = list.with_capacity(4)
        let holder = forwarded(buffer)
        if list.capacity(holder.value)!=4u64 || list.len(holder.value)!=0u64 { return Error(Exit(status:6)) }
        let a = unique.new()
        let b = unique.new()
        if a==b { return Error(Exit(status:5)) }
        Ok(())
    }"#;
    let mut request = source_request(source, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let module = request.inputs.packages[1]
        .sources
        .iter_mut()
        .find(|s| s.modules == ["string"])
        .unwrap();
    let mut text = std::fs::read_to_string(&module.file).unwrap();
    text.push_str(
        r#"
pub fn proof_view(b:Bytes) -> View[String] in b { view_string(b) }
pub fn proof_moves() -> u64 {
    let b:Bytes = list.with_capacity(4)
    let s = of_bytes(take b)
    if string.byte_len(s)!=0u64 { return 0u64 }
    let back = to_bytes(take s)
    list.capacity(back)
}
"#,
    );
    module.file = dir.path().join("string.hirsel");
    std::fs::write(&module.file, text).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let mut options = native_options(backend, dir.path());
    options.root_limit = 296;
    let built = product.build(&entry, &options).unwrap_or_else(|error| {
        panic!(
            "{error:?}\n{}",
            hirsel_core_ir::text::print(product.demand(&entry).unwrap().ir().unwrap())
        )
    });
    run_clean(&built.executable, 0);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_carrier_operations_cranelift() {
    string_carrier_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn string_carrier_operations_llvm() {
    string_carrier_operations(Backend::Llvm);
}

fn bodied_core_operations(backend: Backend) {
    let dir = tempfile::tempdir().unwrap();
    let source = "pub fn main(a:Args) -> Result[(),Exit] { if args.echo(args.len(a))==42u64 && args.echo(7u8)==7u8 { Ok(()) } else { Error(Exit(status:1)) } }";
    let mut request = source_request(source, dir.path());
    let file = dir.path().join("args.hirsel");
    std::fs::write(
        &file,
        "pub fn len(a:Args) -> u64 { 42u64 }\npub fn echo[T:plain](take x:T) -> T { x }\n",
    )
    .unwrap();
    request.inputs.packages[1]
        .sources
        .push(hirsel_core_resolve::ModuleSource {
            package_path: None,
            foreign: None,
            captured: None,
            file,
            modules: vec!["args".into()],
            signatures: true,
        });
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let options = native_options(backend, dir.path());
    let built = product.build(&entry, &options).unwrap();
    run_clean(&built.executable, 0);
}
#[test]
#[ignore = "explicit native integration target"]
fn bodied_core_operations_cranelift() {
    bodied_core_operations(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn bodied_core_operations_llvm() {
    bodied_core_operations(Backend::Llvm);
}
fn body_case(backend: Backend, source: &str, grants: u64) {
    let dir = tempfile::tempdir().unwrap();
    run_clean(
        &build(backend, dir.path(), source, |o| o.grant_mask = grants),
        0,
    );
}

#[test]
#[ignore = "explicit native integration target"]
fn causes_iteration_kind_cranelift() {
    body_case(
        Backend::Cranelift,
        include_str!("../../../../core/front/cases/body/causes-kind.hirsel"),
        1 << 9,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn causes_iteration_kind_llvm() {
    body_case(
        Backend::Llvm,
        include_str!("../../../../core/front/cases/body/causes-kind.hirsel"),
        1 << 9,
    );
}

fn stream_partial_progress(backend: Backend) {
    use std::io::Read;
    use std::os::{fd::OwnedFd, unix::net::UnixStream};
    use std::process::Stdio;
    let dir = tempfile::tempdir().unwrap();
    let payload = "x".repeat(1_048_576);
    let source = format!(
        "pub fn main(out:Stdout) -> Result[(),Exit] {{ match stdout.write(out,\"{payload}\") {{ Ok(()) => Error(Exit(status:1)), Error(e) => if e.written==0u64 || e.written>=1048576u64 {{ Error(Exit(status:2)) }} else {{ match e.error {{ Closed => Ok(()), _ => Error(Exit(status:3)) }} }} }} }}"
    );
    let executable = build(backend, dir.path(), &source, |o| {
        o.grant_mask = 1 << 4;
        o.root_limit = 288;
    });
    let (writer, mut reader) = UnixStream::pair().unwrap();
    let reading = std::thread::spawn(move || {
        let mut byte = [0];
        assert_eq!(reader.read(&mut byte).unwrap(), 1);
        assert_eq!(byte, [b'x']);
    });
    let fd: OwnedFd = writer.into();
    let output = Command::new(executable)
        .stdout(Stdio::from(fd))
        .output()
        .unwrap();
    reading.join().unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
}
#[test]
#[ignore = "explicit native integration target"]
fn stream_partial_progress_cranelift() {
    stream_partial_progress(Backend::Cranelift);
}
#[test]
#[ignore = "explicit native integration target"]
fn stream_partial_progress_llvm() {
    stream_partial_progress(Backend::Llvm);
}
#[test]
#[ignore = "explicit native integration target"]
fn aggregate_constants_cranelift() {
    body_case(
        Backend::Cranelift,
        include_str!("../../../../core/front/cases/body/constant-aggregates.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn aggregate_constants_llvm() {
    body_case(
        Backend::Llvm,
        include_str!("../../../../core/front/cases/body/constant-aggregates.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_private_arrays_cranelift() {
    body_case(
        Backend::Cranelift,
        include_str!("../../../../core/front/cases/body/span-private-array.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_private_arrays_llvm() {
    body_case(
        Backend::Llvm,
        include_str!("../../../../core/front/cases/body/span-private-array.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_escaping_cranelift() {
    body_case(
        Backend::Cranelift,
        include_str!("../../../../core/front/cases/body/packed-escaping.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_escaping_llvm() {
    body_case(
        Backend::Llvm,
        include_str!("../../../../core/front/cases/body/packed-escaping.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_private_variants_cranelift() {
    body_case(
        Backend::Cranelift,
        include_str!("../../../../core/front/cases/body/span-private-variant.hirsel"),
        0,
    );
}
#[test]
#[ignore = "explicit native integration target"]
fn packed_private_variants_llvm() {
    body_case(
        Backend::Llvm,
        include_str!("../../../../core/front/cases/body/span-private-variant.hirsel"),
        0,
    );
}

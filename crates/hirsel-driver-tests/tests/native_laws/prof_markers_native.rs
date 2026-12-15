#[test]
fn marker_fields_guards_and_argument_effects_follow_the_library() {
    const SOURCE: &str = r#"
type State {
    serial: prof.Word,
    linked: prof.Word,
    live: u64,
}

type Reply = Answer(u64, prof.Word) | Missing

type PlainReply = AnswerPlain(u64) | MissingPlain

// This body has no explicit dependency on Word.
fn selected() -> u64 noalloc {
    if prof.enabled() { 1u64 } else { 0u64 }
}

fn effect(mut state: State) -> u64 noalloc {
    state.live += 1u64
    state.live
}

fn observe[T: plain](item: T, mut state: State) noalloc {
    prof.count(10u64, 6u64, effect(mut state), 1u64)
    if prof.enabled() {
        state.serial = prof.word(prof.value(state.serial) + 3u64)
        for id in prof.value(state.linked) .. prof.value(state.serial) {
            prof.mark(10u64, 1u64, 5u64, id, 1u64, 64u64, 1u64)
            prof.link(1u64, id, 5u64, 8u64)
            prof.unit_state(id, 1u64, 0u64, 3u64)
            state.live += 1u64
        }
        state.linked = state.serial
    }
}

pub fn main() -> Result[(), Exit] waits {
    let mut state = State(serial: prof.word(0u64), linked: prof.word(0u64), live: 0u64)
    observe(9u64, mut state)
    let reply: Reply = Answer(state.live, state.linked)
    let Answer(n, key) = reply else { return Error(Exit(status: 4)) }
    if prof.enabled() {
        if selected() != 1u64 || n != 4u64 || prof.value(key) != 3u64 || bytes[prof.Word] != 8u64 || bytes[State] != 24u64 {
            return Error(Exit(status: 5))
        }
        return Error(Exit(status: 7))
    } else {
        if selected() != 0u64 || n != 1u64 || bytes[prof.Word] != 0u64 || bytes[State] != 8u64 || bytes[Reply] != bytes[PlainReply] {
            return Error(Exit(status: 6))
        }
    }
    Ok(())
}
"#;
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut driver = Driver::new(hirsel_compiler_id::IDENTITY);
    for profiling in [false, true, false] {
        let mut request = object_request(SOURCE, dir.path(), "store");
        request.capture_for_build(profiling).unwrap();
        let product = driver.check(request, &mut Meter::new(false)).unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);
        for backend in [Backend::Cranelift, Backend::Llvm] {
            let mut options = standalone_options(backend, dir.path());
            options.profiling = profiling;
            if profiling {
                options.runtime =
                    root.join(std::env::var_os("HIRSEL_CORE_RT_PROF_ARCHIVE").unwrap());
            }
            let built = product.build(&entry, &options).unwrap();
            let status = Command::new(built.executable).status().unwrap();
            assert_eq!(
                status.code(),
                Some(if profiling { 7 } else { 0 }),
                "{backend:?}"
            );
        }
    }
}

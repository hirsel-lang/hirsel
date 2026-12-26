# Foreign code and ecosystem layers

Hirsel has no `unsafe` block and no raw `syscall()` escape hatch in source code. Allowing ambient native pointers or unchecked syscalls inside ordinary modules would break four guarantees the rest of the system relies on: explicit capabilities (`CAP-1`), logical `bound bytes` and `bound steps` limits, deterministic replay (`SEM-8`), and Lean 4 ownership soundness.

To keep those guarantees intact while still letting you call existing C, C++, and Rust libraries when needed, Hirsel divides its ecosystem into four explicit layers behind one package format (`.hpkg`) and one `Foreign[I]` capability boundary.

## The four ecosystem layers

| Layer | Mechanism | Memory & step bounds | Replay (`SEM-8`) | Trust & status |
| --- | --- | --- | --- | --- |
| 1. Pure Hirsel packages | Standard `.hpkg` (`authority: [...]`) | Full (`bound bytes` / `bound steps`) | Yes | Verified by compiler & `hirsel audit`; shipped |
| 2. Audited `core` / `std` | Toolchain host primitives (`Net`, `Dir`, `Secret[T]`, TLS, crypto) | Full (with `std.sim` twins) | Yes | Audited in toolchain; shipped |
| 3. Wasm-contained `Foreign` | `Wasm` sandboxed `.wasm` module, AOT-compiled to native code (`FFI-10` to `FFI-16`) | Linear memory → `bound bytes`; fuel → `bound steps` | Yes | Zero OS access; supported on x86-64 and AArch64 Linux and Apple Silicon macOS; iOS refused |
| 4. Audited native `Foreign` | SHA-256-pinned static archive (`FFI-1` to `FFI-9`) | Trusted (unchecked inside native code) | **Refused (`FFI-8`)** | Full process trust; explicit `--grant Foreign=D`; shipped |

A fifth layer, OS-sandboxed `worker` containment (a separate helper process with Landlock/seccomp for GPU or kernel drivers, plus an opt-in recordable provider contract), is specified in the [Foreign specification](/docs/spec/foreign/) as deferred future work. It is not built yet.

## Pure Hirsel first (`std`, Store, and protocol stacks)

Hirsel keeps its entire standard library, embedded B+tree database (`store@1`), and reactive `runner@1` in pure Hirsel with zero `Foreign` grants. The same holds for [`hirsel.ai/h2`](/blog/http2/), [`hirsel.ai/datastar`](/blog/datastar-over-sse/), and all 14 packages of the [`realtime`](/blog/realtime-media/) media stack (RTP, SRTP, DTLS 1.2, ICE, TURN, QUIC, WebTransport, MoQ, and the WebRTC SFU).

Writing a library in pure Hirsel gives every consumer deterministic simulation (`std.sim`), capability auditing (`authority: []`), bounded memory, and Wasm32 portability out of the box. Reserve `Foreign` for existing C, C++, or Rust codecs, parsers, and system SDKs that are impractical to port.

## Sandboxed WebAssembly `Foreign` (`FFI-10` to `FFI-16`)

For pure-compute C, C++, or Rust libraries (`libpng`, `pdfium`, `tree-sitter`, media or compression libraries), you do not have to hand the whole process to an unaudited static archive. Compile the library to a core WebAssembly module — sandboxed WebAssembly (Wasm) — and bind it with `Wasm` in `hirsel.hdata`. At `hirsel build` the compiler ahead-of-time compiles that Wasm module to native machine code and embeds the compiled artifact in your binary's native code section; there is no runtime JIT and no Wasm interpreter:

```hdata
foreign: Some([
    ("native", Wasm(
        symbols: "hpng_",
        file: "native/png.wasm",
        sha256: "<64 lower-case hex digits>",
    )),
]),
```

Every contained export takes `Foreign[I]` and returns `Result[T, foreign.GuestStop]`.
Only `T` crosses the Wasm boundary. A checked host callback returning `R` always
replies on success. A callback returning `Result[R, foreign.Request]` can
also end the invocation after completing its update.

For example, bind the guest's import to this callback in the host module.

```hirsel
pub type Tally { n: u64 }

pub fn add(mut s: Tally, mut m: foreign.GuestMemory, x: u64) -> Result[u64, foreign.Request] {
    s.n = s.n + x
    if s.n >= 20 {
        Error(RequestExit(7u32))
    } else {
        Ok(s.n)
    }
}
```

Suppose `native.push` calls that import with its last argument. The caller
can inspect both the exit code and the updated tally.

```hirsel
fn check(f: Foreign[api.Acc]) {
    let mut s = host.Tally(n: 12)
    match native.push(f, mut s, 9) {
        Error(RequestedExit(code)) => assert(code == 7 && s.n == 21),
        Ok(_) | Error(Unreachable | MemoryOutOfBounds | TableOutOfBounds | IndirectCallToNull | BadSignature | IntegerOverflow | IntegerDivisionByZero | BadConversionToInteger | StackOverflow | RequestedTrap) => fail("expected a requested exit"),
    }
}
```

A separate interface with no host state can own handles. An explicit release
can propagate a guest stop unchanged.

```hirsel
fn close(f: Foreign[api.Pool], p: foreign.Ptr[api.Cell]) -> Result[(), foreign.GuestStop] {
    native.free(f, p)
}
```

A finalizer that must fail on a stopped release can use
`result.unwrap(native.free(o.f, o.p))`. Mechanical release quietly consumes
an orphan. The compiler and runtime enforce containment at four checkpoints:

1. Before compiling or linking, `FFI-11` checks the raw SHA-256 pin and verifies a core Wasm module (not a component). It validates the module against Hirsel's fixed admitted Wasm feature set (WebAssembly 2.0 core, tail calls and extended constants; refusing Wasm threads, multi-memory, 64-bit memory, relaxed SIMD, GC and the other extensions), requires an exported `memory`, checks each import against its statically bound Hirsel callback, and matches every export against the `hirsel_abi` custom section and symbol prefix.
2. Under `FFI-13`, each task gets its own Wasmtime (48 LTS) `Store` per interface on first call, and contained handles are never `send`. Linear memory and tables charge against the caller's `bound bytes` (or root limit); Wasmtime fuel (16 fuel units per step) charges against `bound steps`.
3. `FFI-15` ahead-of-time compiles the `.wasm` module for the target CPU baseline and embeds the compiled artifact in the binary. The runtime loads it without creating writable executable pages.
4. `FFI-14` keeps `cranelift_nan_canonicalization` enabled to canonicalize floating-point NaNs under `SEM-2`. With no clock, threads, or OS access, programs reaching only contained `Foreign` modules remain eligible for recording on recording-capable runtimes.

> Timing side channels are outside the containment guarantee (`FFI-10`). A contained module shares the host process with your program's memory and `Secret[T]` values, even though it cannot address them directly and Cranelift's heap Spectre mitigations remain on. Do not load untrusted contained modules into the same process as sensitive secrets.

## Audited native `Foreign` (`FFI-1` to `FFI-9`)

When a library needs direct native performance or host OS calls, such as [`hirsel-lang/sqlite`](https://github.com/hirsel-lang/sqlite) or the AV1, Opus, and H.264 bindings in [`hirsel-lang/codecs`](/gallery/#codecs), bind a static archive per target triple in `hirsel.hdata` and expose a safe wrapper package.

Three enforcement gates keep native FFI visible from manifest to launch:

1. Any workspace depending on a package that reaches native code must declare `authority: [Foreign]` on that dependency row, or `hirsel check` and `hirsel audit` refuse the build.
2. Before the compiler links an object, `FFI-3` verifies the archive's SHA-256 pin, rejects disallowed ELF or Mach-O features (executable stacks, `IFUNC`, `STB_GNU_UNIQUE`), requires every global or weak symbol to start with the declared prefix, checks `.hirsel_abi` against reached headers, verifies zero symbol collisions, and refuses undeclared system library imports. On macOS a row may also list the symbols it imports from a dynamic library in your own app bundle (`bundle`, [bundle libraries](/docs/spec/foreign/#ffi-3-archives-are-admitted-by-their-pin-before-linking)); that library is your trusted code and the loader runs its initializers at start, before any grant is checked.
3. No native foreign code executes unless the operator passes `--grant Foreign=D` at launch (`FFI-4`). Before program code starts, the launcher prints a `foreign:` line to `stderr` listing every admitted archive pin and thread mode.

### Recording refusal (`FFI-8`)

Native archive code is trusted and unchecked: Hirsel cannot observe its syscalls, memory writes, or hidden threads. The [standalone recording entry](recording.md#recording-builds) therefore refuses to record a test that can reach a native module, and any other program with foreign code. A test that reaches only contained modules records and replays: the replay runs the guest again. On other recording-capable runtimes the following rules apply when the root reaches native code.

- `hirsel tape replay` exits 2 before building or executing native code.
- `hirsel test --all --replay` fails each native-foreign test individually.
- `hirsel test --all --laws` runs native-foreign tests in the ordinary build and marks them unobserved.
- `PROG-4` never caches or reuses a passing test verdict for any test that reaches native foreign code.

For the normative rules covering handles, loans, pinned threads (`Own` / `Initial`), and ABI headers (`hirsel inspect --foreign-header` and `hirsel inspect --foreign-abi`), read the [Foreign specification](/docs/spec/foreign/).

# Direct shells

On both Linux architectures, Network and Sim use the same bare Hirsel runtime. The
startup table in `tools/target-shell/shell.bzl` selects 157 or 201 entries.
The protected entry denies calls while the qualification list is empty.

For an InstalledExec grant, `//tools/target-shell:sim-exec-shells` links the
host runtime on both Linux architectures. It uses the same 201 functions
as Sim. A separate read-only pointer immediately after the function table
binds `hirsel_core_os_exec_ops` to the host loader. Use the ordinary Sim
shell for programs without an Exec grant.

## Linux

The native build takes a new output directory and a bootstrap Hirsel CLI.
It requires Linux x86-64, GNU binutils, a C compiler and LLD. Set
`LLD_DIR` to the directory containing `ld.lld` if needed.

```sh
shells=runtime/hirsel-direct-shells
"$shells/build.sh" "$out" "$cli"
"$shells/tests/dispatch.sh" "$out"
"$shells/tests/observation.sh" "$out"
"$shells/tests/tls.sh" "$out"
"$shells/tests/linkage.sh" "$out"
```

The TLS test connects a Hirsel client and server in separate processes for
X25519 and X25519MLKEM768. It then tests both roles against the external
[interop oracle](tests/peer/main.c). Only this oracle needs OpenSSL 3
development files. It shares the runtime's ML-KEM implementation.

From a scratch copy of the checkout, run `tests/stage.sh "$out" "$cli"`
with a current compiler to bind the Sim shell, then `tests/http.sh "$out"`
with `HIRSEL_CONFIG_PROJECTIONS` set to the configuration export. The latter
selects 20 simulated and two live TCP laws and requires uncached execution.

## Logical charge reports

For `--logical-charge-report FILE`, call
`uint8_t hirsel_core_write_memory_report(const char *path)` on the launching
thread after the run. Pass a NUL-terminated path. It creates or truncates
the file and returns 0 on success or 105 on failure. Preserve a nonzero run
status. The same bytes are available from
`const uint8_t *hirsel_core_memory_report(size_t *len)` until the next run
finishes on that thread.

The JSON object has `observation_mode: true`, `metric_version: 2`,
`peak_root_reserved_bytes`, `charged_bytes`, `peak_charged_bytes`,
`retained_bytes`, `peak_retained_bytes` and `phases`. Each phase has a string
`name` and the same four charged and retained fields. All byte counts are
unsigned 64-bit integers. Retention counts live task allocation requests
across the run, excluding unused budgets, stacks, allocator padding and
report buffers. Phase peaks cover the interval since the last checkpoint.

Leave `HIRSEL_LOGICAL_CHARGE_MARK` unset for ordinary reports. Set it at
execution to `main` or to a decimal spawn byte bound such as `33554432`.
The selected task's first successful explicit cancellation check records
`subscribed`. An otherwise successful run returns 105 for an invalid
selector, a missing or repeated check, or a spawn selector matching
anything other than one successful spawn.

## Linux ARM64

For Linux ARM64 pass `aarch64` after the CLI in the build command and after
the output directory in the four checks. The TLS check also takes the
absolute path of the native peer executable as its last argument. The cross
toolchain uses `aarch64-linux-gnu-gcc` and `qemu-aarch64-static` with
`/usr/aarch64-linux-gnu` as its sysroot.

## Darwin ARM64

Use the native builder from the Linux build above, a current Hirsel compiler
and an arm64 macOS 26 libSystem text stub. The cross-link needs LLVM tools
and `ld64.lld-21`.

```sh
(cd compiler && "$cli" build hirsel-compiler -o shell-compiler)
"$shells/darwin.sh" "$out/mac" "$out/rt-build" compiler/shell-compiler "$sdk"
```

The compiler emits one Mach-O branch and relocation per slot. Each archive
contains those veneers and the four bare Hirsel objects. The cross-link
checks the complete export list, resolves the scoped HKDF program and
checks both images for libSystem-only imports. Execution requires macOS.

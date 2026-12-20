# Direct shells

On both Linux architectures, Network and Sim use the same bare Hirsel runtime. The
startup table in `tools/target-shell/shell.bzl` selects 148 or 182 entries.
The protected entry denies calls while the qualification list is empty.

For an InstalledExec grant, `//tools/target-shell:sim-exec-shells` links the
host runtime on both Linux architectures. It uses the same 182 functions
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
"$shells/tests/tls.sh" "$out"
"$shells/tests/linkage.sh" "$out"
```

Only the external TLS 1.3 peer needs OpenSSL 3 development files. The peer
uses the same ML-KEM implementation. The endpoint runs in a separate
process and exchanges handshake and application records in both roles.

From a scratch copy of the checkout, run `tests/stage.sh "$out" "$cli"`
with a current compiler to bind the Sim shell, then `tests/http.sh "$out"`
with `HIRSEL_CONFIG_PROJECTIONS` set to the configuration export. The latter
selects 20 simulated and two live TCP laws and requires uncached execution.

For Linux ARM64 pass `aarch64` after the CLI in the build command and after
the output directory in the three checks. The TLS check also takes the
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

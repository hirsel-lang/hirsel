# Prepared launcher shell

Build the shell with a native `hirsel-runtime-build` that supports writable
runtime globals and two-word C returns. Run from this directory.

```sh
bash build.sh /path/to/rt-build linux-x86_64 /path/to/output
bash tests/verify.sh /path/to/rt-build /path/to/staged/hirsel /path/to/scratch
```

The first command emits the object, entry object and unbound shell. Do not
execute the shell before binding. Linux builds use GNU binutils for the target.
The Darwin inspection link uses Clang and `LD64` (default `ld64.lld-21`).
SDK symbols are resolved only on a native link. The ARM entry placeholders
are literal addresses. The x86 binder uses a pool immediate and a rel32 jump.

The second command takes a trusted prepared x86-64 ELF and its sibling
toolchain. The test extractor verifies the 35 jumps against the source table,
restores the compiler's trap slots, and passes the code, pool and identity to
the repository's Hirsel ELF binder. No code from the old launcher enters the
shell. The test toolchain contains just the core program shell, descriptor,
schema and standard library inputs. Verification runs the bound CLI, compares
all three tables to linked symbols in compiler order, and calls the Linux
objects from independent Hirsel and C consumers. Exit 77 from the QEMU
consumer means the kernel interface required for the positive path is
unavailable. The ARM run needs an emulator with Linux openat2 support and
target executables for the child fixtures to test process execution.

The slots use the Direct ABI from `tools/self-hosting/prepared_link.hirsel`.
Each function returns two machine words for the scalar value and fault.
Aggregate results use an explicit output address first. Mutable operands
precede ordinary operands. The boot call runs once before the Direct entry.
Only the private single-threaded launcher may access the view and lease tables.

An archive-backed launcher takes a fourth argument to `build.sh` on Linux
x86-64, the absolute path of the unified runtime archive. The shell
then uses the archive's byte comparator and static system startup.
`headers.ld` leaves space before the first ELF note for the binder's
two additional program headers. The [kit inspection](../../tools/self-hosting/inspect_kit.sh)
checks the launcher table in the final CLI against the linked symbols.

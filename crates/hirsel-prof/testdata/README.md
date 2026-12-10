# Saved profile PCs

- `llvm-inline.debug` is the detached DWARF from the LLVM profile fixture
  in the 2026-11-28 profiling audit. The inline ranges at `0xe8460` and
  `0xe8504` have empty names and refer to `hot` and `cold` abstract DIEs.
- `libc-ifunc.elf` is an x86-64 test image with a zero-filled executable
  section, the saved glibc build ID, and a GNU debuglink. Its detached file
  keeps only the original build ID and the two local text symbols from
  glibc build `8cebda42d140fc2b09639f8b13a5d5f2e617ef09`. The executable
  section contains no glibc code. The saved paired capture sampled
  `0x18891d` in `__memcmp_avx2_movbe` and `0x189024` in
  `__memmove_avx_unaligned_erms`, which aliases `__memcpy_avx_unaligned_erms`.
- `iplt.elf` is an x86-64 static PIE linked with LLD. The call at `0x12c0`
  enters the GOT jump at `0x12e0`. The GOT relocation names the `pick` IFUNC
  resolver. To regenerate, assemble the following input with `cc -c iplt.s`
  and link with `ld.lld -static -pie --build-id --entry=_start -o iplt.elf iplt.o`.

  ```asm
  .text
  .globl _start
  .type _start,@function
  _start:
      call pick
      mov %eax,%edi
      mov $60,%eax
      syscall
  .size _start,.-_start
  .type pick,@gnu_indirect_function
  pick:
      lea run(%rip),%rax
      ret
  .size pick,.-pick
  .type run,@function
  run:
      xor %eax,%eax
      ret
  .size run,.-run
  .section .note.GNU-stack,"",@progbits
  ```

- `host-guest.elf` is a stripped x86-64 ELF and `host-guest.debug` is its
  GNU build-ID-matched sidecar. The two functions are fixture code with distinct
  source names. The host PC `0x401000` maps to `fixture-host.c:7` and the guest
  PC `0x401010` maps to `fixture-guest.hirsel:13`. To regenerate, compile the
  following input as `profile-fixture.c` with
  `clang -g -O0 -fdebug-compilation-dir=/fixture -nostdlib -no-pie -Wl,--build-id=sha1,-e,fixture_host`.
  Split the result with `objcopy --only-keep-debug` and
  `objcopy --strip-all --remove-section=.comment`.

  ```c
  #line 7 "fixture-host.c"
  int fixture_host(void) { return 11; }
  #line 13 "fixture-guest.hirsel"
  int fixture_guest(void) { return 31; }
  ```

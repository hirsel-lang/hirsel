# Packed host operations

Stage the host and this package as members of one Hirsel workspace. From the
host, add a path dependency on this member (for example `../pack-ops`)
as `local/pack_ops` major 0. Use authority `[Foreign, Env]` for listener activation
and `[Foreign]` for the worker. Pass `Foreign[ops.pack.Host]` with the alias `ops`.
The grant is `Foreign=local/pack_ops@0/pack/Host`. Keep it in the trusted host.
This is native process authority, including filesystem access. No native threads,
callbacks, retained loans, library loading or signal handlers are installed.

[pack.hirsel](pack.hirsel) owns each fd in an opaque resource. [native.hirsel](native.hirsel)
is the complete C ABI with prefix `hpo_`. Generate the header with
`hirsel inspect . --foreign-header local/pack_ops@0/native`.

* At startup take `orders` once for fd 3, or `inherit` for another launcher slot.
  Only non-CLOEXEC slots are eligible. `activate` requires the three LISTEN_PID,
  LISTEN_FDS and LISTEN_FDNAMES environment entries. Call before concurrent opens.
* Keep one in-flight frame per direction. `outgoing`, `attach`, then `send` duplicate
  the rights and send them with the first byte of the little-endian u32 length.
  `incoming` and `receive` accept up to the supplied limits (at most 16 rights)
  and allocate the declared payload after checking the length. On false, wait
  for `ready` and advance the same transfer. Dropping a partial transfer shuts
  down that direction. Never interleave raw `read_part` or `write_part` with frames.
* Decode `body` only after completion. Pass `count` to the opener and consume the
  transfer with `bind` and its exact ordered roles. Seat and Entries are read
  pipes. Journal, Front and Resolver are connected Unix streams. The order and
  authenticated protocol establish their meaning, including the resolver instance.
  Telemetry takes the expected region size. Its consumer still validates geometry.
  Duplicate a borrowed fd inside `with_descriptor` if another host needs ownership.
* `directory` opens a trusted directory path. `open` and `publish` accept a single
  leaf. Check `stat` and `checked_file` against trusted metadata, read with
  `read_at`, authenticate the bytes and pass that same byte sequence to `seal`.
  `consume_image` lends the verified fd and, on Darwin, the private clone path
  until spawn returns. Never retain the fd number or path.
* Publish in a directory owned by the effective user with no group or other
  writes. `Exists` leaves the target unchanged. `PublishedUnsynced` means the link
  succeeded but cleanup or directory sync failed. Inspect the target and `sync`
  before acknowledging it. Use one `clock` across calls to `observe`. Refusal
  preserves the previous sample.

Use a compiler with native Foreign support. Run `./test.sh` on Linux and
`hirsel test . --grant Foreign=local/pack_ops@0/pack/Host --rerun --filter /pack/`.
Rebuild the archives with `./build.sh` using Clang and llvm-ar 21, Linux glibc
headers for both architectures and DARWIN_HEADERS set to Zig 0.15.2's
`lib/libc/include/any-macos-any`. Update the three archive pins after review.

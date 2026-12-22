# Protected calls (SECRET-2)

The global ELF function `hirsel_core_protected_io` marks op 254 without adding an
import slot. Call `hirsel_core_host_io(ctx, 254, handle, operand, mode, site)`. The
operand points to native u64 words. A cancelled caller gets status 1.

| Mode | `handle` | Operand | Result in `value` |
|---:|---|---|---|
| 0 invoke | 0 | `descriptor*, keys*, operands*, stage_out*` | 0 |
| 1 begin | Cred | `generation, attempt, expected*, until` | reply Secret |
| 2 reference | Cred | `key, generation, role, until` | reference Secret |
| 3 commit | Cred | `access, refresh, generation, attempt, until` | 0 |
| 4 use | Cred | `access, generation, until` | 0 |

`until` is `kind, clock, deadline_ns`, as for op 223. In mode 2, role 1 is access and
2 is refresh. Mode 1 appends 104 bytes to the `expected` buffer.

| Error | Mode 0 | Modes 1 to 4 |
|---:|---|---|
| 1 | Denied | Refused |
| 2 | Invalid | Uncertain |
| 3 | Tampered | Expired |
| 4 | Capacity, with requested bytes in `value` and available in `written` | Invalid |

## Qualified table

The word at launch input + 248 points to `{count, rows*}` when bit 59 of the word at
input + 40 is set. Rows are contiguous. Every descriptor passed to mode 0 must be a
row of this table with version 1. A clear bit, a null pointer or an empty table
denies, as does a row with version 0, which stands for a kernel the program does not
link. The table and all it points to must stay read-only for the whole launch.

All records are little-endian and 8-aligned. `ANY` is `u64::MAX`, `NONE` is `u32::MAX`.

| Descriptor offset | Field |
|---:|---|
| 0, 4 | u32 version, u32 recording class (1 may run while recording) |
| 8, 12 | u32 input count, u32 output count, at most 4 each |
| 16, 20 | u32 updated input or `NONE`, zero |
| 24, 32 | witness bytes, scratch bytes |
| 40, 48 | disclosed bytes (the end of the stage), stage bytes |
| 56, 64, 72 | steps, steps for each block, block bytes (0 with 0 steps) |
| 80, 112 | contract ID, implementation ID (32 bytes each) |
| 144 | entry |
| 152, 160 | input rows, output rows |
| 168, 176 | variant masks, variant count |

| Input row offset (64 bytes) | Field |
|---:|---|
| 0 | layout ID (32 zero bytes for Bytes) |
| 32 | length or `ANY` |
| 40, 48 | `role:capability` text, u32 length |
| 52 | u32 issuer: 0 takes `capability` as a secret use, 2 takes only a right of this contract |
| 56, 60 | u32 mode, zero |

| Output row offset (72 bytes) | Field |
|---:|---|
| 0 | layout ID |
| 32, 40 | stage offset, length (`ANY` only for the last output, after the fixed stage) |
| 48, 56 | child rights text, u32 length (0 takes the caller's `uses`) |
| 60, 64 | zero, mask of the inputs whose origin the child keeps |

An updated input, a nonzero input mode and issuer 1 are denied.

The operands are `a*, a_len, b*, b_len, requested_len, uses*, uses_len, random`.
A witness needs the live Random handle. Otherwise `random` is 0.

The entry is `u8 entry(const View *views)` in the C convention. A View is
`{data*, len, cap}`. They come in the order inputs, witness, a, b, scratch, stage.
`cap` is 0 for a read-only view and `len` for scratch and stage, which start as
zeros. The entry makes no host call. It returns 0 on success. Any other value wipes
the working memory, returns every charge and gives status 1.

On success `stage_out` gets one u64 Secret handle for each output, 0 if not
published, and then the disclosed bytes. With variants, stage word 0 is the tag and
its mask selects the published outputs. A tag past the last mask publishes none. A
refusal leaves `stage_out` untouched.

The call site pays the first step. The shell pays the others and those for the
blocks of `a` and `b` together.

## Rights

A child right is `<contract hex>:role:capability`, and several are joined by one
space in ascending order. Only the runtime gives a record the flag that makes these
words count. Sealing or narrowing a Secret with the same text gives no authority.

## Synthetic issuer

A Cred row with source `synthetic-v1` and no policy launches a deterministic issuer
for modes 1 to 4. Mode 1 refuses unless the contracts that validate a reply and
compare each credential are linked. A begin closes the previous generation. A
failed commit or delivery closes the issuer, and later calls return Uncertain.
Access ends 30 seconds after issue. The issuer remembers which bytes it bound, not
the bytes themselves, and never holds them alive.

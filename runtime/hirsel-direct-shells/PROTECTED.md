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
| 10 acquire | Cred | `facts*, until` | access Secret, and the refresh Secret in `written` |
| 11 renew | Cred | `refresh, generation, attempt, facts*, until` | as mode 10 |
| 12 use direct | Cred | `access, generation, until` | 0 |

`until` is `kind, clock, deadline_ns`, as for op 223. In mode 2, role 1 is access and
2 is refresh. Mode 1 appends 104 bytes to the `expected` buffer.

| Error | Mode 0 | Modes 1 to 4 and 10 to 12 |
|---:|---|---|
| 1 | Denied | Refused |
| 2 | Invalid | Uncertain |
| 3 | Tampered | Expired |
| 4 | Capacity, with requested bytes in `value` and available in `written` | Invalid |

## Qualified table

The word at launch input + 248 points to `{count, rows*}` when bit 59 of the word at
input + 40 is set. Rows are contiguous. Every descriptor passed to mode 0 must be a
row of this table with version 3. A clear bit, a null pointer or an empty table
denies, as does a row with version 0, which stands for a kernel the program does not
link. The table and all it points to must stay read-only for the whole launch.

All records are little-endian and 8-aligned. `ANY` is `u64::MAX`, `NONE` is `u32::MAX`.

| Descriptor offset | Field |
|---:|---|
| 0, 4 | u32 version, u32 recording class (1 may run while recording) |
| 8, 12 | u32 input count, u32 output count, at most 4 each |
| 16, 20 | u32 updated input or `NONE`, u32 stack depth, never 0 |
| 24, 32 | witness bytes, scratch bytes |
| 40, 48 | disclosed bytes (the end of the stage), stage bytes |
| 56, 64, 72 | steps, steps for each block, block bytes (0 with 0 steps) |
| 80, 88 | name text, u64 length: the right `kernel(PACKAGE/MODULE.NAME)` that every input must hold |
| 96 | 16 zero bytes |
| 112 | SHA-256 of the placed code, for `hirsel inspect`. The runtime does not check it |
| 144 | entry |
| 152, 160 | input rows, output rows |
| 168, 176 | variant masks, variant count |

| Input row offset (64 bytes) | Field |
|---:|---|
| 0 | layout ID (32 zero bytes for Bytes) |
| 32 | length or `ANY` |
| 40, 48, 56 | zero |

| Output row offset (72 bytes) | Field |
|---:|---|
| 0 | layout ID |
| 32, 40 | stage offset, length (`ANY` only for the last output, after the fixed stage) |
| 48, 56 | zero. The child takes the caller's `uses` |
| 60, 64 | u32 1 for a child whose length is in the stage (mode 9 only), mask of the inputs whose origin the child keeps |

Mode 0 denies an updated input and a counted output.
An input view has the length of the Secret, also for one that was typed.

The operands are `a*, a_len, b*, b_len, requested_len, uses*, uses_len, random`.
A witness needs the live Random handle. Otherwise `random` is 0.

The entry is `u8 entry(const View *views)` in the C convention. A View is
`{data*, len, cap}`. They come in the order inputs, witness, a, b, scratch, stage.
`cap` is 0 for a read-only view and `len` for scratch and stage, which start as
zeros. The entry makes no host call. It returns 0 on success. Any other value wipes
the working memory, returns every charge and gives status 1.

The stack depth is the most the entry and all it calls take below the stack pointer of
their caller. The link computes it from the code it places and refuses a kernel that
recurses, calls through a pointer or calls a routine whose frame it does not know. When
the entry returns, whatever it returns, `hirsel_core_secret_forget` clears that much stack
and every vector and general register that a call may lose. A signal delivered on the same
stack while the entry runs saves registers below that depth, and those copies stay.

On success `stage_out` gets one u64 Secret handle for each output, 0 if not
published, and then the disclosed bytes. With variants, stage word 0 is the tag and
its mask selects the published outputs. A tag past the last mask publishes none. A
refusal leaves `stage_out` untouched.

The call site pays the first step. The shell pays the declared ones before the entry runs.
A `secret fn` counts its own steps and writes them to `len` of the empty witness view, and the
shell charges them before it publishes. They follow only public sizes. Before the entry runs,
the shell refuses a call whose stack depth would pass the task's stack limit.

The compiler places 16 marker bytes, `secret fn table3`, after the table's two words, and then
the names in row order. `hirsel inspect --binary` finds the table by them.

## Rights

An input Secret must hold the descriptor's name among its uses. A child takes the caller's
`uses`, and each of them must be a use of every input in its origin mask.

## Synthetic issuer

A Cred row with source `synthetic-v1` and no policy launches a deterministic issuer
for modes 1 to 4. Mode 1 refuses unless the contracts that validate a reply and
compare each credential are linked. A begin closes the previous generation. A
failed commit or delivery closes the issuer, and later calls return Uncertain.
Access ends 30 seconds after issue. The issuer remembers which bytes it bound, not
the bytes themselves, and never holds them alive.

Modes 10 to 12 serve `cred.acquire`, `cred.renew` and `cred.use_access`. The shell
checks the refresh child, retires its generation and issues both new children in
one call, so no reply or reference reaches the caller. The children carry the same rights as those of modes 1 to 4. `facts` is
five words: account, payer, scope, expiry in wall milliseconds, and generation.

# Terminal, plaintext delivery and capture

`hirsel_core_secret_delivery_io` marks modes 5 to 9, 13 and 14 of op 254. A run that records refuses all
of them before any other check, so no terminal, stream or child is touched: modes 5 and 6
return `0x4000000300000008`, the others return 1.

| Mode | `handle` | Operand | Result in `value` |
|---:|---|---|---|
| 5 read a line | ControllingTerminal (29) | `prompt*, prompt_len, out_bytes*, until` | bytes appended |
| 6 read a Secret | ControllingTerminal (29) | `prompt*, prompt_len, uses*, until` | Secret |
| 7 send to stdout | Stdout (5) | `wire*, secrets*, marks*, until, 0, 0` | 0 |
| 8 send to a child | stdin pipe with a role | `wire*, secrets*, marks*, until, 0, 0` | 0 |
| 13 send to stdout | Stdout (5) | `wire*, secrets*, offsets*, until` | 0 |
| 14 send to a child | stdin pipe with a role | `wire*, secrets*, offsets*, until` | 0 |
| 9 capture | Stdin (7) or a child's output pipe | `descriptor*, keys*, operands*, stage_out*, framing, max_bytes, until` | 0, or 1 if the input ended before its first byte |

`until` is `kind, clock, deadline_ns`. `out_bytes`, `uses`, `wire`, `secrets` and `marks` are
borrowed `{pointer, length, capacity}` headers. The last three are the arguments of
`hirsel_core_host_send_secret`. Modes 13 and 14 serve code recipes. `offsets` holds one position in
`wire` for each secret, and errors are those of mode 7. In a packed Place mode 13 writes to the
worker's log instead of a descriptor, and mode 14 has no pipe to write to. A deadline in modes 7,
8, 13 and 14 needs the monotonic clock (3).

| Error | Modes 5 and 6 | Modes 7 and 8 | Mode 9 |
|---:|---|---|---|
| 1 | NotTerminal | Denied | Denied |
| 2 | Busy | Invalid | Invalid |
| 3 | Empty (mode 6) | Closed | Tampered |
| 4 | TooLong | TimedOut | Capacity, with requested bytes in `value` and available in `written` |
| 5 | Eof | Aborted | TimedOut |
| 6 | TimedOut | Other | Aborted |
| 7 | Aborted | | Other |
| 8 | Other | | |
| 9 | Policy (mode 6), as for op 182 | | |

The high half holds the errno of Other or the SecretError of Policy. An ungranted terminal
handle or a malformed operand gives `0x900000008`, as for op 182.

## Launch record

The record keeps its 320 bytes. ControllingTerminal is kind 28: bit 28 of the word at
input + 40, the parameter row `{28, 0}` and handle 29.

Bit 57 of the same word says that the word at input + 232 points to the disclosures,
`{u64 count, rows*}`. A clear bit, a null pointer or a zero count approves nothing.

| Disclosure offset (32 bytes) | Field |
|---:|---|
| 0 | u32 recipient: 1 `stdout_plain`, 2 `host_stdin(role)` |
| 4 | u32 sources: 1 the terminal (mode 6), 2 a stream (mode 9), 4 the vault, 8 the environment, 16 `Cred`, 32 a derivation or `unwrap`, 64 a file, 128 `seal` |
| 8, 16 | role text, u64 length. Both 0 for `stdout_plain`, otherwise 1 to 64 bytes of `[a-z0-9_-]` |
| 24 | zero |

Rows ascend by recipient and then by role bytes, without duplicates. Startup refuses any
other table. The rows must stay read-only for the whole launch.

## Terminal

Both modes open `/dev/tty` for each line and never use stdin or stdout. A process without a
controlling terminal gets 1. A line has at most 1024 bytes without its end. Mode 5 leaves the
terminal modes alone and appends within the buffer's capacity. A longer line gives TooLong and
appends nothing. Mode 6 checks the uses, charges the Secret and turns echo off before it shows
the prompt. It restores the modes on return, and a fatal signal restores them first.

## Delivery

`stdout_plain` and `host_stdin(<role>)` are secret uses that every source can give, and only
with a disclosure for the same recipient, role and source. Sharing keeps them and narrowing can only drop them. A policy
holds at most one `host_stdin`.

Before the first byte, modes 7 and 8 check the disclosure, the destination and the exact use of
every inserted Secret. The role of a pipe is fixed when op 253 launches the child, and the child
must still run. An `Exec` child runs until its supervisor reports the end. The message is assembled once and wiped on every path. If a send fails after its
first write, the stdout or pipe is spent: `value` is 1, and every later send there is Denied.
Ordinary writes still work. `value` is 0 when no byte was written.

## Stream capture

Mode 9 reads one frame, runs a linked `secret fn` over it and publishes its children. The
descriptor has one input, with mode 1, length `ANY` and issuer 0. Every output has 1 at offset 60
and a fixed slot: a u64 length and then the bytes. The child gets exactly that many bytes, and
`u64::MAX` publishes none. A longer length than the slot holds is Invalid. Rights length 0
takes the caller's `uses`. `keys` is unused and `requested_len` is 0.

| `framing` | The frame ends | The view leaves out |
|---:|---|---|
| 0 line | at the first LF, or the end of input | that LF. A CR stays |
| 1 framed | at the first empty line, or the end of input | the empty line |

`max_bytes` is 1 to 1048576 and is charged before the first read. A longer frame is Invalid.
The shell reads one byte at a time, so the bytes after a frame stay in the stream. The bytes of
a refused or interrupted frame are wiped and lost.

The [delivery probe](tests/secret_delivery.c) uses real pipes, children and a pseudoterminal.

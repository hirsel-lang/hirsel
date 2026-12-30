# Machine code that may replace a checked definition

`HirselMachine` states when exact x86-64 bytes may stand in for a definition of Hirsel's
checked IR. Examples cover `member.is_power_of_two`, [order.total](example) and a
[borrowed byte search](#a-borrowed-byte-search). The processor is [Rattle](https://github.com/anthropics/rattle)'s: its decoder and instruction semantics run the
bytes. The reference runs on the definition that a build's evidence holds, with `CheckedIR.evalValid`
for scalar functions and `CheckedIR.Borrow.Returns` for scans.

For the scalar case, [`Refinement.lean`](HirselMachine/Refinement.lean) says what replacing means, and
[`Contract.lean`](HirselMachine/Contract.lean) is the claim.

## The replacement

[`is_power_of_two.s`](HirselMachine/is_power_of_two.s) is 18 bytes and has no branch and no
constant test for zero. With `p = x - 1`, it returns whether `p < (x xor p)`, unsigned. For zero,
`p` is the largest `u64` and `x xor p` equals it, so the answer is false. The proof reads
[`is_power_of_two.hex`](HirselMachine/is_power_of_two.hex), and the contract states its SHA-256.

## What is proved

`isPowerOfTwoContract` holds for any evidence that satisfies `HirselMachine.PowerOfTwoTyped`:

- **Refinement.** For every `u64`, the checked IR validates and returns a value `v`. From every
  `Entry`, the code runs exactly 7 instructions and reaches the return address with `v` in RAX and
  zero, no failure, in RDX. RSP has dropped the return address. All other registers except RSI and
  RDI, the direction flag and all memory are as they were.
- **Footprint.** `Entry` lets the code execute its own bytes and read the 8-byte return address.
  It grants no other access, so a store, or a load from anywhere else, would refute the theorem.
- **Placement.** The code may lie at any base that ends below 2^47, and the stack at any 8-aligned
  address below 2^47.
- **Refusals.** Three copies that differ by one, one and three bytes do not refine the definition:
  one answers true for zero only, one leaves the status register unset, and one uses RBX without
  saving it.

`replacement_returns` shows an `Entry` for every argument and runs it, so the theorem is not
vacuous. `buildContract`, in [`Build.lean`](HirselMachine/Build.lean), applies the contract to one
build's evidence, and adds that the code this build placed is not the replacement.

The scalar statement fits any leaf that takes up to six `u64` words, returns one, never fails, and needs
no frame and no writable memory. Other definitions need a wider `Entry` and `Returned`.

### Decoding

`decode_rfl`, in [`Shared.lean`](HirselMachine/Shared.lean), proves what one instruction's bytes
decode to by running Rattle's decoder once per vendor. Each case covers both APX settings and
leaves the rest of the processor arbitrary. Rattle's `portableEncodingsDecode` proves the same
from its encoder, but its proof covers every form of every instruction, and a recheck would
check all of it.

An instruction that needs a processor feature needs a case for that feature too. Split on the value
of `features` there.

### Where the code lies

[`Placed.lean`](HirselMachine/Placed.lean) binds an admission to a linked image. `checkPlaced` takes
the image's bytes, the evidence, and the address of a `call rel32`. If it holds, `BindsPlaced` says
that `Admits` is about the bytes that the evidence places for the definition in `.text.hirsel`, and
that the program headers map each of them at its address from the entry on, to read and execute and
not to write. In a position-independent image, addresses are relative to where the image is loaded.

`mapped` states what a loader does: it maps each `PT_LOAD` segment in order, in whole pages of
4096 bytes, and a later one replaces an earlier one. The check requires that one segment alone
covers the file range, inside its `p_filesz`, and that no other has a page at those addresses. The
bytes at the call's address must encode a call that reaches the entry.

[`PlacedConsumer.lean`](PlacedConsumer.lean) runs the check on an image and its evidence, and on
damaged copies that it must refuse. The gate's `Machine` check builds [`example`](example) for it.

## What is assumed

- Rattle's model matches the processor. The thread runs in 64-bit user mode without a shadow
  stack, single-stepping or breakpoints (`X86.User.Ordinary`).
- A page fault on a mapped page restarts the instruction. Interrupts and signals keep the thread's
  state. `Exec` runs Rattle's instruction cycle for one thread, and no theorem here links it to
  Rattle's machine with several processors.
- The checked IR in the evidence is the one the compiler lowered. See
  [checked-ir-verification.md](../../docs/checked-ir-verification.md).
- The kernel honours the program headers of the image (see [Where the code lies](#where-the-code-lies)), and
  what runs before the code, such as the dynamic loader, changes neither the mapped bytes nor
  their protection. Unwind and safepoint metadata is not checked.
- `argumentRegs`, `scratchRegs` and `Returned` restate Hirsel's internal calling convention. No
  theorem ties them to the code generator.
- A recheck trusts the checker, `leanexport`, and the reader of the statement.

Timing is not covered.

## Using a proof in a build

[`Admission.lean`](HirselMachine/Admission.lean) has two statements:

- `Implements subject selector inputs result code` is what you prove, once. `subject` is what the
  definition computes, without the places in its source file.
- `Admits bundle selector inputs result code` is what a build needs, about its own evidence. Hirsel
  applies your theorem to that evidence and has the kernel evaluate `fits`: the target is right, the
  definition meets the input convention and computes `subject`. So the proof holds
  unchanged after the function moves in its file. No admitted execution can fail, so
  the place of a failure never matters. `failing_refused`, in
  [`Implements.lean`](HirselMachine/Implements.lean), proves that for scalar definitions.

`implements_of`, also there, needs two things: what `subject` returns, and that the code returns the
same. [`Consumers.lean`](HirselMachine/Consumers.lean) proves both for the replacement above. For code of
your own, start from the function's draft:

```bash
hirsel optimize extract app member.is_power_of_two --release -o draft
cp draft/evidence.json proofs/machine/HirselMachine/is_power_of_two.json
```

Git ignores that file. `load_subject` reads it, and the [lakefile](lakefile.toml) names it as an input, so
Lake checks the proof again when it changes. List the evidence of your own proofs there too.
`HirselMachine.Consumers` also needs `total.json` and `scan.json`, which are made below.
Edit `draft/function.s`, and prove `Implements` for its bytes. Then export the theorem
after the names in [`shared-roots`](shared-roots), and pack it:

```bash
lake build HirselMachine.Consumers
lake env leanexport HirselMachine.Shared -- $(cat shared-roots) > shared.ndjson
lake env leanexport HirselMachine.Consumers -- $(cat shared-roots) HirselMachine.admitted > proof.ndjson
hirsel optimize pack proof.ndjson --shared shared.ndjson -o power.proof
hirsel optimize select draft --proof power.proof -o power.selection
hirsel build app --release --selection power.selection --proof power.proof -o app.bin
```

### What proofs share

An export numbers its records in order, so two exports have the same bytes only up to the first name
that differs. The names in `shared-roots` come first in every proof. The first five are the statement's
own. The others are lemmas used by more than one example, together with their dependencies.
For example, all three proofs use the rule for `ret`. Only `order.total` needs the rule for
`imul`, so Lean exports that rule with `total_runs`. The shared export still includes Rattle's
decoder and instruction semantics and the checked evaluator.

`pack` checks that the export starts with the shared one. Then it writes the shared files to the user
cache and the others beside `power.proof`, and `power.proof` lists them.
[The files of a proof](../../docs/spec/cli-tools.md#the-files-of-a-proof) says how to give them to
others.

- **A proof that uses more** of Rattle or the evaluator than `shared-roots` reaches has that in its own
  parts. If other functions need it too, put its lemma last in `shared-roots`, so that the files that
  you have already stay the same up to there.
- **A proof that you make again** because the function computes something else keeps the parts before the
  first change. So name your lemmas about the code between `shared-roots` and the
  theorem, such as `HirselMachine.total_runs` before `HirselMachine.totalAdmitted`.

To keep the code and its proof through the updates of a customized package, give both to
[`hirsel update`](../../docs/spec/cli-tools.md#machine-code-with-a-lean-proof).

The build refuses a proof whose first bytes are not the pinned export of `HirselMachine.Admission`.
`ADMISSION` in
[`prepared_recheck_machine.hirsel`](../../tools/self-hosting/prepared_recheck_machine.hirsel) has its
length and SHA-256. A change here, in `proofs/checked-ir` or in Rattle that alters what the statements
mean also changes that export. The gate's `Machine` check exports `HirselMachine.Admission` with the
first five names of `shared-roots`, and fails with the new values if they differ from `ADMISSION`.
Read the statements again before you pin them.

## An example the compiler can't decide

The compiler's own check accepts the replacement above without a proof. It can't decide a product of
two wide unknown values, so [`example`](example) needs one. `order.total` multiplies each of two
counts by a price and adds the products:

```
let each = price & 0xffffffff
return each * (first & 0x7fffffff) + each * (second & 0x7fffffff)
```

[`total.s`](HirselMachine/total.s) adds the counts and multiplies once, in 23 bytes for the compiler's
45. [`Total.lean`](HirselMachine/Total.lean) proves that the code returns that number, by
distributivity, and `lake build` checks it. [`Consumers.lean`](HirselMachine/Consumers.lean)
proves that the checked definition returns it too.

From the repository root, make the draft and put the new code under its label:

```bash
hirsel optimize extract proofs/machine/example order.total --release --grant Stdout -o draft
sed -i '/^order.total:/q' draft/function.s
grep -v '^\s*\.' proofs/machine/HirselMachine/total.s >> draft/function.s
hirsel optimize select draft -o total.selection
```

`select` refuses it: "deciding what the function computes takes more than the checker's limit". With
the evidence from the draft, prove it:

```bash
cp draft/evidence.json proofs/machine/HirselMachine/total.json
cd proofs/machine
lake build HirselMachine.Consumers
lake env leanexport HirselMachine.Shared -- $(cat shared-roots) > ../../shared.ndjson
lake env leanexport HirselMachine.Consumers -- $(cat shared-roots) HirselMachine.total_runs \
  HirselMachine.totalAdmitted > ../../total.ndjson
cd ../..
hirsel optimize pack total.ndjson --shared shared.ndjson -o total.proof
hirsel optimize select draft --proof total.proof -o total.selection
hirsel build proofs/machine/example --release --grant Stdout --selection total.selection \
  --proof total.proof -o total
./total 5 3 4 4294967295 2147483647 2147483647
```

The program prints 35 and 18446744060824649730, the largest total.

## A borrowed byte search

[`scan.find`](scan/scan.hirsel) checks the range with `list.slice`. The replaceable leaf
`scan.first(xs: Bytes, byte: u8) -> u64 noalloc` searches that slice. It returns a relative
index, with the length for a miss. The wrapper converts that to an absolute index or `None`.
Invalid ranges still raise `Bounds` in the wrapper.

- [Borrow.lean](../checked-ir/CheckedIR/Borrow.lean) interprets the checked blocks, edges,
  addresses and local slot. It keeps payload offsets separate from integers. A successful
  derivation cannot take a raise, call or charge tick. The proof covers a leaf with zero
  task base, no allocation and no ticks. It does not remove a caller's charges.
- [`Consumers.lean`](HirselMachine/Consumers.lean) loads the extracted scan body and checks its checked-IR execution. Induction on the remaining
  bytes proves a finite return at `List.idxOf`. The second bounds test succeeds on each loop
  iteration. `first_spec` shows every earlier byte differs and characterizes the miss.
- [Borrow.lean](HirselMachine/Borrow.lean) binds the same list to the machine. RDI points to
  the aligned data pointer and length words at offsets 0 and 8. RSI holds the zero-extended
  needle. The payload can have any alignment. An empty span needs no readable payload.
  The caller guarantees a stable borrow and ordinary low user addresses.
- [Access.lean](HirselMachine/Access.lean) requires each executed instruction to decode at
  the current RIP in the selected bytes. It checks memory operands even when the value
  would be ignored. Only the two live header words, one in-range byte at a time, and the
  return address may be read. Stores have no allowed form. Each step still runs Rattle's
  instruction cycle. `Scan.lean` proves termination by consuming
  one byte per back edge. RAX returns the index, RDX is zero, the stack is popped, preserved
  registers and the direction flag survive and memory is unchanged.
- [ScanWitness.lean](HirselMachine/ScanWitness.lean) constructs entries with no writable
  bytes, shows an outcome exists and checks the repeated-hit and one-past-end cases.
  [`Consumers.lean`](HirselMachine/Consumers.lean) joins the checked and machine results.
  The statement uses `.bytes` for this ABI and `.words n` for scalar arguments.

From the repository root with a proof-equipped x86-64 Linux kit and GNU binutils, assemble
the replacement into the draft as bytes. The local assembler accepts this spelling for
memory instructions it cannot encode from text.

```bash
hirsel optimize extract proofs/machine/scan scan.first --release --grant Stdout -o draft
as --64 -o scan.o proofs/machine/HirselMachine/scan.s
objcopy -O binary -j .text scan.o scan.bin
sed -i '/^scan.first:/q' draft/function.s
od -An -v -tx1 scan.bin | awk '{
  printf "    .byte 0x%s", $1
  for (i=2; i<=NF; i++) printf ", 0x%s", $i
  print ""
}' >> draft/function.s
cp draft/evidence.json proofs/machine/HirselMachine/scan.json
cd proofs/machine
lake build HirselMachine.Consumers
lake env leanexport HirselMachine.Shared -- $(cat shared-roots) > ../../shared.ndjson
lake env leanexport HirselMachine.Consumers -- $(cat shared-roots) HirselMachine.scan_runs \
  HirselMachine.ScanWitness.reaches HirselMachine.ScanWitness.last_refused \
  HirselMachine.ScanWitness.overread_refused HirselMachine.first_spec \
  HirselMachine.scanAdmitted > ../../scan.ndjson
cd ../..
hirsel optimize pack scan.ndjson --shared shared.ndjson -o scan.proof
hirsel optimize select draft --proof scan.proof -o scan.selection
hirsel build proofs/machine/scan --release --grant Stdout --selection scan.selection \
  --proof scan.proof -o selected
./selected
```

With no arguments the program checks 64 starting offsets, lengths around word and vector
boundaries, multiple hits, misses and a failing range. It prints `ok`. For a separate timing
comparison, build the same caller with no selection. Pass `scan 4096 100000` to both images
and `std 4096 100000` to the ordinary one. These put the only hit at the end of each span and
vary the starting offset. The standard library already uses a wide path for long inputs.
Code size and correctness alone do not establish a speedup.

## Checking it

`lake build` proves the contract for any evidence and allows only `propext`, `Classical.choice` and
`Quot.sound`. The formal-proofs workflow builds `HirselMachine` on the pinned Lean toolchain and then stages fresh extraction evidence before checking `HirselMachine.Consumers`. The evidence-backed consumer check and `PlacedConsumer.lean` run only in the Machine cell.

For one build, from the repository root, export the evidence and bind it:

```bash
hirsel verify --build-compiler compiler --out evidence
cp evidence/hirsel.claim.member.power_of_two.v1.json proofs/checked-ir/CheckedIR/evidence.json
```

Write `proofs/checked-ir/CheckedIR/EvidenceData.lean` with the digests of the image, the sources and
the shell that you hold. The evidence is refused if its own differ. Both files are ignored by Git.

```lean
import CheckedIR.ImportEvidence
namespace CheckedIR.EvidenceData
load_checked_evidence "evidence.json" "<image_sha256>" "<sources_sha256>" "<shell_sha256>"
end CheckedIR.EvidenceData
```

Then, here, build and recheck without Lean's elaborator. Use the Doppio binary that
`../../tools/lean/pins.json` pins:

```bash
lake build HirselMachine.Build
lake env leanexport HirselMachine.Build -- HirselMachine.buildContract \
  HirselMachine.replacement_returns > export.ndjson
doppio export.ndjson
```

The hex is what GNU `as` makes of the source:

```bash
as --64 -o code.o HirselMachine/is_power_of_two.s
objcopy -O binary -j .text code.o code.bin
xxd -p code.bin | cmp - HirselMachine/is_power_of_two.hex
```

## Licence

Rattle is Apache-2.0 and is fetched, not copied. `HirselMachine/Rules.lean` contains the small
adaptation lemmas used by the machine proofs. The original Rattle licence and notice remain beside
the module in [`HirselMachine/Rattle`](HirselMachine/Rattle).

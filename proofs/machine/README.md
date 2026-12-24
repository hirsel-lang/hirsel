# Machine code that may replace a checked definition

`HirselMachine` states when exact x86-64 bytes may stand in for a scalar definition of Hirsel's
checked IR, and proves it for a replacement of `member.is_power_of_two` and one of the
[example](example)'s `order.total`. The processor is [Rattle](https://github.com/anthropics/rattle)'s: its decoder and instruction semantics run the
bytes. The reference is `CheckedIR.evalValid` on the definition that a build's evidence holds.

Read two files: [`Refinement.lean`](HirselMachine/Refinement.lean) says what replacing means, and
[`Contract.lean`](HirselMachine/Contract.lean) is the claim. The rest is proof.

## The replacement

[`is_power_of_two.s`](HirselMachine/is_power_of_two.s) is 18 bytes and has no branch and no
constant test for zero. With `p = x - 1`, it returns whether `p < (x xor p)`, unsigned. For zero,
`p` is the largest `u64` and `x xor p` equals it, so the answer is false. The proof reads
[`is_power_of_two.hex`](HirselMachine/is_power_of_two.hex), and the contract states its SHA-256.

## What is proved

`isPowerOfTwoContract` holds for any evidence that satisfies `CheckedIR.PowerOfTwoTyped`:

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

The statement fits any leaf that takes up to six `u64` words, returns one, never fails, and needs
no frame and no writable memory. Other definitions need a wider `Entry` and `Returned`.

### Decoding

`decode_rfl`, in [`Shared.lean`](HirselMachine/Shared.lean), proves what one instruction's bytes
decode to by running Rattle's decoder on them, for every processor vendor and with APX on or off. The
rest of the processor stays any. Rattle's `portableEncodingsDecode` proves the same from its encoder, but
its proof covers every form of every instruction, and a recheck would check all of it.

An instruction that needs a processor feature needs a case for that feature too. Split on the value
of `features` there.

## What is assumed

- Rattle's model matches the processor. The thread runs in 64-bit user mode without a shadow
  stack, single-stepping or breakpoints (`X86.User.Ordinary`).
- A page fault on a mapped page restarts the instruction. Interrupts and signals keep the thread's
  state. `Exec` runs Rattle's instruction cycle for one thread, and no theorem here links it to
  Rattle's machine with several processors.
- The checked IR in the evidence is the one the compiler lowered. See
  [checked-ir-verification.md](../../docs/checked-ir-verification.md).
- The linker and loader put these bytes, unchanged and executable, where callers call. No theorem
  covers that, nor the size, relocation, unwind or safepoint records that an image holds for a
  definition. A build with `--proof` makes the records for code with no frame and compares the
  bytes in the finished executable.
- `argumentRegs`, `scratchRegs` and `Returned` restate Hirsel's internal calling convention. No
  theorem ties them to the code generator.
- A recheck trusts the checker, `leanexport`, and the reader of the statement.

Timing is not covered.

## Using a proof in a build

[`Admission.lean`](HirselMachine/Admission.lean) has two statements:

- `Implements subject selector arity result code` is what you prove, once. `subject` is what the
  definition computes, without the places in its source file.
- `Admits bundle selector arity result code` is what a build needs, about its own evidence. Hirsel
  applies your theorem to that evidence and has the kernel evaluate `fits`: the target is right, the
  whole definition is valid, places included, and it computes `subject`. So the proof holds
  unchanged after the function moves in its file. No definition that can fail has an `Admits`, so
  the place of a failure never matters. `failing_refused`, in
  [`Implements.lean`](HirselMachine/Implements.lean), proves that.

`implements_of`, also there, needs two things: what `subject` returns, and that the code returns the
same. [`Admitted.lean`](HirselMachine/Admitted.lean) proves both for the replacement above. For code of
your own, start from the function's draft:

```bash
hirsel optimize extract app member.is_power_of_two --release -o draft
cp draft/evidence.json proofs/machine/HirselMachine/is_power_of_two.json
```

Git ignores that file. `load_subject` reads it, but Lake doesn't notice when it changes, so then also touch
the module. Edit `draft/function.s`, and prove `Implements` for its bytes. Then export the theorem
after the names in [`shared-roots`](shared-roots), and pack it:

```bash
lake build HirselMachine.Admitted
lake env leanexport HirselMachine.Shared -- $(cat shared-roots) > shared.ndjson
lake env leanexport HirselMachine.Admitted -- $(cat shared-roots) HirselMachine.admitted > proof.ndjson
hirsel optimize pack proof.ndjson --shared shared.ndjson -o power.proof
hirsel optimize select draft --proof power.proof -o power.selection
hirsel build app --release --selection power.selection --proof power.proof -o app.bin
```

### What proofs share

An export numbers its records in order, so two exports have the same bytes only up to the first name
that differs. The names in `shared-roots` come first in every proof. The first five are the statement's
own. The others are the lemmas in [`Shared.lean`](HirselMachine/Shared.lean) and
[`Rules.lean`](HirselMachine/Rules.lean) that proofs about different functions use, with all they rest
on: Rattle's decoder and instruction semantics, and the checked evaluator. No name there is about one function or
one build's evidence.

| | `is_power_of_two` | `order.total` |
| --- | --- | --- |
| Whole export | 68.6 MB | 68.0 MB |
| Shared, once for both, in two files | 67.0 MB, or 5.2 MB compressed | the same bytes |
| Only in this proof | 1.6 MB, or 0.2 MB compressed | 1.0 MB, or 0.1 MB compressed |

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
mean also changes that export. Make the new one from `HirselMachine.Admission` with the first five
names of `shared-roots`, and read the statements again before you pin it.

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
distributivity, and `lake build` checks it. [`TotalAdmitted.lean`](HirselMachine/TotalAdmitted.lean)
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
lake build HirselMachine.TotalAdmitted
lake env leanexport HirselMachine.Shared -- $(cat shared-roots) > ../../shared.ndjson
lake env leanexport HirselMachine.TotalAdmitted -- $(cat shared-roots) HirselMachine.total_runs \
  HirselMachine.totalAdmitted > ../../total.ndjson
cd ../..
hirsel optimize pack total.ndjson --shared shared.ndjson -o total.proof
hirsel optimize select draft --proof total.proof -o total.selection
hirsel build proofs/machine/example --release --grant Stdout --selection total.selection \
  --proof total.proof -o total
./total 5 3 4 4294967295 2147483647 2147483647
```

The program prints 35 and 18446744060824649730, the largest total.

## Checking it

`lake build` proves the contract for any evidence and allows only `propext`, `Classical.choice` and
`Quot.sound`. The first build fetches Rattle at the pinned revision and takes several minutes.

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
`../checked-ir/contracts.json` pins:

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

Rattle is Apache-2.0 and is fetched, not copied. [`HirselMachine/Rattle`](HirselMachine/Rattle) is
the exception: it adapts a few of Rattle's lemmas, with its licence and notice beside them.

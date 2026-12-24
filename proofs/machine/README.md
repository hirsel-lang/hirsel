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

[`Admission.lean`](HirselMachine/Admission.lean) is the statement that a build accepts:
`Admits bundle selector arity result code`. [`Admitted.lean`](HirselMachine/Admitted.lean) proves it
for the replacement above. For code of your own, start from the function's draft:

```bash
hirsel optimize extract app member.is_power_of_two --release -o draft
cp draft/evidence.json proofs/checked-ir/CheckedIR/evidence.json
```

Write `EvidenceData.lean` as below, with the digests in that file. Edit `draft/function.s`, and
prove `Admits` for its bytes. Then export the theorem. The first five names are the statement's
own, which every proof starts with:

```bash
lake build HirselMachine.Admitted
lake env leanexport HirselMachine.Admitted -- HirselMachine.Admits propext Classical.choice \
  Quot.sound Lean.opaqueId HirselMachine.admitted > proof.ndjson
zstd -19 proof.ndjson -o power.proof
hirsel optimize select draft --proof power.proof -o power.selection
hirsel build app --release --selection power.selection --proof power.proof -o app.bin
```

To keep the code and its proof through the updates of a customized package, give both to
[`hirsel update`](../../docs/spec/cli-tools.md#machine-code-with-a-lean-proof).

The build refuses a proof whose first bytes are not the pinned export of `HirselMachine.Admission`.
`ADMISSION` in
[`prepared_recheck_machine.hirsel`](../../tools/self-hosting/prepared_recheck_machine.hirsel) has its
length and SHA-256. A change here, in `proofs/checked-ir` or in Rattle that alters what `Admits`
means also changes that export. Make the new one with the same command, for
`HirselMachine.Admission` and without the last name, and read the statement again before you pin it.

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
proves that the checked definition returns it too, for the evidence of a draft.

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
cp draft/evidence.json proofs/checked-ir/CheckedIR/evidence.json
jq -r '"import CheckedIR.ImportEvidence\nnamespace CheckedIR.EvidenceData\nload_checked_evidence \"evidence.json\" \"\(.build.image_sha256)\" \"\(.build.sources_sha256)\" \"\(.build.shell_sha256)\"\nend CheckedIR.EvidenceData"' \
  draft/evidence.json > proofs/checked-ir/CheckedIR/EvidenceData.lean
cd proofs/machine
lake build HirselMachine.TotalAdmitted
lake env leanexport HirselMachine.TotalAdmitted -- HirselMachine.Admits propext Classical.choice \
  Quot.sound Lean.opaqueId HirselMachine.totalAdmitted > ../../total.ndjson
cd ../..
zstd -19 total.ndjson -o total.proof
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

Then, here, build and recheck without Lean's elaborator. Use the `con-leche` whose digest
`../checked-ir/contracts.json` pins:

```bash
lake build HirselMachine.Build
lake env leanexport HirselMachine.Build -- HirselMachine.buildContract \
  HirselMachine.replacement_returns > export.ndjson
con-leche --verified --jobs=8 export.ndjson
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

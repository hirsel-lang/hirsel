# Protected values and calls

`Secret[T]` designates one protected value of exactly `T`. A byte value has
type `Secret[Bytes]`. A bare value type or an incompatible artefact is
unsupported. The grant kind `Secret` names authority. The identifier and module
`secret` keep their ordinary meanings. In declaration position `secret fn`
denotes a call through the protected invocation boundary. The spelling grants
no authority.

## Ownership and shape

Ordinary code may pass, borrow, move and release a designation. Sharing adds a
holder. Narrowing creates a new designation over the same backing with the
intersection of the current rights and the requested rights. Neither operation
can change the payload type, origin, issuer or permitted uses. A move transfers
one holder. No operation on a designation inspects, compares, projects, formats
the contents, coerces, forges, serializes or recovers the payload. Diagnostic
formatting uses the fixed redaction. Sealing bytes already held by the program
preserves their known origin.

A slot binds the live run, designation, payload layout, owned storage, origin,
issuer restrictions, holder policy and charges. A replacement has a fresh
designation. Old holders retain only their previous authority. Reclaim a
designation on its last release. Erase owned storage, cached expanded keys and
private staging before reuse or return to the allocator. Release each retained
charge once, after its final owner releases it.

### SECRET-1: Payload layouts

A payload is `Bytes` of any length or a fixed-width value. The fixed-width
types are `bool`, the integers, `Inline[T, N]` of a fixed-width `T` with `N` of
at least 1, and a record whose fields all have fixed-width types. Such a record
has at least one field. It is not generic, scoped, `@compact`, a resource or
validated, and it does not contain itself.
Every other type is refused where `Secret` names it. Floats, `char`, strings,
lists, sums and a `Bytes` field are such types.

`bool`, `u8` and `i8` take one byte. The other integers take 2, 4 or 8. An
`Inline[T, N]` takes `N` times the width of `T`. A record takes the sum of its
fields. The private storage is the values in declaration order, each integer in
little-endian order, without padding, pointers or lengths. The length is
therefore a fact of the type and is public. A kernel borrows the whole region
for the duration of one call.

A fixed-width payload has a layout identity. It is the SHA-256 of these parts in
order, where every number is a little-endian u64 and every text is its UTF-8
bytes after their number:

1. the domain `hirsel.secret-layout.v2\0`
2. the text of the canonical DefPath of the record, such as `core@1/cred_intake/Pair`
3. the total length in bytes
4. the number of fields
5. for each field in declaration order, the text of its name, the text of its
   type and its length in bytes

The text of a scalar type is its name. The text of an `Inline` is
`Inline[T, N]` with the text of `T` and a decimal `N`. The text of a record is
its own layout identity in lowercase hexadecimal. A payload that is not a record
has the text of its type in part 2 and no fields. `Bytes` has the identity of 32
zero bytes.

The checker derives the identity from the type. It refuses a protected contract
that states another identity or length for a Secret its invocation borrows. The
layout is trusted metadata outside the bytes. An invocation compares it before
it reads a payload, so equal bytes of equal length under another record, field
name or field type are refused.

A secret may be longer than a `secret fn` takes
([SECRET-2](#secret-2-protected-invocation)). It is bounded by the memory limit of the
program and by the longest message of the transport that carries it. An `env:`, `file:`,
`fd:` or `dotenv:` source may be as long as the memory limit, and at most 2,147,483,647
bytes. A longer one is refused by the name of its parameter. A secret from the vault or a
sealed message arrives in one rights descriptor of at most 64 KiB
([launch.md](launch.md)). Every buffer that holds such a value on its way is wiped before it
is freed. A buffer that grows is wiped after each move.

#### Bounded text and lists

Text or a list of varying length is a record that holds its capacity and the
length in use, such as `type Text { len: u32, bytes: Inline[u8, 1024] }`. The
capacity is public. It is part of the type, the layout identity and the charge,
which covers the whole capacity however little is in use. Only the length in use
is protected.

- A kernel must not branch on the length or use it as a loop bound or an index
  ([CT-1](core-crypto.md#ct-1-private-kernel-admission)). It visits the whole
  capacity and applies the length with masks.
- A kernel must not assume that the length is at most the capacity. The layout
  does not relate the two fields, and no check does.
- Elements past the length must be zero. The kernel that seals or updates the
  record is responsible for this. Nothing enforces it, so a kernel that reads the
  record must not rely on it.
- A result that says that a value is empty or too long is a disclosure. The
  contract states it, and it is reviewed as one.
- The terminal and stream readers seal `Bytes`, whose length is public. Copying
  such a value into a bounded record later does not make its length private.

## Invocation

### SECRET-2: Protected invocation

A `secret fn` wrapper has one checked invocation. A kernel of `protected.seal`,
`protected.disclose`, `protected.combine` or `protected.update` reads one Secret.
Several values that a kernel reads together are the fields of one record.
`protected.matches(kernel, CONTRACT, value, reference)` compares two
inputs and returns the verdict as a `bool`. Its contract states the disclosure
`matches` with a one-byte result. The kernel and contract are statically bound.
The token `mut` requires exclusive access at the call.

A Secret that a `secret fn` takes or returns has at most 65,536 bytes. A longer fixed-width
type is refused at the `secret fn` with its name and length. A longer `Bytes` value is
refused with `Capacity(requested: 65537, available: 65536)` before the kernel runs. The
counts state the limit and do not tell the length.

The caller supplies the verified entry, up to four ordered designation words,
the declared randomness source if any, two ordinary byte views, the requested
length and uses where applicable, the internal private source where applicable,
the public destination where applicable and the call site. Native code calls
the host operation that `hirsel_core_protected_io` marks. Eval uses the same
checked `ProtectedInvoke` operation and verifies its actual interpreted CoreIR
separately.

A native image carries one read-only table of qualified descriptors in its
sealed launch data. A descriptor is 184 bytes. It holds its version, the
recording class, the input and output counts, the witness, scratch, public and
stage sizes, the steps, the contract and implementation identities, the kernel
entry and the rows of its inputs and outputs. Each input row names the role,
capability, issuer class, length and record layout. Each output row names the
length, layout and rights of one child and the inputs whose origin it keeps.
A call must name a descriptor in that table. A row for a kernel that the image
does not contain has version 0 and denies access. So does an image without a table.

A descriptor also states the most stack that the kernel entry and all it calls take. The
link computes it from the machine code it places. A kernel that recurses, calls through a
pointer or calls a routine whose frame the link does not know is refused. When the entry
returns, on success or refusal, the runtime clears that much dead stack and every general
and vector register that a call may lose, and keeps only the status. A row that states no
depth denies access. A signal handled on the same stack while the kernel runs may leave a
copy of the registers below that depth.

For Eval and native admission the shared `InputGrant` supplies policy,
source length and the actual layout identity. Validation takes the total
requested result length. `ValidatedOutput` includes the result
`payload` and `public_len` in bytes.

The contract digest covers the reviewed meaning, form, witness, result,
recording class, disclosure, result rights and ordered roles including type,
length, capability and issuer class. Use SHA-256 over
`hirsel.protected-contract.v2\0` followed by the canonical ASCII fields.
Each ordinary role has four tokens `role capability class length`. The
`operator-provisioned` and `child-only` classes designate byte strings.
A role of a fixed-width payload uses `child-only@layout` with the layout
identity in lowercase hexadecimal, and the length of the payload. Only a reviewed result transition can confer child-only rights.
All rights on one slot must agree on its layout. The existing `ikm kdf` role
requires the independent review of its meaning and retains its exact derivation
and replay rules.

**Qualification.** The contract says what a kernel may do. The approval says which checked
code does it. The compiler derives each kernel's parts from the checked program: the
kernel, every function, constant, type, cleanup and named operation that it can reach, and
its contract. A part that the compiler cannot name, such as a call without one fixed
target, is refused.

An approval covers exactly four things: the source structure of those parts, the target, the
CPU features that the kernel is compiled for, and the build profile. Its identity is a
digest of them. Changing a helper at any depth changes the identity. Comments, line
positions and unrelated code do not.

An approval does not cover the compiler version or the emitted machine code, and it does not
vouch for the compiler itself. A build that refuses a kernel prints the compiler's identity
beside the difference for that reason.

`compiler/hirsel-compiler/check_core_reviews.hirsel` is the only copy of the approvals. The
toolchain is compiled with it. A build only reads it, and no command writes it.

| Constant | Each line |
| --- | --- |
| `QUALIFIED_KERNELS` | A build, a contract with its charges, or one part, and the kernels it approves. A build is a target, a feature set and a profile. |
| `AUTHORIZED_CONTRACTS` | What one protected contract may do, behind its identity. |
| `QUALIFIED_RECEIVERS` | One function or operation outside the kernels that receives a protected value, with the types it takes and returns and the runtime routines that it hands the value to. |

A kernel is approved for a build when its contract is authorized and the lines that name it
are exactly its build, its contract and charges, and the parts it reaches. A line that is
missing, left over or repeated refuses it. A contract without a kernel line authorizes no
code.

To approve a changed kernel:

1. Build the compiler from the edited tree, then a program that uses the kernel. The refusal
   names the kernel, says what changed and prints the lines to remove behind `-` and to add
   behind `+`.
2. Read the changed source. A new contract needs its own line in `AUTHORIZED_CONTRACTS`.
3. Edit the lines by hand. A line names all of its kernels, so add or remove the kernel's name
   where other kernels keep the line.
4. Build the compiler again and run the law `every_linked_kernel_is_the_reviewed_one`. It
   compares the whole table for every target and profile, and prints what still differs.
5. A person other than the author reviews the edit and the source change together.

`QUALIFIED_RECEIVERS` starts with four shared lines. Each names its members one by one and
gives the reason.

- `every open type` names the opaque types of core that hold nothing protected. Every other
  opaque type of core counts as protected, so a new one is refused until a line names what
  may receive it.
- `every receiver` names the storage routines that any receiver may use. The bytes of a
  protected value are overwritten before its storage is freed or reused, and the line says
  what overwrites them.
- `every mover` names the routines that pass a designation on, count or release its holders,
  narrow its uses or charge for a move. They read none of its bytes.
- `every holder` names the operations that take a value of any type, or a designation of any
  payload. They may use only the routines of the `every receiver` and `every mover` lines, and
  they may take only handles.
  Comparing two keys of a map does not count as using a routine, unless the key's type holds a
  protected value.

A protected value is a handle to a block of its own, so storage that grows moves the handle
and never the bytes. The exception is a type that holds its protected bits in place, such as
`Mask` of `core.ct`. A line marks it `inline`, and no shared line covers it: storing one in a
list is refused.

Every other receiver needs its own line. No module is exempt. A function with a body needs
no line for holding, passing, sharing or narrowing a value, because each step in the body is
checked. A step that hands the value to a routine, an operation or a protected call without
approval is refused.

An operation that the compiler or its runtime supplies is trusted by its name and signature,
even where the source shows a body for it. `core.ct.opaque_word` and
`core.ct.require_shape` are examples. **A change to what such an operation does changes no
line in this file.** The laws below cover its behaviour instead. An operation that no
line names is refused. A routine with numbered operations is approved for each number; a
number that is computed as the program runs is refused.

A native build refuses a kernel whose approval is missing or differs, and a receiver without
an approved line. The refusal names it, says what differs and prints the change that a
reviewer would have to approve. It shows no protected data, and the build never writes the
lines itself. A cached kernel is used only under the approval it was compiled with.

Core is compiled into the toolchain, and so are its approvals. `build --source-core`
refuses an edited core: testing the edit takes a compiler built from the edited tree.

Grants survive requalification for the same contract. Changed powers, roles, disclosures or
result rights require new authorization even under the same name. Missing evidence, a stale
dependency or an unaccounted target denies access. No caller-supplied callback, generic
reveal, or application-issued qualification is admitted.

Laws:

- a changed helper two calls away in another module changes the identity, and a comment, a
  moved line or an unrelated function does not;
- a kernel is refused by name for each part that its approval lacks, repeats or keeps after the
  kernel no longer reaches it;
- a kernel compiled under an old approval is compiled again before it is linked;
- a new function that reads a protected value is refused by name in any module, including one
  that only holds values;
- an operation or routine that is removed from a shared line is refused by name;
- the last release of a block that the program owns leaves none of the value in it;
- no key operation of the runtime leaves a secret in a freed block or dead stack frame, on
  success or refusal ([secrets.c](../../runtime/hirsel-direct-shells/tests/secrets.c));
- the credential comparisons accept only equal values, in a number of steps that does not
  depend on where two values differ;
- a protected call with the wrong role, length, issuer or holder reaches no kernel
  ([protected.c](../../runtime/hirsel-direct-shells/tests/protected.c)).

Before any private access or draw, check the recording class, evidence, complete
request, every live issuer and current holder in role order, requested result
and disclosure, exclusivity, destination capacity, stack room, cancellation and
charges. Origin alone conveys no rights. A wrong role, narrowed holder, stale
binding or wrong shape cannot cause a loan or delivery. Kernel views are the
ordered read-only inputs (one placeholder or internal source for zero keys),
witness, two ordinary operands, mutable scratch and mutable staged result.
The entry cannot suspend or retain views. [CT-1](core-crypto.md#ct-1-private-kernel-admission)
applies throughout, including helpers. Buffer lengths and addresses are public.
Private control flow, indexing, division, traps and data-dependent charges are
forbidden.

| Form | Completion |
| --- | --- |
| 0 | Seal a child with the checked length and allowed uses. |
| 1 | Append only the fixed reviewed disclosure, with a witness. |
| 2 | Return only whether two inputs match. |
| 3, 4 | Draw into private storage or seal the restricted internal result. |
| 5 | Seal the typed prefix and append exactly the reviewed public suffix. |
| 6 | Replace the exclusively borrowed first payload and append exactly the reviewed public suffix. |
| 7 | Read one frame of a stream, seal the counted child and append exactly the reviewed public suffix ([SECRET-7](#secret-7-plaintext-delivery)). |

Forms 5 and 6 have zero witness, recording class zero, fixed total result size,
non-null public destination, zero requested length and absent uses and private
source. The disclosure token `label:N` authorizes precisely the last N bytes,
with 0 < N < result size. Form 5 requires an exact transition to the prefix
length and child rights. It returns the new designation. Form 6 requires a
unique owned first slot with no other holder, outstanding backing alias or
overlapping operand. The prefix has that slot's exact length and layout.
The operation returns N and preserves the slot's rights. No rights transfer
from another operand.

Use checked arithmetic. The call pays one step. Prepay the remaining declared
steps and the per-block cost for the combined ordinary lengths. Reserve the
logical size of the child policy and private bytes plus temporary scratch,
witness and the entire staged result for form 5. An update reserves the whole staged result
in addition to the live slot. Preserve the existing derivation charges on
recording and replay. On success transfer only the retained child charge.
Recheck cancellation and exclusive ownership before publication. Publish the
private change and public suffix together. Refusal, trap or cancellation
publishes neither, preserves the prior payload and public destination, erases
private temporaries and refunds temporary and uncommitted storage.

## Recording and protected intake

Recording class zero is unsupported under recording or replay. At the outer
admission point, before provider issue, callback acceptance, receipt, buffering,
private access or a draw, deny the operation with no delivery. The host checks
the active provider group or standalone tape through `secret::protected::untaped`.
The transport must enforce the same check before starting the exchange.
Reject unsupported grants at entry admission. Never omit events selectively.
Class one preserves the existing derived delivery, including qualification,
ordered checks, public request and charges. Replay creates an inert designation
without executing the private body or contacting a provider. Class two is
reserved for the restricted internal seal.

Bind a protected source to the issuer, destination, operation and sole validator
before the first read, including framing, errors and redirects. A refresh role
cannot authorize a general send. Only validated, reviewed public facts may
escape. Transport permission, identity proof, account authorization and the
current credential generation are independent checks. Bind authenticated
ciphertext to layout, policy, account, purpose, issuer and current generation.
Reopening requires independent evidence of freshness. Unknown freshness or
uncertain prior consumption requires reconciliation or new authorization.
Neither a stored snapshot nor a designation is a reusable plaintext codec.

### Issuer binding

A bounded source binds its private reply only to the reviewed validator.
The source supplies the independent public expectation. A qualified combined
call returns a private record and staged facts. Only a successful validation
permits the two qualified extractions from that record. Each extraction
requires its own role and yields exactly one independently charged byte child.
The first has the access role and the second the renewal role. Neither can
serve as the issuer's comparison reference. No ordinary caller chooses the
reference, policy or destination.

The validator discloses one byte that says whether the reply was valid, then five facts:
account, payer, scope, expiry and generation. It discloses them only when all 104 public
bytes of the reply equal the caller's expectation, so the caller already holds each fact.
A refused reply gives a result of zeros. The `facts` of its line in
`AUTHORIZED_CONTRACTS` permit these 41 bytes.

The issuer holds both children and all facts privately until it has verified
the two distinct transitions and rechecked the live account, generation,
attempt, expiry, cancellation and authorization. A failure at either transition
discards all staging. Only the current registration holds the joint binding.
A binding compares the exact backing and rights in the required role without
reading the material or extending its lifetime. Disconnect or consumption
retires the binding. Restoration must establish freshness independently.

## Plaintext delivery

### SECRET-7: Plaintext delivery

A program may write the bytes of a secret to its standard output or to the standard input of
a child that it starts with `Exec` or `HostExec`. Each delivery passes three checks: the secret has that exact use, the
application root declares a rule for the use and the secret's source, and the caller holds the
live destination. The declaration is the only one: no command asks for it again.
`Stdout`, `Exec=host`, `tls_send`, `seal`, holding the secret and depending on a package give
none of them.

**Uses.** `stdout_plain` permits `stdout.send_secret`. `host_stdin(<role>)` permits
`exec.send_secret` to a child whose standard input is `Delivery(<role>)`. A role is 1 to 64
bytes of `a` to `z`, `0` to `9`, `_` and `-`. A policy holds at most one `host_stdin`.
`secret.narrow` can keep or drop them.

**Rules.** The application's program grants list each rule once:

```text
Disclose("host_stdin(helper) from terminal,stream")
Disclose("stdout_plain from vault,derived")
```

A rule is a use, ` from ` and one or more sources in this order, joined by `,`:

| Source | The secrets it covers |
|---|---|
| `terminal` | `tty.read_secret` |
| `stream` | the captures below, from standard input or a child's output |
| `vault` | a `Secret` grant with a `Sealed` source |
| `env` | a `Secret` grant with an `Environment` source |
| `cred` | the secrets of a `Cred` grant, whatever its source |
| `derived` | every derivation from another secret, and `unwrap` |
| `file` | a `Secret` grant with a `File` source, a pipe or a `.env` file |
| `seal` | `secret.seal` of bytes the program already holds |

One use has one rule. A rule needs the capabilities it uses: `Stdout` for `stdout_plain`,
`Exec` or `HostExec` for `host_stdin`, `ControllingTerminal` for `terminal`, and `Stdin`,
`Exec` or `HostExec` for `stream`. A secret whose uses hold `stdout_plain` or `host_stdin` is not made unless a rule
names that use and the secret's source. A build refuses a `Secret` or `Cred` binding of the
manifest without that rule, a launch refuses one that a `--grant` gives, and an operation of the
program returns its own error. A dependency cannot declare a rule for the application. A test
program declares its rules in its own grants. A rule applies in `run`, `test` and a built
executable, on Linux and macOS. A Windows target refuses it.

**In an App.** A Place declares the rule in its own manifest, next to the `Stdout` that it
covers, and calls `stdout.send_secret`. `hirsel dev` and `hirsel deploy` take it like any other
grant:

```text
grants: Some([Stdout, Disclose("stdout_plain from vault,seal")])
```

The rule travels in the recipe as the second value of that `Stdout` grant. The host checks each
send against the copy it read at launch, which the Place cannot reach.

A Place that holds `Exec` declares a `host_stdin` rule next to it, starts the child with
`Delivery(<role>)` as standard input, and calls `exec.send_secret`:

```text
grants: Some([
    Exec(policy: "tools.hdata", profiles: ["publish"]),
    Secret(parameter: "token", source: Sealed("token"), policy: "host_stdin(publish)"),
    Disclose("host_stdin(publish) from vault"),
])
```

`Exec` gives the Place a process of its own. The rule travels in the recipe after the profiles of
that `Exec` grant, and the review shows both. The host checks the start and each send against its
own copy of the rules.

**Warning: in an App, `stdout_plain` puts the secret in the host's log.** The log is on disk, and
anyone who can read it can read the secret. A Place has no output stream of its own, in a pack
worker or in a process of its own. Each line of its standard output goes to the error stream of the
host as one record, after `place[ID] stdout: `, where `ID` names that start of the Place. Control
bytes become `.`, and a line is split into records of 4 KiB. The end of a write ends its record.
That stream is the terminal under `hirsel dev`, and the journal of the host's unit on an installed
host. A write waits while that stream is full. Only the Place that writes waits, and the host holds
none of the output.

So a secret bound from the vault reaches the host's log when a rule lets it out, as one that the
Place seals itself does. Only output that the Place itself sends through `Stdout` or `Stderr` goes
there. A child process that inherits the standard output of its Place writes to the null device.

`hirsel logs`, `hirsel tail` and the telemetry export never carry standard output. A log collector
that the operator adds to the host sends the secret wherever it sends the rest of the journal. The
build and the review of a deploy show this warning beside the rule.

**Reads.** `ControllingTerminal` is the terminal of the caller's session, whatever the
standard streams are.

The `tty` module reads from that terminal.

```hirsel signatures core/tty
pub fn read_line(t: ControllingTerminal, prompt: String, until: Until) -> Result[Bytes, ReadError] waits
pub fn read_secret(t: ControllingTerminal, prompt: String, uses: String, until: Until) -> Result[Secret[Bytes], ReadError] waits
```

The `stdin` module reads from standard input.

```hirsel signatures core/stdin
pub fn capture_line(i: Stdin, uses: String, until: Until) -> Result[Option[Secret[Bytes]], delivery.IntakeError] waits
pub fn capture_fields(i: Stdin, secret_name: String, public_names: List[String], uses: String, until: Until) -> Result[Option[delivery.Fields], delivery.IntakeError] waits
```

`exec.capture_line` and `exec.capture_fields` are the same reads over a child's output pipe.
The terminal reads take one line of at most 1,024 bytes, and `read_secret` turns echo off
while it waits. A capture reads one frame into private storage and runs a
[SECRET-2](#secret-2-protected-invocation) kernel on it. The program sees only what the
reviewed contract discloses:

- `capture_line` seals one line of at most 1,024 bytes without its line feed. It discloses
  whether the line was accepted. An empty line is refused.
- `capture_fields` reads `name=value` lines up to an empty line, at most 4,096 bytes in all.
  It seals the value of `secret_name`, which must appear once and hold 1 to 1,024 bytes. It
  discloses the values of at most four `public_names`, each at most 256 bytes, or that a name
  is absent. Any other line stays private. A repeated name, a longer value or a NUL byte in a
  value refuses the frame, and nothing from it is disclosed.
  A frame that is damaged or cut short follows the same rules. Lines decide what is public: a
  sender that writes an unescaped line feed inside a secret, followed by a public name and
  `=`, has written a public line.

**Delivery.** `stdout.send_secret` and `exec.send_secret` take a `delivery.Message`: public
bytes and the secrets inserted at given marks. Every secret and every mark is checked before
the first byte is written. A refusal writes nothing and has `spent` false. A failure after a
write starts has `spent` true, and the recipient may hold part of the message.

**What a rule cannot promise.** The recipient holds the plaintext and may keep it or send it
anywhere. A role is the program's own name for a helper. It does not identify the file that
runs. The `Exec` policy selects that, or for `HostExec` the OS user's files and `PATH`. The
helper has the whole authority of that user. The build prints each rule with this warning, and
[`hirsel inspect --binary`](cli.md#embedded-policy) shows both without running the program.

**Recording.** A run that records or replays refuses all of these operations before it touches
the terminal, stream or child.

Laws:

- a secret without the exact use, or from a source the rule does not name, reaches no
  recipient, and the refused call writes nothing;
- one declared rule delivers a secret of each source it names, and of no other source;
- a child launched without the role, or with another one, receives nothing;
- a manifest binding with a delivery use that no rule covers makes no executable;
- two builds that differ only in a rule carry different policy records.

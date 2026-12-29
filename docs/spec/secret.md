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

The checker derives the identity from the type. The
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
- A public result that says that a value is empty or too long is a disclosure.
- The terminal and stream readers seal `Bytes`, whose length is public. Copying
  such a value into a bounded record later does not make its length private.

## Invocation

### SECRET-2: Protected invocation

A `secret fn` computes on the bytes of secrets. Any package can declare one. In its body
each `Secret` parameter is the payload itself: a view of the bytes for `Secret[Bytes]`, and
the value for a fixed-width payload. The body cannot show what it reads, and only a secret
whose rights name the function lets it read.

```hirsel
secret fn seal_tag(key: Secret[Bytes], message: Bytes, len: u64, uses: String) -> (u32, Secret[Bytes]) {
    let same = ct.eq_fixed(key, message)
    (ct.select_u32(same, 1, 0), ct.sealed(key))
}
```

**Header.** The header states all that the function takes and all that it can disclose. A
header that breaks one of these rules is refused at the function or the parameter:

- It reads one to four parameters of type `Secret[T]`, written with that name and not an alias.
- It takes at most two public operands. A `Bytes` or a `String` is one operand, and all
  fixed-width values together are one.
- It only reads its arguments, is not generic, a test or a kernel, and cannot wait.
- It returns fixed-width values, up to four new secrets, or a tuple of them. Public values and
  fixed-width secrets take at most 65,536 bytes together. Everything it returns outside a
  `Secret` is public. One `Secret[Bytes]` may come last.
- It takes a last `uses: String` exactly when it returns a `Secret`, and `len: u64` before
  `uses` exactly when it returns a `Secret[Bytes]`. The caller therefore chooses the length of new
  secret bytes, and the function cannot disclose anything by it.

**Body.** A body follows [CT-1](core-crypto.md#ct-1-private-kernel-admission), and so does every
function it calls. A payload cannot decide a branch, an index, a division, a trap or the number
of steps. `ct.sealed(bytes)` fills the returned `Secret[Bytes]`. Its argument must have exactly
`len` bytes, or the program traps.

**Rights.** A secret lets a `secret fn` read it only if its uses contain the right
`kernel(PACKAGE/MODULE.NAME)` of that function, with the package's identity, such as
`kernel(acme/vault@1/tokens.seal_tag)`. The owner of a secret names the right in
`secret.seal` or in the grant. `secret.narrow` removes a right and never adds one. A returned
secret has the rights in `uses`, and each of them must be a right of every secret that
the function read. No list in the compiler or in core approves a function.

**Call.** A call has the type `Result[R, SecretError]`, where `R` is the declared result. The
runtime checks the recording, the image's table, each secret and its rights, the sizes, the
stack room, cancellation and the charges before the body reads anything. A missing right, a
released secret or an active recording gives `Invalid`. A payload, an operand or a `len` of
more than 65,536 bytes gives `Capacity(requested: 65537, available: 65536)`, which states the
limit and does not tell the length. A refused call publishes nothing.

The call is charged for the steps of the body, which depend only on public sizes. Private
bytes are held in one staged block. Results leave it only after a last check of cancellation.
The runtime then erases the stage, the dead stack that the body used and every register that a
call may lose.

**Image.** An image carries one read-only table of the `secret fn`s that it links. A
descriptor has 184 bytes and holds the version, the right, the most stack that the function
and all it calls take, its code hash, its entry and the rows of its inputs and outputs. Each row states a length and a [layout](#secret-1-payload-layouts). A call
must name a descriptor in that table. A row with version 0 or no stack depth denies access, and
so does an image without a table.

The link computes the depth from the machine code it places. A function that recurses, calls
through a pointer or calls a routine whose frame the link does not know is refused. A signal
handled on the same stack while the body runs may leave a copy of the registers below that
depth.

The *code hash* of a `secret fn` is a SHA-256 over the machine code of the function and of every
function it can reach. Each function counts once, in the order of its first call, and a call
counts as the position of its callee in that order. The hash also covers the constants that this
code reads. It covers no address, so it changes when the function, a helper or a constant
changes, and stays when only other code of the program does.

A Linux executable, compiled or assembled from a recipe, also lists the right and code hash of
each linked `secret fn` in [a section of its own](exec.md#exec-11-a-standalone-executable-carries-its-policy-record).
[`hirsel inspect --binary`](cli.md#embedded-policy) prints that list. It informs a reader. It
approves and refuses nothing. A `.hirsel-mod` holds the right and code hash in its descriptor
table only.

Laws:

- a `secret fn` reads each payload layout, public operand and scalar as the caller wrote them,
  and its result equals the one computed by hand, on both architectures and in equal steps for
  different payloads;
- a header or body that could show a payload is refused, and the refusal names the rule;
- a secret whose uses name one `secret fn` is refused by another;
- a call with the wrong length, layout or holder, without stack room or under a recording
  reaches no body ([protected.c](../../runtime/hirsel-direct-shells/tests/protected.c));
- no key operation of the runtime leaves a secret in a freed block or dead stack frame, on
  success or refusal ([secrets.c](../../runtime/hirsel-direct-shells/tests/secrets.c)).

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

The runtime reads the private reply of a bounded source and validates it against the caller's
expectation, so no program sees the reply. Only a valid reply gives two new secrets, each
charged on its own. The first has the access role and the second the renewal role. Neither can
serve as the issuer's comparison reference. The caller chooses neither the reference nor the
policy.

The validator discloses one byte that says whether the reply was valid, then five facts:
account, payer, scope, expiry and generation. It discloses them only when all 104 public
bytes of the reply equal the caller's expectation, so the caller already holds each fact.
A refused reply gives a result of zeros.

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
while it waits. A capture reads one frame into private storage, and the
runtime parses it there. The program sees only this:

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

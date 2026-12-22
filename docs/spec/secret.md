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

The admitted layouts are byte strings and closed nominal records with exactly
two owned `Bytes` fields. For example, a record with fields `left` and `right`
owns both spans, even when their lengths differ. The layout identity binds the
qualified declaration and ordered field names and types. Hash the domain
`hirsel.secret-layout.v1\0` with SHA-256 followed by five UTF-8 strings, each
prefixed with its byte length as a little-endian u64. In order these are the
full canonical DefPath, first field name, `core@1/core/List[u8]`, second field
name and `core@1/core/List[u8]`. Each record role fixes
the two positive public lengths. Its private storage is the concatenation in
declaration order. The split and layout identity are trusted metadata outside
the bytes. There are no embedded pointers, padding, borrowed headers or shared
fields. A kernel borrows the entire contiguous region for the duration of one
call. Equal total length does not establish type or field bounds. Reject
unresolved layouts, borrowed fields, nested resources or designations,
recursive records, custom finalizers, and any shape whose size, lifetime or
cleanup cannot be established before access.

## Invocation

### SECRET-2: Protected invocation

A `secret fn` wrapper has one checked invocation. For two inputs its body
uses `protected.combine2(kernel, CONTRACT, left, right, a, b, mut out)` or
`protected.update2(kernel, CONTRACT, mut left, right, a, b, mut out)`.
The suffix names the arity from one through four. The kernel and contract
are statically bound. The token `mut` requires exclusive access at the call.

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

For Eval and native admission the shared `InputGrant` supplies policy,
source length and the actual `Payload`. A `Payload` is `Bytes` or
`Pair { layout: [u8; 32], first: u64, second: u64 }`. Validation takes the
total requested result length. `ValidatedOutput` includes the result
`payload` and `public_len` in bytes.

The contract digest covers the reviewed meaning, form, witness, result,
recording class, disclosure, result rights and ordered roles including type,
length, capability and issuer class. Use SHA-256 over
`hirsel.protected-contract.v2\0` followed by the canonical ASCII fields.
Each ordinary role has four tokens `role capability class length`. The
`operator-provisioned` and `child-only` classes designate byte strings.
A record role uses `child-only@layout.first.second` with a lowercase hexadecimal
32-byte layout identity and canonical decimal lengths whose checked sum equals
the role length. Only a reviewed result transition can confer child-only rights.
All rights on one slot must agree on its layout. The existing `ikm kdf` role
requires the independent review of its meaning and retains its exact derivation
and replay rules.

Qualification binds that contract to the closed implementation including
helpers, referenced data, actual call target, engine, target, CPU and profile.
Changed code requires new evidence. Grants survive requalification for the same
contract. Changed powers, roles, disclosures or result rights require new
authorization even under the same name. Missing evidence, a stale dependency
or an unaccounted target denies access. No caller-supplied callback, generic
reveal, or application-issued qualification is admitted.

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
| 1, 2 | Append only the fixed reviewed disclosure, with or without a witness respectively. |
| 3, 4 | Draw into private storage or seal the restricted internal result. |
| 5 | Seal the typed prefix and append exactly the reviewed public suffix. |
| 6 | Replace the exclusively borrowed first payload and append exactly the reviewed public suffix. |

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

The issuer holds both children and all facts privately until it has verified
the two distinct transitions and rechecked the live account, generation,
attempt, expiry, cancellation and authorization. A failure at either transition
discards all staging. Only the current registration holds the joint binding.
A binding compares the exact backing and rights in the required role without
reading the material or extending its lifetime. Disconnect or consumption
retires the binding. Restoration must establish freshness independently.

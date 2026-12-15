# HTTP upgrade origin policy

Build `OriginPolicy` with `origin_policy(take origins, require_origin)`. An
entry that cannot be parsed as a serialized origin returns `InvalidOrigin`
with its zero-based index. `native_origin()` supplies an empty allowlist and
permits a missing Origin. These policies use the existing
[upgrade rules](../../../docs/spec/http.md#websocket-origin-policy).

`granted_origin()` requires a verifier to derive the expected Origin from
a trusted grant. Use `is_granted(policy)` to identify this mode. For this
mode `origin_allowed` checks syntax only. Before sending 101 the verifier
must compare the expected bytes with the exact bytes returned by
`canonical_origin(input, view head)`. A missing, repeated or noncanonical
Origin returns `None`. Ordinary `wsock.server*` and `http.websocket_upgrade`
reject this policy with `Configuration`.

A canonical value starts with lowercase `https://`. The host has at most
253 bytes and contains lowercase ASCII letters, digits and hyphens in
dot-separated labels of 1–63 bytes. A label cannot start or end with a
hyphen, and the final label cannot be all digits. An explicit decimal
port must be 1–65535 without leading zeros and must differ from 443.
No other URL components or whitespace are allowed. The header may have
one space after the colon.

For cross-Unit handoff encode `origin_policy_parts(policy)` with
`codec.Codec[http_origin.OriginPolicyParts]`. The variants are
`Listed(List[String], bool)`, `Native` and `Granted`.
`origin_policy_from_parts(take parts)` revalidates listed entries.

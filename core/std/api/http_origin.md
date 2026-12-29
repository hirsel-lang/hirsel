# HTTP upgrade origin policy

[`wsock`](wsock.md) and [`http.websocket_upgrade`](http.md) apply the same
policy before sending 101. A refused Origin gets 403. Repeated Origin fields
are ambiguous and fail before the policy runs.

| Constructor | Accepted Origin |
|---|---|
| `native_origin()` | Absent |
| `any_origin()` | Absent or one value, including `null` |
| `origin_policy(take origins, require_origin)` | A listed value, or absence when `require_origin` is false |
| `custom_origin(check)` | Whatever `check(Option[View[Bytes]]) -> bool noalloc` admits |
| `granted_origin()` | One canonical HTTPS origin |

A list entry can be `*` for any supplied value, a serialized
`scheme://host[:port]`, or a host wildcard such as `https://*.example:443`.
The wildcard covers one or more labels. It excludes the bare suffix.
Match ASCII letters case-insensitively and spell the port exactly.
`InvalidOrigin(i)` identifies a malformed entry by zero-based index.

`is_granted(policy)` identifies the canonical HTTPS policy. The socket and
HTTP upgrade paths check syntax. Applications that bind a grant to an origin
compare the verified grant with the exact bytes from `canonical_origin(input,
view head)`. This returns `None` for missing, repeated or noncanonical fields.
Use lowercase `https://` and a lowercase DNS name, IPv4 address or bracketed
IPv6 literal. Explicit ports include 443. DNS labels allow lowercase letters,
digits and interior hyphens. The field permits one space after the colon.

The policy can cross Units directly, including a custom function.
`origin_policy_parts(policy)` returns `Some` of the serializable `OriginPolicyParts`
for `Native`, `Any`, `Granted` and `Listed(List[String], bool)`, or `None` for a
callback. `Listed` carries the origins followed by the `require_origin` flag.
`origin_policy_from_parts` revalidates list entries before use.

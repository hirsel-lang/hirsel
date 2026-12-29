# Cred

`std.cred` gives one credentials record whatever the key's source.
`credentials` fetches a fresh set from a
[`Cred` grant](../../../docs/spec/tls.md#tls-7-credential-grants). The secret
access key arrives sealed by the host, and the key id and session token are
public Strings. It reserves 128 bytes for the key id and 4096 for the token,
and if either value is longer it fetches once more with the reported lengths.
`expires_ns` is the expiry in nanoseconds since the Unix epoch.

```hirsel
pub type Credentials: send {
    access_key_id: String,
    secret: Secret[Bytes],
    session_token: String,
    expires_ns: u64,
}
pub fn credentials(c: Cred, until: Until) -> Result[Credentials, CredError] waits
pub fn from_secret(take access_key_id: String, take secret: Secret[Bytes], take session_token: String) -> Credentials noalloc
```

`from_secret` takes ownership of the key ID, sealed secret and session token.
It sets `expires_ns` to the maximum `u64` value for this static key. Each call to
`credentials` fetches anew. A key used for request signing by `hirsel.ai/s3`
needs the `kdf` use in its grant.

## Refreshing expiring credentials

```hirsel
pub type RefreshSettings {
    refresh_lead_s: Option[u64],
    retry_initial_ms: Option[u64],
}
pub type RefreshRefusal = Range(setting: String, value: u64, min: u64, max: u64)
    | RetryExceedsLead(setting: String, retry_ms: u64, lead_ms: u64)
pub type RenewalPolicy: send { lead_ms: u64, retry_ms: u64 }
pub opaque type RefreshSource: send
pub fn read_refresh_settings(input: Bytes, limits: data.Limits) -> Result[RefreshSettings, data.Report] noalloc
pub fn resolve_refresh(settings: RefreshSettings) -> Result[RenewalPolicy, RefreshRefusal] noalloc
pub fn refresh_source(grant: Cred, settings: RefreshSettings) -> Result[RefreshSource, RefreshRefusal] noalloc
pub fn renewal(source: RefreshSource) -> (Cred, RenewalPolicy) noalloc
pub fn refresh_wall_ms(expiry_ns: u64, policy: RenewalPolicy) -> u64 noalloc
pub fn refresh_retry(now: u64, expiry_ns: u64, backoff: u64, policy: RenewalPolicy) -> (u64, u64) noalloc
pub fn expired(c: Clock, expiry: u64) -> bool noalloc
```

`read_refresh_settings` decodes a `host_credentials.RefreshSettings` document
using the witness alias `"host_credentials"`. Decoding and checking the timing
are separate steps. `resolve_refresh` applies these defaults and inclusive bounds.

| Setting | Default | Minimum | Maximum |
|---|---:|---:|---:|
| `refresh_lead_s` | 300 s | 1 s | 18,446,744,073 s |
| `retry_initial_ms` | 100 ms | 1 ms | 18,446,744,073,709 ms |

The maxima keep each duration representable in nanoseconds. An out-of-range
value gives `Range`. A retry longer than the lead gives `RetryExceedsLead`.
Both refusals name the launch setting. `refresh_source` checks the settings
before the client starts and pairs the grant with the resulting policy.
`renewal` returns the grant and the policy, with both durations in milliseconds.

`refresh_wall_ms` rounds the expiry up to a whole wall-clock millisecond, then
subtracts the lead, stopping at zero. `refresh_retry` returns the next attempt
time and the next backoff in milliseconds. It caps the saturating sum of `now`
and `backoff` at the rounded expiry and doubles the backoff up to the lead.
`expired` compares the clock's wall milliseconds, converted to nanoseconds
with saturation, to the expiry. Equality counts as expired. The maximum
`u64` expiry always means the credential never expires.

Launch settings are documented in the operator reference.

- [`host.credentials.refresh_lead_s`](../../../docs/operator-settings.md#host-credentials-refresh-lead-s)
- [`host.credentials.retry_initial_ms`](../../../docs/operator-settings.md#host-credentials-retry-initial-ms)

# Cred

`std.cred` gives one credentials record whatever the key's source.
`credentials` fetches a fresh set from a
[`Cred` grant](../../../docs/spec/tls.md#tls-7-credential-grants). The secret
access key arrives sealed by the host, and the key id and session token are
public Strings. It reserves 128 bytes for the key id and 4096 for the token,
and if either value is longer it fetches once more with the reported lengths.
`expires_ns` is the expiry in nanoseconds since the Unix epoch.

```hirsel
pub fn from_secret(take access_key_id: String, take secret: Secret[Bytes], take session_token: String) -> Credentials noalloc
```

`from_secret` takes ownership of the key ID, sealed secret and session token.
It sets `expires_ns` to the maximum `u64` value for this static key.

Each call to `credentials` fetches anew. A key used for request signing by `hirsel.ai/s3`
needs the `kdf` use in its grant.

For an object client with expiring credentials, `refresh_source(grant, settings)`
checks the refresh lead and initial retry delay before the client starts.
`read_refresh_settings` decodes a document into `cred.RefreshSettings` using
the witness alias `"host_credentials"`.
The reference gives the defaults, units and refusal conditions.

- [`host.credentials.refresh_lead_s`](../../../docs/operator-settings.md#host-credentials-refresh-lead-s)
- [`host.credentials.retry_initial_ms`](../../../docs/operator-settings.md#host-credentials-retry-initial-ms)

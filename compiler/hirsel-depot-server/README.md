# Depot S3 cache

Select the entry ending in `/main/s3` or `/main/s3_private`. Bind the two directories
in order with `--grant ReadOnlyDir=CONFIG --grant Dir=DATA`. DATA must be a
checked writable mount. Give the service exclusive use of a disposable child
there. Keep the archive and shared storage roots outside this grant. Add
`--grant Tasks` for the connection tasks.

Both entries take the following positional arguments.

```text
LISTEN_IP TLS_NAME SIGNER_HEX WORK_BYTES CACHE_CHILD RAM_BYTES DISK_BYTES
```

Use a single child name beginning with `depot-cache-`. For example, append
`depot-cache-primary 134217728 8589934592` for 128 MiB of RAM and 8 GiB
of disk. Both budgets count object bytes. RAM must fit in 4 GiB. Metadata
is separately bounded to 16,384 resident keys and 4,096 ghost keys per tier.
Up to 24 connections are served at once, each holding one request and one
reply of at most `WORK_BYTES`. Authentication failures are answered there.
Authenticated requests reach the cache one at a time. The directory lock
excludes other processes. On restart Depot inventories the child, discards
interrupted writes, trims to budget and verifies each object when read.

S3 remains authoritative. Each mutable catalog lookup checks its current
ETag with HEAD. Immutable packs can be read locally, including ranges.
An object too large for a tier bypasses that tier. Each authenticated
dispatch logs cumulative request and byte counts to standard error. Compare
deltas for an individual lookup. Hit bytes count verified objects before
slicing, miss bytes count bytes filled from lower tiers and HEAD is separate.
A connection serves at most three requests with 500 ms for the next header.

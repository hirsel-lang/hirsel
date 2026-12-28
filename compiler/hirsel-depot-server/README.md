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

Use a single child name beginning with `depot-cache-`. For example,
append `depot-cache-primary 134217728 8589934592` for 128 MiB of RAM and
8 GiB of disk. Both budgets count object bytes. RAM must fit in 4 GiB.
Metadata is separately bounded to 16,384 resident keys and 4,096 ghost
keys per tier. Up to 24 connections are served at once, each within
three times `WORK_BYTES` plus 16 MiB. A connection does its own S3 and
disk I/O, hashing and signature checks. One owner task applies each
change to the cache index, so a slow object delays only its own client.
S3 conditional writes order catalog updates. An update verifies only the
listings that the replaced catalog did not already carry. The directory
lock excludes other processes. On restart Depot inventories the child,
discards interrupted writes, trims to budget and verifies each object
when read.

S3 remains authoritative. Each mutable catalog lookup checks its current
ETag with HEAD. Immutable packs can be read locally, including ranges.
An object too large for a tier bypasses that tier. Each authenticated
dispatch logs cumulative request and byte counts to standard error,
ending in its own method, kind, status and duration. Compare deltas for
an individual lookup only when no other request overlaps it. Hit bytes
count verified objects before slicing, miss bytes count bytes filled
from lower tiers and HEAD is separate. A connection serves at most 64
reads with 500 ms for the next header. A write or a refusal other than 404
closes it.

## S3 addresses

Set `CONFIG/endpoint` to an HTTP or HTTPS URL. Set `CONFIG/s3.addr` to the
numeric peer with the same port (80 for HTTP and 443 for HTTPS when omitted).
HTTPS checks the endpoint host against `CONFIG/roots.pem`. HTTP needs no roots.
The App network grant is unchanged.

With `artifacts` in `CONFIG/bucket`, `http://s3:9000/base` signs and requests
`/base/artifacts/KEY`. Supply `http://artifacts.s3:9000/base` to use virtual
hosting and request `/base/KEY`. In either case the signed Host includes the
explicit port. Omit credentials, query and fragment from the endpoint.

## Removing abandoned packs

The S3 entries leave every pack in place by default. To enable cleanup,
put `on` on a line by itself in `CONFIG/s3.sweep` and start the Depot with
that configuration. Remove the file to disable cleanup at the next start.
Other values prevent startup. The directory backend never sweeps.

Before enabling cleanup, give **one Depot process exclusive write access
to the bucket**. All publishers must go through that process, including
during a rollout. The lock on the local cache cannot coordinate separate
servers. Use an endpoint with consistent listings and reads. Grant
`s3:ListBucket` on the bucket and `s3:DeleteObject` on its objects in addition
to the existing read and write permissions. Allow an extra 256 MiB for
the background task and space for up to 100,000 candidate keys in the
cache owner.

The first sweep starts six hours after startup. Each round waits another
six hours before the next. Public packs and each private audience have
separate catalogs. Any builder's catalog can keep a pack. An incomplete
listing, unreadable catalog or invalid catalog stops deletion in that
namespace for the round. The sweep accepts up to 100,000 catalogs of at
most 16 MiB each and 100,000 packs per namespace. It attempts at most
1,000 deletions per namespace in a round.

A pack must be over seven days old by S3's `LastModified` and have been
seen unlisted by this process at least an hour earlier. A pack upload
(even a 412 for reuse) or a new catalog reference cancels that observation.
A restart forgets all observations. Check `depot-sweep` on standard error
for skipped namespaces and failed deletions. A failed deletion can be
retried in a later round.

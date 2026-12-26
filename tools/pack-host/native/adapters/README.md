# Packed grant providers

The packed runtime links core and Direct's wire and hash routines in one object.
Its entry points use the following launch and ownership rules.

- `run` installs the pack grant subset. Socket halves and secret references
  share a per-launch list under the config lock. Direct uses a socket table
  and separately managed secret backings.
- `ports` yields on the packed scheduler and withdraws a stack-owned request
  before cancellation can unwind the caller.
- `address` and `unix` match the launch rules directly. Pack rechecks assigned
  ports and pins Unix endpoints at connect time. `socket` polls while yielding
  to the packed scheduler. `udp` validates the whole batch before sending,
  refuses unsupported options and reports partial sends.
- `secret` accepts a single basic policy or a TLS destination, stores the
  policy inline and meters work outside the lock. `envelope` preserves the
  record's provenance in the header and lends the locked payload to core's
  envelope writer.

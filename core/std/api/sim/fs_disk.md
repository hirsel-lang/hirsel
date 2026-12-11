# Simulation filesystem disk model

The inode version model of `sim.fs` and the power-cut rule for a pending
durable write. `sim.fs` is the only intended caller; tests read `SECTOR`.

File versions share a sparse tree of 4 KiB pages. A write copies the
pages it touches and their paths to the root. Unwritten ranges read as
zeros. Each version tracks the intended and presented lengths, and only
pages with write damage store separate presented bytes. A scripted
writeback failure leaves the live tree readable and keeps a separate
recoverable root that excludes the failed write. Later writes update
both trees. Sync and crash use the recoverable tree for persistence.

A completed durable write projects its range into each earlier crash
image, including the durable base. The cut still chooses whether to keep
earlier buffered changes outside the range.

`tear` decides what a power cut keeps of one `Pending` write. Its
candidates are the write's `SECTOR`-byte sectors that differ from the bytes
before the write or lie past their end. With no candidate it draws nothing.
Otherwise it draws `pick(3)`: 0 keeps no candidate, 1 keeps every candidate,
and 2 draws one `pick(2)` per candidate in ascending order and keeps a
sector on 1. A kept sector past the old end extends the file, and a hole
before it reads as zeros. The returned `sim.world.Tear` lists the candidate
and kept extents as ascending `(offset, length)` runs.

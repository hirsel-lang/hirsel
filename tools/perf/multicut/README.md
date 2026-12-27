# MultiCut live harness

This package is a pure-Hirsel executable scaffold for the live MultiCut evidence lane.
The supported boundary exercised by the lane is `runner.cut_group_with` with explicit
ordered `runner.CutChannel` values, durable `store.Db` members, and a real
`runner.cut_member_on_epoched` receive path. Each transfer has a stable effect ID.

`runner.cut_group` is currently fail-closed and returns `Unavailable` at
`core/programs/runner/runner-cut-group.hirsel:967-978`. `cut_group_with` resolves
members using the supplied `places.resolve_cut` callback. The public Places wiring
required to provide a live `Promotable` cut and Fleet Pack GC pin to `ensure_from`
is not exposed as one supported multi-Place harness call yet.

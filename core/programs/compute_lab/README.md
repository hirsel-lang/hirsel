# Compute scheduling lab

This test-only workspace member has no grants. It exercises the Compute
desk through a scripted dispatcher and nonblocking transport. Fleet tests
can reuse the script without running a network. Neither this package nor
its offline receipt checker belongs in a helper's source workspace.

## Tower vectors

The MIT [Tower revision](https://github.com/tower-rs/tower/tree/df06d70dbea345facbffb5881fe8647f53bf424d)
has identical notices for Tower and tower-test. See [LICENSE-Tower](LICENSE-Tower).
Tower declares tokio-test 0.4. The [tokio-test 0.4.6 notice](https://github.com/tokio-rs/tokio/blob/b1ad42971fd0ea99fbb189127131d7a38d7dd0d5/tokio-test/LICENSE)
is preserved in [LICENSE-Tokio](LICENSE-Tokio). The mock and clock behavior
is expressed in Hirsel. No Rust helper implementation is linked.
The tests use synthetic data. The source files have no additional terms.
The selectors below follow `local/compute_lab@1/tower/`. The upstream
assertions supply the oracle. No Rust runtime or reference executable is
required.

| Selector | Source line | Observation | Intentional fault |
| --- | --- | --- | --- |
| empty | [P2C](https://github.com/tower-rs/tower/blob/df06d70dbea345facbffb5881fe8647f53bf424d/tower/src/balance/p2c/test.rs#L11) 11 | Pending without discovery | Report a phantom endpoint on an empty poll |
| single_endpoint | P2C 19 | Discover, block, allow one response, rearm, lose the endpoint, block | Ignore the matching stream loss |
| two_endpoints_with_equal_load | P2C 54 | A only, B only, both once, then pending on loss | Reverse the stable ID tie |
| ready_index_reset_after_removal | P2C 132 | Remove A from [A,B,C], swap C into index zero, choose B | Reuse index zero on the two-worker retry |
| default_decay | [Peak EWMA](https://github.com/tower-rs/tower/blob/df06d70dbea345facbffb5881fe8647f53bf424d/tower/src/load/peak_ewma.rs#L336) 336 | 10 ms at zero, then strictly between 9 and 10 ms at 100 ms and 8 and 9 ms at 200 ms | Freeze the retention factor at one |
| compound_decay | Peak EWMA 360 | 20 ms initially, starts at 100 and 200 ms above 20 and 40 ms respectively, replies at 300 and 400 ms give 400 and 200 ms, below 100 ms at 1.4 s and 100 µs at 11.4 s | Ignore pending calls |

`script` maps ServiceList, Disco, mock readiness and loss to Attach/Assume,
Offer and WorkerDown. A delivery reports the selected endpoint as IdSvc
does. A refused send observes a choice without spending a credit. The
removal case uses session seed 6 to reproduce ZeroRng's first and last
indices, with 1 ns added to every relative load to avoid a free sample.
The paused Clock tracks starts and CompleteOnResponse timestamps. Its
pending multiplier and zero idle baseline reproduce Tower's load oracle
on the production integer decay function.

## Integer clock oracle

For a 100 ms step, round the product of the preceding nanoseconds and
904837418 up after dividing by 1000000000. Starting at 10 million ns, the
two successive rounded values are 9048375 and 8187309. The desk keeps
the unobserved class at 10 million ns throughout.

Starting at 20 million ns gives 18096749 and 16374616. With the new
request and the outstanding calls the load multipliers are 2 and 3.
The two completion durations are (300 − 100) and (400 − 200) ms, each
200 million ns. One call remains at the first response and none at the
second, so the multipliers are 2 then 1. Compute keeps the measured
baseline through 11 seconds of idle time and uses the 20 million ns
class cost at age 30 seconds. A twofold charge on 2⁶³ ns saturates at
the maximum unsigned 64-bit value.

## Compute-specific checks

Compute registers the seeded draw and zero-duration recovery checks in
its [own manifest](../compute/hirsel.hdata). Run them with
`hirsel test --all core/programs/compute --rerun --json`.

Run the whole lab package with `hirsel test --all core/programs/compute_lab --rerun --json`.
The `selection` module checks the different Compute contract. A waiting
request competes by exact weight and class first. The exhaustive two-worker
case covers seeds 1 through 16 and all 15 nonempty subsets of four credits.
Other laws check exclusivity after refusal, redraw after both workers leave,
ready-index repair, path and dispatcher isolation, stream replacement, transit and
change ties, age expiry, cold cost, saturation and upward rounding. Compute
decays toward a measured baseline and uses a positive class cost while cold.
The Fleet placement simulator supplies completed exchanges to the same desk.

For an offline port review, save the successful JSON output as `positive.log`
and run each fault separately on a disposable copy with its exact selector.
Save each negative JSON result as `fault-<selector>.log` using just the final
name. With a Tower checkout at the pinned revision and that log directory under
the checkout root, run
`hirsel run core/programs/compute_lab --grant Stdout --grant Stderr --dir core/programs/compute_lab --dir TOWER --dir LOGS`
with both paths relative.
It checks the pinned source and fixture digests, selector coverage, actual
execution and failure sites. Review the vectors and rerun the controls when
the upstream version, clock, draws, eligibility or cost semantics change.

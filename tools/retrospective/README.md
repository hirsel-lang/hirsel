# Offline retrospective verification

Two opt-in packages that answer "did this business key take effect at most once?" from
recorded local Store history. Neither is a member of `core/programs`, nor imported by
an application, nor reached by default test discovery or Buck inputs. Nothing runs unless
it is invoked by the commands below.

- `observer` (`local/retrospective@1`, std only) decodes one bounded, typed case and
  returns a verdict: `held`, `violated`, `unexercised` or `incomplete`, or a refusal for
  invalid or conflicting input. It reads only the directory bound as `evidence`, read-only,
  and refuses a case file over 64 KiB before allocating it.
- `exercise` (`local/retrospective_exercise@1`) records real history from the Runner
  transfer workload in disposable Store directories under `out`, extracts each case with
  the read-only Store reader, and writes `settled/case`, `repeated/case` and
  `guarded/case`.

## Record

```sh
mkdir -p /tmp/retro-out
cd tools/retrospective/exercise
hirsel test --all . --offline --rerun --json \
  --exact local/retrospective_exercise@1/record/record_transfer_history \
  --rebind-dir out=/tmp/retro-out
```

One Store lifetime per workload variant:

1. A transfer's reply is cut after commit, so the client keeps a pending position.
2. The place reopens, and the pending position settles to the original effect.
3. A fresh stream sends the same key again.

The test asserts that the streams differ and that the read-only count and balances match
the replies. It also prints the store identity, the streams and the effect versions.
`repeated` is the unguarded workload, so the key is applied twice. `guarded` adds a
same-transaction check of the key's count and refuses the retry.

## Ask

```sh
cd tools/retrospective/observer
hirsel test --all . --offline --rerun --json \
  --exact local/retrospective@1/question/transfer_applied_once \
  --fixture evidence=/tmp/retro-out/settled
```

The test passes only on `held` with one application and prints the verdict as `stdout`:

| case | verdict |
|---|---|
| `settled` | `held … exercised=1 durable count=1` |
| `repeated` | `violated … exercised=2 witnesses=(0,V1,0)+(0,V2,0)` (test fails) |
| `guarded` | `held … exercised=1 durable count=1` |

Without `--fixture` the package is refused before it runs. Tests bound to a fixture
always execute, so replacing the case at the same path is read again on the next run.
A case over the bound prints `error case over the byte bound`.

The observer's control laws run with any `evidence` directory:

```sh
hirsel test --all . --offline --rerun --fixture evidence=/tmp/retro-out/settled
```

## Payment rules

`exercise` also compares rules for repeated payment requests. A request carries an
intent, a generation, the parties and an amount. Each rule decides whether to apply a
request, return the prior receipt or refuse it.

The choice math lives in `std.model` (`core/std/model-choice.hirsel`) and is pure and finite:

- `choose` picks the situation whose worst answer rules out the most distinct candidate
  rules. Ties go to fewer actions, then fewer altered facts, then the first situation.
  Duplicate candidates do not change the choice.
- `narrow` keeps the candidates that match an answer.
- `feasible` checks whether one action per visible situation can satisfy every row that
  shares it. On a conflict it returns a reduced witness, which `replays` re-checks.

Their table tests are in `core/std/tests/model_choice.hirsel`.

```sh
cd tools/retrospective/exercise
hirsel test --all . --offline --rerun --filter /policy/
```

The policy tests check:

- all 31 candidate subsets against a brute-force oracle;
- pairs of rules with `std.model`: the shortest action sequence on which they first
  disagree, and the exact depth and state bounds at which that sequence is found;
- that `std.prop` reduces a disagreement to its one essential change and replays it.
  A smaller substitution that only fails for some other reason is not accepted.

The Runner run reuses the crash and reopen lifetime from Record, with each rule as a
transaction:

```sh
mkdir -p /tmp/retro-pay
hirsel test --all . --offline --rerun --json \
  --exact local/retrospective_exercise@1/record/payment_rules_through_crash_reopen_and_a_fresh_stream \
  --rebind-dir out=/tmp/retro-pay
```

The run makes three payments:

1. Payment 1 is clean.
2. Payment 2's reply is cut, and the place reopens to settle it.
3. Payment 3 is sent while the place crashes, so it must not succeed.

A fresh stream then resends payment 2, which keeps its intent on a new stream. It then
resends payment 3, which has a new intent but the same amount and parties.

| rule | finding |
|---|---|
| intent and generation, same terms (`pay_scoped`) | holds |
| delivery only | payment 2 applied twice |
| content only | payment 2 swallowed: it returns payment 1's receipt |
| refuse every repeat | payment 2's settled retry is reported as a refusal |
| success without effect | payment 1 replies ok with no durable effect |

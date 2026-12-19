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
hirsel test . --offline --rerun --json \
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
hirsel test . --offline --rerun --json \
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
hirsel test . --offline --rerun --fixture evidence=/tmp/retro-out/settled
```

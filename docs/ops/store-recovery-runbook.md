# Store recovery

The native CLI supports a local sealed Directory restore followed by admission on a replacement host. Run both commands on that machine. Only the admission command uses the host context. The native CLI cannot publish a restore through the operator or from a Bucket profile.

Quiesce new writes through the serving owner before changing production routing. Keep the source, its raw MANIFEST or head, journal END records, claim and any externally acknowledged positions. Put operation receipts and verifier output on a separate volume. Record the StoreId and the first failed operation, including its file or key and offset when available.

If the release panicked, preserve its raw panic log, executable and detached debug data with the recovery evidence. Run [`hirsel prof symbolize PANIC-LOG IMAGE`](../building.md#symbolize-a-runtime-panic) offline against that exact executable.

Hirsel cannot capture a tape of a serving group: `hirsel tape capture` exits 75. If a tape already exists, keep it with its assembly pin and check it offline with `hirsel tape verify TAPE`. Treat it as [credential-bearing](../recording.md#credentials).

| Case | Evidence and action |
| --- | --- |
| R0. Writer holds LOCK or destination has EXPORT | For a served group, run `hirsel store backup --state STATE --group GROUP BACKUP` (custody defaults to `STATE`). For a stopped Directory, use `hirsel store backup DIR BACKUP --custody CUSTODY`. Exit 75 means a writer holds the store. Record the printed `pointer <sequence>:<digest>` outside the host and keep the sealed backup read-only. For an interrupted restore, look up the original operation and resume its approved attempt. Leave its fence in place. |
| R1. Fenced writer, uncertain publication or held stream slot | Read the operation with `hirsel op get OP --json`. Reconcile the current head, claim, epoch and acknowledged positions before admitting traffic. Match each outstanding call against its caller's operation or idempotency key. Preserve uncertainty if the evidence cannot identify the winner. |
| R2. Journal or END damage | Run `hirsel store verify COPY` on an isolated copy. Compare the first bad offset with the terminal END, the successor's bound and each external durable acknowledgement. A torn tail above a valid bound can recover. Damage inside a covered prefix or a missing END requires an independently verified boundary. Record the D6 case when the external ledger exceeds the recoverable prefix. Keep the original END. |
| R3. Pack, blob, MANIFEST or checkpoint damage | Save the verification fault. Inspect the backup or retained archive intervals. Restore a boundary whose entire graph verifies into an empty destination. Record any unprotected suffix. Opening with creation enabled on the damaged path can destroy evidence. |
| R4. Incorrect derived index | Check the copy with `hirsel store verify COPY --release EXE`. After physical verification succeeds, run `hirsel store repair STOPPED_COPY --release EXE` on a separate stopped copy. Repeat the release-backed check and compare the primary rows against preserved evidence before considering promotion. |
| R5. Bad logical write | Select the last good explicit branch version, or inspect the physical boundary returned for a time selector. Equal timestamps resolve in physical order. Compare the restored business rows with a trusted ledger. A verified restore still needs separate host admission and routing authority. |
| R6. Missing object | Re-read the archive binding, head, intervals and floor. A target below a newly advanced floor was reclaimed. A missing object still promised by the witnessed head is loss. Preserve that head, quarantine the affected interval, correct lifecycle deletion and obtain an independent healthy backup or a new verified base. |
| R7. Gap, lag, failed drill or ENOSPC | Record the last certified boundary and the open gap. Relieve pressure on the affected resource and restore sink access. After a poisoned write, reopen and verify a preserved copy. A new base begins a new interval. Drill it before advertising coverage. |

For planning estimates when a schema change rewrites rows, see [Schema evolution cost](schema-evolution-cost.md).

## Drill a backup or archive

Set `SOURCE` to the sealed backup directory and `CUSTODY` to the directory holding its restore grant. Add `--pointer "$POINTER"` to authorize a specific backup. For host admission, use `CHILD="$STATE/groups/$LEAF"`, where `STATE` is the replacement host's private state directory and `LEAF` is the [group directory name](../spec/launch.md). Create the parent directory first and leave the child absent or empty.

Run the drill from a directory that holds the backup, the custody directory and the new child. Give their paths relative to it. Keep the live source offline from selection through verification. Set `XDG_STATE_HOME` and `TMPDIR` to directories outside both stores. Keep the release executable and its identity with the external evidence.

```sh
hirsel store restore --from "$SOURCE" --custody "$CUSTODY" --target "version:main,$VERSION" --to "$CHILD" --plan --json > "$EVIDENCE/plan.json"
```

Read the selected physical boundary in `result`. Use the same selector to publish the child. For the most recent cut, replace `"version:main,$VERSION"` with `latest` in both commands.

```sh
hirsel store restore --from "$SOURCE" --custody "$CUSTODY" --target "version:main,$VERSION" --to "$CHILD" --json > "$EVIDENCE/restore.json"
hirsel store verify "$CHILD" --release "$EXE" > "$EVIDENCE/release-verify.txt"
```

Check that `result.boundary` matches the plan. Keep the v2 `Applied` reply intact, including its absolute `result.destination`, parent and child StoreIds, attempt, branch and timestamps, activation, release binding, asset generation and recipe. Preserve the source and verify the restored business rows independently.

## Adopt a verified child

Start the replacement host and sign in to its Catalog. Set `APP` to the directory containing `app.hirsel` or to an explicit composition file with one independent hosted Place. Use a fresh group on this host. Record the original `status --group NAME --json` value of `result.assembly` as `ASSEMBLY` before taking the source offline. Keep each decision outside both stores.

```sh
hirsel login "$STATE" --local
hirsel host adopt "@$EVIDENCE/restore.json" --as "$APP" --assembly "$ASSEMBLY" --context local --plan --json > "$EVIDENCE/adoption.json"
hirsel op inspect "@$EVIDENCE/adoption.json"
```

Compare the creation plan's `result.recovery` with the published child. The plan shows the destination relative to the selected host's state directory. Use the original release settings and the same `--package-store`, `--recipe` and `--code-store` arguments on both invocations when required. The assembly pin is required for an unactivated child or a release that recorded no executable digest. The host checks any recorded image digest, release binding and the actual opening report before serving the child.

Run the same admission without `--plan` to approve creation and send the objects requested by the host.

```sh
hirsel host adopt "@$EVIDENCE/restore.json" --as "$APP" --assembly "$ASSEMBLY" --context local --wait --json > "$EVIDENCE/admission.json"
```

If the command returns 75 with `AwaitDecision`, read `operation.id` as `OP` and inspect the new admission plan. Compare its requested grants and recipe, then use the exact `result.plan_digest` as `DIGEST`.

```sh
hirsel op inspect "$OP" --context local
hirsel op decide "$OP" --context local --approve "$DIGEST" --json
hirsel op get "$OP" --context local --wait --json
```

Check for `result.phase` equal to `installed` and `result.health` equal to `Serving`. Compare `result.store_id` with the published child's StoreId, and record `group`, `incarnation`, `birth`, `generation`, `activation`, `assembly` and `release_binding` under `result`. The serving generation is a counter on the replacement host, distinct from the restored asset digest in `recovery.generation`. The host starts the restored group's counters from the new Catalog and child StoreIds. Use the replacement Catalog in every operation ID. A group birth is its numeric incarnation. Managed Places have their own keys. Verify a read through the new serving owner before switching clients.

## Restore to a standalone Bucket

**`hirsel store restore` cannot write to a Bucket in this version.** It refuses a `--to @PROFILE.json` destination.

Put the destination profile in an operator-owned file under a trusted directory. Give the destination its own empty prefix and write credential. Supply the source Place and host stream coordinates from deployment configuration. Use JSON null for a namespace that is absent.

```json
{"location":{"endpoint":"https://objects.example.org","region":"auto","bucket":"recovery","prefix":"children/drill/"},"level":"bucket","source_place":null,"host_stream":null}
```

Set `HIRSEL_RESTORE_BUCKET_ACCESS_KEY_ID` and `HIRSEL_RESTORE_BUCKET_SECRET_ACCESS_KEY` for that prefix. Temporary credentials also need `HIRSEL_RESTORE_BUCKET_SESSION_TOKEN` and the RFC 3339 `HIRSEL_RESTORE_BUCKET_SESSION_EXPIRATION` it lapses at. Use `--to @/absolute/path/to/bucket.json` with the same plan and decision commands. If the commit reply is lost, `op get` can identify the published child from the destination with its own credential.

A Platform embedding that supplies Bucket backing can enroll the published child with `add_restored_bucket_group`. Quiesce writes before capturing the source and verify the backup against the last acknowledged boundary. Complete retirement of any parent group in the same Catalog before enrollment. Supply a scoped client for the published prefix and the retained release description. Keep the publication receipt and leave the destination unopened by other writers before enrollment. The native `hirsel host adopt` command accepts only a published Directory child. A streamed Bucket also requires host-owned credentials, a slot for the child, conditional ATTACH and acknowledgement of its current claim.

## Retire the old incarnation

Read the old incarnation from the pinned host. After moving clients and taking a final backup, prepare the retirement plan. The host keeps the store directory; add `--delete-store` to have it deleted once the group has drained, which the plan then shows as `"store": "delete"`. Wait for the phase `retired` before reusing the name or listener. Do not delete the store directory by hand to free the name.

```sh
hirsel host retire --group "$OLD_NAME@$OLD_INCARNATION" --context "$CONTEXT" --plan --json > "$EVIDENCE/retirement.json"
```

Show the saved plan with `hirsel op inspect "@$EVIDENCE/retirement.json"`. Check the group, the incarnation, the assembly, the StoreId and `store` against the incarnation you intend to retire. To compare the request on the host with the one you saved, run `hirsel op inspect ID --context "$CONTEXT"` with the operation ID that it shows. Then run the same command at a terminal without `--plan`, with `--delete-store` if the plan had it. It finds the same request, shows the plan again and retires the group once you type its name and incarnation.

```sh
hirsel host retire --group "$OLD_NAME@$OLD_INCARNATION" --context "$CONTEXT" --json > "$EVIDENCE/retired.json"
```

If the outcome is `Submitted`, the group is still retiring. Wait with the operation ID in that file: `hirsel op get ID --context "$CONTEXT" --wait --json`. If no complete answer came back, run the same command again.

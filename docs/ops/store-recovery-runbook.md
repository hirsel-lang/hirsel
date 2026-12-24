# Store recovery

**Not available in this version.** `hirsel host adopt` does not work yet, `hirsel op decide` decides the retirement of a group and can refuse a deployment, but takes no Store plan, `hirsel op get` and `hirsel op inspect` cannot read a Store operation from its store, and `hirsel store restore` takes neither a Bucket Place (`@PROFILE.json`) nor `--context`. You can restore a local sealed backup into an empty directory, as [below](#drill-a-backup-or-archive), but not bring the restored child into service on a host. Read the notice in each section before you start, and keep the source and its evidence.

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

For a sealed backup, set `SOURCE` to its directory and pass `--custody "$CUSTODY"` (plus `--pointer "$POINTER"` when authorizing a specific pointer rather than the custody's current anchor). For a Bucket Place, use a descriptor with the Place coordinates and checkpoint signer.

```json
{"endpoint":"https://s3.example.org","region":"us-east-1","bucket":"recovery","prefix":"west/","parent":"5ecfd92b020e2a1e0a6d81c54c6fdbda"}
```

Set `SOURCE=@/absolute/path/archive.json`. Supply the reader's `HIRSEL_RESTORE_PLACE_ACCESS_KEY_ID` and `HIRSEL_RESTORE_PLACE_SECRET_ACCESS_KEY` in the environment, plus `HIRSEL_RESTORE_PLACE_SESSION_TOKEN` and its RFC 3339 `HIRSEL_RESTORE_PLACE_SESSION_EXPIRATION` for temporary credentials. The CLI hands the key pair to the bucket helper on its secret-rights pipe, never in its environment. The drill requires read-only credentials.

Run the drill from a directory that holds the backup, the custody directory and the new child, and give their paths relative to it: `hirsel store` refuses an absolute local path here. Keep the live source offline from selection through verification. Set `XDG_STATE_HOME` and `TMPDIR` to directories outside both stores. Keep the release executable and its identity with the external evidence.

```sh
hirsel store restore --from "$SOURCE" --custody "$CUSTODY" --target "version:main,$VERSION" --to "$CHILD" --plan --json > "$EVIDENCE/plan.json"
hirsel op inspect "@$EVIDENCE/plan.json"
```

**`op decide` does not take a Store plan in this version, and `op get` does not read one.** `op inspect` shows the saved restore plan. To carry out a plan you accept, run the same restore again without `--plan`:

```sh
hirsel store restore --from "$SOURCE" --custody "$CUSTODY" --target "version:main,$VERSION" --to "$CHILD" --json > "$EVIDENCE/restore.json"
```

Check that `boundary` under `result` is the same in `plan.json` and `restore.json`. Then go on with `hirsel store verify` below. A Bucket Place source cannot be restored in this version.

Check the destination, parent StoreId, release binding, selected version and physical boundary. If they match the intended recovery, approve the saved plan. Use a new file for the decision.

```sh
hirsel op decide "@$EVIDENCE/plan.json" --approve "$EVIDENCE/decision.hdata" --json > "$EVIDENCE/restore.json"
hirsel store verify "$CHILD" --release "$EXE" > "$EVIDENCE/release-verify.txt"
```

If publication loses its reply, use `hirsel op get "@$EVIDENCE/plan.json" --json`. If publication is still pending, repeat `op decide` with the same plan and `--decision "$EVIDENCE/decision.hdata"`. A new plan allocates another attempt. Save the actual exit of each command. Preserve the receipt, the verifier identity and the exact data compared. Without independent source attestation, report "restored and verified; source equality unmeasured."

## Adopt a verified child

**`hirsel host adopt` does not work in this version, so these steps cannot be completed.** Do not start them during a recovery. Keep the verified child, its receipt and the old group as they are.

For a Directory child, prepare a deployment manifest with a fresh group name and restore into that group's directory, `STATE/groups/LEAF` ([launch.md "Group directories"](../spec/launch.md)). The host serves a group only from its group directory, and `hirsel host adopt` refuses a receipt whose Directory is elsewhere. Keep the receipt and each decision outside both stores.

If the host has collected the assembly, pass `--code-source /absolute/place.json`. Use the source Place profile on the adoption host and make its `HIRSEL_RESTORE_PLACE` reader credential available to the launcher. The launcher reads the selected recipe and missing objects from the profile's code prefix. The rebuilt artifact must match the assembly pin, when supplied, and the saved image digest for a Directory child.

```sh
hirsel host adopt "@$EVIDENCE/restore.json" --as "$GROUP" --context "$CONTEXT" --plan --json > "$EVIDENCE/adoption.json"
hirsel op inspect "@$EVIDENCE/adoption.json"
```

Compare the creation plan's child, parent, destination, release binding and attempt with the restore receipt. If they match, approve creation.

```sh
hirsel op decide "@$EVIDENCE/adoption.json" --context "$CONTEXT" --approve "$EVIDENCE/create.hdata" --wait --json > "$EVIDENCE/admission.json"
```

An exit of 75 with `AwaitDecision` can mean the host now holds an admission plan. Read the current stage with `hirsel op get "@$EVIDENCE/adoption.json" --context "$CONTEXT" --json`. Run `hirsel op decide OP --context "$CONTEXT" --wait` with the operation ID shown by inspect. Check the assembly, grants and plan digest at the terminal before entering a verdict. When planning adoption with `hirsel host adopt`, pass `--assembly HEX` to select among retained assemblies with the same image or to bootstrap an unactivated Store. The launcher checks the immutable assembly and the stopped child's recorded provenance. The host records the expected child identity and waits for the Place to open that Store before routing clients.

Read `hirsel status --group "$NEW_NAME@$NEW_INCARNATION" --context "$CONTEXT" --json` and compare its StoreId to the receipt. Exercise a service write, take a second backup through the serving Place and reopen a copy to check the written data. Keep the old incarnation and its evidence until these checks pass.

For a standalone Bucket child, pass `--set deploy.store=@/absolute/bucket.json` with the profile path on the host. The profile must match the published restore receipt. Supply `--assembly HEX` with the identity of the dedicated assembly that served the backup. For standalone Bucket recovery, take the backup from a dedicated release. The launcher uses its restore Bucket credentials to verify the child and the credential named by `host.bucket.cred=sealed:NAME` to open it for serving. The Catalog refuses a prefix whose claim has changed, a receipt whose release or origin differs, and a child whose parent's group still owns its Store. Retire a standalone Bucket with Keep. Fleet-managed Bucket adoption requires a signed Fleet seat.

To plan a restore on a host, add `--context "$CONTEXT"` to the restore command. Use absolute paths on that host and pass the same context to observation and approval commands. Copy the receipt locally for review before approving a write.

## Restore to a standalone Bucket

**`hirsel store restore` cannot write to a Bucket in this version.** It refuses a `--to @PROFILE.json` destination.

Put the destination profile in an operator-owned file under a trusted directory. Give the destination its own empty prefix and write credential. Supply the source Place and host stream coordinates from deployment configuration. Use JSON null for a namespace that is absent.

```json
{"location":{"endpoint":"https://objects.example.org","region":"auto","bucket":"recovery","prefix":"children/drill/"},"level":"bucket","source_place":null,"host_stream":null}
```

Set `HIRSEL_RESTORE_BUCKET_ACCESS_KEY_ID` and `HIRSEL_RESTORE_BUCKET_SECRET_ACCESS_KEY` for that prefix. Temporary credentials also need `HIRSEL_RESTORE_BUCKET_SESSION_TOKEN` and the RFC 3339 `HIRSEL_RESTORE_BUCKET_SESSION_EXPIRATION` it lapses at. Use `--to @/absolute/path/to/bucket.json` with the same plan and decision commands. If the commit reply is lost, `op get` can identify the published child from the destination with its own credential.

A Platform embedding that supplies Bucket backing can enroll the published child with `add_restored_bucket_group`. Quiesce writes before capturing the source and verify the backup against the last acknowledged boundary. Complete retirement of any parent group in the same Catalog before enrollment. Supply a scoped client for the published prefix and the retained release description. Keep the publication receipt and leave the destination unopened by other writers before enrollment. The process launcher admits Directory children as well as standalone restored Bucket children via `hirsel host adopt` on a host without a Fleet bucket (or via a signed Fleet seat on a Fleet host). A streamed Bucket also requires host-owned credentials, a slot for the child, conditional ATTACH and acknowledgement of its current claim.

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

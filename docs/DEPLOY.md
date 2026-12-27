# Deploy a Place

In this version, run the commands below on the host itself. The command line cannot connect from another machine yet.

Start with the `notes` project you ran locally in [Places](PLACES.md). You need a target host with enough memory to assemble and run the Place, an HTTPS hostname routed to it, a pinned operator context, and matching toolchain and host launch contracts.

For a single host, run `sudo hirsel up` on a Linux systemd host with cgroup v2. For multiple hosts, select an enrolled host in a Fleet founded on an external bucket from the start — a single-host install cannot add hosts later. See [Bare-box Fleet](fleet-and-scaling.md#bare-box-fleet-found-enroll-place-and-drain), [Starting the host](spec/launch.md#starting-the-host) and [Operator reads and pairing](spec/cli.md#operator-reads).

`app.hirsel` declares the App release. Your installation carries this guide offline as `hirsel docs show guide/deploy`. [Status](STATUS.md) lists platform readiness for Places and Fleet.

## Package the application and its web files

From the `notes` directory, check the project and generate bindings for this release.

```sh
hirsel test --all --grant Clock --grant Random --grant Telemetry --grant Tasks --grant Net
hirsel sdk ts . -o web/dist/sdk/main --browser-only
```

Edit the generated `app.hirsel` file in the `notes` directory (created by `hirsel new notes --place`). Substitute the HTTPS hostname you configured for `notes.example.com`. The host admits `https://notes.example.com` as the browser Origin and stages the `web` directory under the Place's read-only `web` grant. See [App composition](spec/app.md).

```text
pub fn compose() -> app.App {
    let notes = app.place("notes", ".")
    let web = http.site("notes.example.com", notes)
    app.new("notes", [
        app.host(notes, app.Process),
        app.memory(notes, 3221225472),
        app.place_assets(notes, "web", "web"),
        http.publish(web),
    ])
}
```

For this exercise, keep `.dev-issuer.jwk` on your workstation. The Place needs the public verifier in `auth.hirsel`, and `web/dist` contains the browser files. Give a production application its own credential binding and issuer.

## Pair a host context

Before deploying, save a context for the target host. On the host itself, sign in as the `hirsel` service user, which owns the operator socket. Any other user is refused, root included. The context is saved under that user's `HOME`, which must belong to that user and must not be writable by group or others:

```sh
sudo install -d -m 0700 -o hirsel -g hirsel /var/lib/hirsel-cli
sudo -u hirsel env HOME=/var/lib/hirsel-cli hirsel login /var/lib/hirsel --local
```

Login prints the host's catalog ID, saves the context as `local` and makes it the active one. With the same `HOME`, `hirsel op get host/CATALOG/REQUEST` reads one operation from the host. Add `--wait` to read it until it ends; Ctrl-C stops the wait and leaves the operation unchanged. `hirsel ps` lists the host's groups, `hirsel status --group NAME --ready` checks that one is serving, and `hirsel host show` reads the host's node ledger. All three only read.

This version can't connect as an operator from another machine yet. Signing in with `hirsel login HOST:PORT --invitation FILE` comes in a follow-up.

## Review and apply the plan

Set `HIRSEL_CONTEXT` to the name of the saved host context. Inspect the App, run the offline check, then ask the host for its plan. None of these commands changes the host:

```sh
hirsel inspect app.hirsel --json
hirsel deploy . --plan --offline
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan
```

A deployment from source has no plan file to approve: `hirsel op decide @FILE` does not accept its plan. You approve each step while the host holds it. Start the deployment:

```sh
hirsel deploy . --context "$HIRSEL_CONTEXT"
```

When a step needs your approval, the command exits 75 and changes nothing further. It prints two `next` commands with the operation ID, the plan digest and the revision filled in. Run the first and check the group, the stage and the grants. Then run the second to approve exactly that plan. Both exit 0:

```sh
hirsel op inspect "$OPERATION" --context "$HIRSEL_CONTEXT"
hirsel op decide "$OPERATION" --context "$HIRSEL_CONTEXT" --approve "$PLAN_DIGEST" --revision "$REVISION"
```

The host saves the approval. Run the same `hirsel deploy` again to continue to the next step. The first release of a Place stops at three stages:

| `stage` | What you approve |
|---|---|
| `creation` | the new group's name; its grants are not known yet |
| `admission` | the assembled release, with its `grants added` |
| `registration` | the release on the node that you choose for it |

At `registration`, choose the node before you approve. `hirsel fleet review` prints a `request_id`; pass it to `hirsel fleet place`. Use a place number that the node does not serve yet. Approve this stage without `--revision`, as the printed command does:

```sh
hirsel fleet review --group notes --registration "$OPERATION" --place 1 --node 1 --context "$HIRSEL_CONTEXT"
hirsel op decide "$OPERATION" --context "$HIRSEL_CONTEXT" --approve "$PLAN_DIGEST"
hirsel fleet place --request-id "$REQUEST_ID" --context "$HIRSEL_CONTEXT"
```

Read the operation back until it ends, then check that the group serves:

```sh
hirsel op get "$OPERATION" --context "$HIRSEL_CONTEXT" --wait
hirsel status --group notes --context "$HIRSEL_CONTEXT" --ready
```

The first command exits 0 when the release is installed. The second exits 0 when the group serves, and 1 while it is still starting; run it again then.

To refuse a step, run `hirsel op decide "$OPERATION"` at a terminal without `--approve`. See [Deciding a held deployment](spec/cli.md#deciding-a-held-deployment) and the [operator CLI](spec/cli.md#operator-reads).

## Check the live release

Open your HTTPS hostname in a browser. For this test deployment, run `hirsel dev token` in the original `notes` directory and paste the short-lived token into the sign-in form. Save a note and verify it appears in a second signed-in tab.

For each later release, remove `web/dist/sdk/main` and generate the bindings again. Name the deployment revision that you replace, which `hirsel status --group notes` shows as `revision`, in every `hirsel deploy` command of that release:

```sh
hirsel deploy . --context "$HIRSEL_CONTEXT" --set "deploy.previous_revision=$PREVIOUS" --plan
hirsel deploy . --context "$HIRSEL_CONTEXT" --set "deploy.previous_revision=$PREVIOUS"
```

The host holds a later release only when it needs a decision, for example for a new grant. Otherwise the second command installs it and exits 0. After you approve a hold, run the same command again: it resumes that release until it is installed.

If the host refuses a first release, `hirsel status --group notes` has no revision to show. Take `PREVIOUS` from the `revision` that `hirsel deploy` printed with the refusal, fix the program, and deploy as above.

See the [launch specification](spec/launch.md) for admission, Store preparation and cutovers.

## Upgrade and connection-continuity guarantees

Hirsel separates three distinct upgrade boundaries. None promises arbitrary root-process migration or cross-kernel live socket continuity:

| Tier | What survives | What resets or closes | Spec |
| --- | --- | --- | --- |
| **1. Listener custody (parent / launcher)** | The parent keeps the public listening socket and its kernel backlog open across child swaps (`LISTEN_FDS` / ingress hand-off). | Established connections belong to the child that accepted them and end when that child stops. | [Launch](spec/launch.md#the-dev-loop) |
| **2. Resident transport owner (`Loader`)** | A resident process or unit keeps established sockets and memory open while swapping typed guest logic via `code.checked` + `code.activate`. A failed check leaves the active generation serving. | Only the replaced guest generation is retired once no call references it. | [Packing](spec/packing.md#pack-14-loading-and-calling-an-entry) |
| **3. Packed Runner switch & Fleet tenure** | Quiet Runner sessions whose `Wants` match the candidate rebind in place. | Other packed sessions finish granted jobs then close with WebSocket `1012` to reconnect. A Fleet tenure change resets `PlaceSessionStream` sessions bound to the old tenure. | [Packing](spec/packing.md#pack-17-runner-installed-image-and-place-instance) · [Fleet](spec/fleet.md#reliable-place-data-links-hirsel-place-data2) |

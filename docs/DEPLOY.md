# Deploy a Place

On the host itself, the command line in this version signs in and reads operations, groups and the node ledger. It refuses the commands below that change a host through a saved context, and it cannot connect from another machine yet.

Start with the `notes` project you ran locally in [Places](PLACES.md). You need a target host with enough memory to assemble and run the Place, an HTTPS hostname routed to it, a pinned operator context, and matching toolchain and host launch contracts.

For a single host, run `sudo hirsel up` on a Linux systemd host with cgroup v2. For multiple hosts, select an enrolled host in a Fleet founded on an external bucket from the start — a single-host install cannot add hosts later. See [Bare-box Fleet](fleet-and-scaling.md#bare-box-fleet-found-enroll-place-and-drain), [Starting the host](spec/launch.md#starting-the-host) and [Operator reads and pairing](spec/cli.md#operator-reads).

`app.hirsel` declares the App release. Your installation carries this guide offline as `hirsel docs show guide/deploy`. [Status](STATUS.md) lists platform readiness for Places and Fleet.

## Package the application and its web files

From the `notes` directory, check the project and generate bindings for this release.

```sh
hirsel test --all --grant Clock --grant Random --grant Telemetry --grant Tasks --grant Net
hirsel sdk ts . -o web/dist/sdk/main
```

Edit the generated `app.hirsel` file in the `notes` directory (created by `hirsel new notes --place`). Substitute the HTTPS hostname you configured for `notes.example.com`. The host admits `https://notes.example.com` as the browser Origin and stages `web/dist` under the Place's read-only `web` grant. See [App composition](spec/app.md).

```text
pub fn compose() -> app.App {
    let notes = app.place("notes", ".")
    let web = http.site("notes.example.com", notes)
    app.new("notes", [
        app.host(notes, app.Process),
        app.memory(notes, 3221225472),
        app.place_assets(notes, "web", "web/dist"),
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

Set `HIRSEL_CONTEXT` to the name of the saved host context. Inspect the App plan and run the offline check before submitting the plan. Then read the saved plan and verify the destination, release and grants before approving it.

```sh
hirsel inspect app.hirsel --json
hirsel deploy . --plan --offline
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan --json > deploy-plan.json
hirsel op inspect @deploy-plan.json
hirsel op decide @deploy-plan.json --context "$HIRSEL_CONTEXT" --wait
```

This version has no `--wait` for `hirsel op decide`, so leave it out of the last command. It approves a later release of an installed group. It cannot approve a new group or a release that holds triggers, only [refuse](spec/cli.md#deciding-a-held-deployment) them.

If the host holds another stage, inspect the current operation with `hirsel op get host/CATALOG/REQUEST --context "$HIRSEL_CONTEXT" --json`, using the operation ID that `hirsel op inspect @deploy-plan.json` shows. See the [operator CLI](spec/cli.md#operator-reads).

## Check the live release

Open your HTTPS hostname in a browser. For this test deployment, run `hirsel dev token` in the original `notes` directory and paste the short-lived token into the sign-in form. Save a note and verify it appears in a second signed-in tab. For each later release, regenerate the bindings and review a new plan. See the [launch specification](spec/launch.md) for admission, Store preparation and cutovers.

## Upgrade and connection-continuity guarantees

Hirsel separates three distinct upgrade boundaries. None promises arbitrary root-process migration or cross-kernel live socket continuity:

| Tier | What survives | What resets or closes | Spec |
| --- | --- | --- | --- |
| **1. Listener custody (parent / launcher)** | The parent keeps the public listening socket and its kernel backlog open across child swaps (`LISTEN_FDS` / ingress hand-off). | Established connections belong to the child that accepted them and end when that child stops. | [Launch](spec/launch.md#the-dev-loop) |
| **2. Resident transport owner (`Loader`)** | A resident process or unit keeps established sockets and memory open while swapping typed guest logic via `code.checked` + `code.activate`. A failed check leaves the active generation serving. | Only the replaced guest generation is retired once no call references it. | [Packing](spec/packing.md#pack-14-loading-and-calling-an-entry) |
| **3. Packed Runner switch & Fleet tenure** | Quiet Runner sessions whose `Wants` match the candidate rebind in place. | Other packed sessions finish granted jobs then close with WebSocket `1012` to reconnect. A Fleet tenure change resets `PlaceSessionStream` sessions bound to the old tenure. | [Packing](spec/packing.md#pack-17-runner-installed-image-and-place-instance) · [Fleet](spec/fleet.md#reliable-place-data-links-hirsel-place-data2) |

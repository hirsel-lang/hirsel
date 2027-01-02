# Deploy a Place

Start with the `notes` project you ran locally in [Places](PLACES.md). You need a target host with enough memory to assemble and run the Place, an HTTPS hostname routed to it, a pinned operator context, and matching toolchain and host launch contracts.

For a single host, run `sudo hirsel up` on a Linux systemd host with cgroup v2. For multiple hosts, select an enrolled host in a Fleet founded on an external bucket from the start — a single-host install cannot add hosts later. See [Bare-box Fleet](fleet-and-scaling.md#bare-box-fleet-found-enroll-place-and-drain), [Starting the host](spec/launch.md#starting-the-host) and [Operator reads and pairing](spec/cli.md#operator-reads).

`app.hirsel` declares the App release. Your installation carries this guide offline as `hirsel docs show guide/deploy`. [Status](STATUS.md) lists platform readiness for Places and Fleet.

## Package the application and its web files

From the `notes` directory, check the project and generate bindings for this release.

```sh
hirsel test --all
hirsel sdk ts . -o web/dist/sdk/main --browser-only
```

Set `apps: [("app.hirsel", "notes")],` inside `pkg_v1.Package(` in `hirsel.hdata` to give the release the key `notes`.

Edit the generated `app.hirsel` file in the `notes` directory (created by `hirsel new notes --place`). Substitute the HTTPS hostname you configured for `notes.example.com`. The host admits `https://notes.example.com` as the browser Origin and stages the `web` directory under the Place's read-only `web` grant. See [App composition](spec/app.md).

```text
pub fn compose() -> List[app.Decl] {
    let notes = app.program("notes", ".")
    let web = http.site("notes.example.com", notes)
    [
        app.host(notes),
        app.memory(notes, 3221225472),
        app.assets(notes, "web", "web"),
        app.sdk(notes, "ts", "web/dist/sdk/main"),
        http.publish(web),
    ]
}
```

For this exercise, keep `.dev-issuer.jwk` on your workstation. The Place needs the public verifier in `auth.hirsel`, and `web/dist` contains the browser files. Give a production application its own credential binding and issuer.

## Pair a host context

Before deploying, save a context for the target host. On the host itself, sign in as the `hirsel` service user, which owns the operator socket. Any other user is refused, root included. The context is saved under that user's `HOME`; that folder and the ones in it may have any owner or mode that lets the user in, and may be symbolic links:

```sh
sudo install -d -m 0700 -o hirsel -g hirsel /var/lib/hirsel-cli
sudo -u hirsel env HOME=/var/lib/hirsel-cli hirsel login /var/lib/hirsel --local
```

Login prints the host's catalog ID, saves the context as `local` and makes it the active one. With the same `HOME`, `hirsel op get host/CATALOG/REQUEST` reads one operation from the host. Add `--wait` to read it until it ends; Ctrl-C stops the wait and leaves the operation unchanged. `hirsel ps` lists the host's groups, `hirsel status --group NAME --ready` checks that one is serving, and `hirsel host show` reads the host's node ledger. All three only read.

To connect from another machine instead, mint an invitation on the host and sign in remotely with `hirsel login HOST:PORT --invitation FILE`.

## Enable automatic HTTPS

With ports 80 and 443 reachable for your DNS name, the host's built-in `certs@1` Place automatically obtains and renews Let's Encrypt certificates for every hostname published by deployed Apps.

First, after the initial `sudo hirsel up` has created the sealed vault in `/var/lib/hirsel`, derive and install edge key generation `1` as the `hirsel` service user:

```sh
RECIPIENT=$(sudo -u hirsel hirsel secret status --state /var/lib/hirsel \
  | sed -n 's/.*recipient=\([0-9a-f]*\).*/\1/p')
sudo -u hirsel hirsel secret edge-key 1 --recipient "$RECIPIENT" --state /var/lib/hirsel \
  | sudo -u hirsel hirsel secret set edge.1 --encrypted --state /var/lib/hirsel
```

Next, write a `host_v1.Host` settings file readable by the `hirsel` user (for example `/var/lib/hirsel/host.hdata`, `hirsel:hirsel`, mode `0600`):

```hdata
host_v1.Host(
    edge: Some(EdgeSettings(kek: [1])),
    certs: Some(CertSettings(
        contact: Some("mailto:ops@example.com"),
        terms_agreed: Some(true),
    )),
)
```

`directory` defaults to Let's Encrypt production (`https://acme-v02.api.letsencrypt.org/directory`). To test against staging first, add `directory: Some("https://acme-staging-v02.api.letsencrypt.org/directory"),`. For wildcard hostnames or DNS-01 challenges (Cloudflare or Route 53), add a `dns` list; see [Certificate service](operator-settings.md#certificate-service) and [Certs](spec/certs.md).

Apply the settings file with `hirsel up --settings`. This updates `hirsel.service` to pass `--settings /var/lib/hirsel/host.hdata` to `hirsel host run`, reloads systemd, and restarts the host:

```sh
sudo hirsel up --settings /var/lib/hirsel/host.hdata
```

Verify that `certs@1` is running on the host:

```sh
hirsel status --group certs@1 --context "$HIRSEL_CONTEXT"
```

## Review and apply the plan

Set `HIRSEL_CONTEXT` to the name of the saved host context. Inspect the App, run the offline check, then ask the host for its plan. None of these commands changes the host:

```sh
hirsel inspect app.hirsel --json
hirsel deploy . --plan --offline
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan
```

Then deploy. The command submits the release, approves it with the authority of your context, chooses a place for it and waits until it serves:

```sh
hirsel deploy . --context "$HIRSEL_CONTEXT"
hirsel status --group notes --context "$HIRSEL_CONTEXT" --ready
```

The second command exits 0 when the group serves. In a Fleet, a new App goes to the controller node. Add `--node N` for another node and `--place P` for a certain place number. If the command is interrupted, run it again: it continues the release that the host saved. To be sure that it is the same request, give both runs one `--request-id` of 32 hexadecimal digits.

To approve each release yourself, set `host.operator.require_approval=1` on the host. A deploy then builds the release, exits 75 before the installed App changes, and prints two `next` commands with the operation ID and the digest filled in. Run the first and check the groups, the grants and, for a new App in a Fleet, the node and Place. Then run the second to approve exactly that:

```sh
hirsel op inspect "$OPERATION" --context "$HIRSEL_CONTEXT"
hirsel op decide "$OPERATION" --context "$HIRSEL_CONTEXT" --approve "$PLAN_DIGEST"
```

The second command covers every member of the App and installs the release. If it is interrupted, run it again: the approval is saved on the host. An update that changes Place classes asks for them first and can ask once more after the build. With `--yes`, a deploy approves the release itself. To refuse it, run `hirsel op decide "$OPERATION"` at a terminal without `--approve`. `hirsel op decide @FILE` does not accept the plan of a deployment from source. See [Submitting a release](spec/cli.md#submitting-a-release) and [Deciding a held deployment](spec/cli.md#deciding-a-held-deployment).

## Check the live release

Open your HTTPS hostname in a browser. For this test deployment, run `hirsel dev token` in the original `notes` directory and paste the short-lived token into the sign-in form. Save a note and verify it appears in a second signed-in tab.

For each later release, remove `web/dist/sdk/main`, generate the bindings again and run the same command:

```sh
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan
hirsel deploy . --context "$HIRSEL_CONTEXT"
```

The release replaces the revision that the host holds. When others deploy the same App, name the revision that you mean to replace with `--set "deploy.previous_revision=$REVISION"`. The deploy is then refused if the host holds another one. `hirsel status --group notes` shows the current `revision`.

To return to an earlier revision, plan the rollback, read the plan and submit it:

```sh
hirsel rollback --revision "$REVISION" --context "$HIRSEL_CONTEXT" --plan-out rollback.json
hirsel op decide @rollback.json --context "$HIRSEL_CONTEXT" --wait
```

An App deployed from source has no installation record, so `hirsel call --instance` does not find it. Call it with `hirsel call --url` and the address of its site.

See the [launch specification](spec/launch.md) for admission, Store preparation and cutovers.

## Upgrade and connection-continuity guarantees

Hirsel separates three distinct upgrade boundaries. None promises arbitrary root-process migration or cross-kernel live socket continuity:

| Tier | What survives | What resets or closes | Spec |
| --- | --- | --- | --- |
| **1. Listener custody (parent / launcher)** | The parent keeps the public listening socket and its kernel backlog open across child swaps (`LISTEN_FDS` / ingress hand-off). | Established connections belong to the child that accepted them and end when that child stops. | [Launch](spec/launch.md#the-dev-loop) |
| **2. Resident transport owner (`Loader`)** | A resident process or unit keeps established sockets and memory open while swapping typed guest logic via `code.checked` + `code.activate`. A failed check leaves the active generation serving. | Only the replaced guest generation is retired once no call references it. | [Packing](spec/packing.md#pack-14-loading-and-calling-an-entry) |
| **3. Packed Runner switch & Fleet tenure** | Quiet Runner sessions whose `Wants` match the candidate rebind in place. | Other packed sessions finish granted jobs then close with WebSocket `1012` to reconnect. A Fleet tenure change resets `PlaceSessionStream` sessions bound to the old tenure. | [Packing](spec/packing.md#pack-17-runner-installed-image-and-place-instance) · [Fleet](spec/fleet.md#reliable-place-data-links-hirsel-place-data2) |

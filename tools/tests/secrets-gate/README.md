# Installed secret checks

This program uses an installed `hirsel` the way an operator and a package author would. It seals
synthetic values, builds small consumers of them and checks what each may do. Every value here is
made up, or comes from a published test vector. Nothing contacts a deployment.

Run from the checkout root. `openssl` and util-linux `script` must be installed:

```bash
set -eu
h=$(realpath "$HIRSEL_BIN")
mkdir -p target
work=$(mktemp -d target/secrets-gate.XXXXXXXX)
mkdir "$work/files"
profile() {
  printf '("%s", Profile(image: "%s", argv0: "%s", args: [[Rest]], env: [("PATH", Fixed("/usr/bin:/bin")), ("HOME", Fixed("%s")), ("HIRSEL_CACHE_DIR", Fixed("%s")), ("HIRSEL", Fixed("%s")), ("HIRSEL_MAX_JOBS", Fixed("2")), ("XDG_CONFIG_HOME", Caller)], dirs: [("work", "%s")])),' \
    "$1" "$2" "$1" "$HOME" "${HIRSEL_CACHE_DIR:-$HOME/.cache/hirsel}" "$h" "$PWD/$work/files"
}
printf 'exec_v1.Policy(profiles: [%s%s])\n' \
  "$(profile hirsel "$h")" "$(profile bash "$(realpath /usr/bin/bash)")" > "$work/exec.hdata"
"$h" run tools/tests/secrets-gate --frozen --grant Tasks --grant Stderr \
  --grant "Exec=$work/exec.hdata hirsel,bash" --dir . --dir "$work/files" -- "$PWD/$work/files" \
  mac_sha256 mac_sha384 mac_sha512 protocols library render streams delivery grant grant_run terminal
```

Name one or more checks. Each needs a fresh work directory if it is run twice. `state`,
`inventory`, `terminal_set` and `app_manifest` all use the same state directory, so give each its
own work directory.

`XDG_CONFIG_HOME` always points inside the work directory, so no check reads or writes the
operator's own host key. On a machine with a TPM, `hirsel secret init` seals that key with
`systemd-creds`, which can need privileges. Nightly skips `state` and `inventory` there with a
warning.

Every command's output is searched for the synthetic operator values as text, hex and Base64.
So is every file of a sealed state directory.

Nightly runs these:

| check | proves |
|---|---|
| `state` | `hirsel secret` with `--state` seals, rotates, reopens and recovers a value across processes. A repeated set, a wrong generation, name, recipient or recovery key, an empty value and an escaping name are refused and leave every stored byte unchanged. Another host cannot open the state until it recovers it, and the recipient survives recovery. |
| `inventory` | `hirsel secret status --json` lists each sealed name with its generation and no value. |
| `mac_sha256`, `mac_sha384`, `mac_sha512` | Each HMAC gives the published RFC 4231 tag, verification refuses a changed message, and a key for another use is refused. |
| `protocols` | Signing, wrapping, TLS server and ticket keys each refuse the other uses. A changed wrapped key does not open. |
| `library` | A separate library package uses secrets through ordinary functions, with no App or Runner. Rights only narrow, and protocol keys keep their purpose. Revealing, formatting, comparing or converting a secret does not compile, and neither does a program's own `secret fn` or qualified call. |
| `render` | `secret.render` answers `[secret]` in a program that seals nothing for TLS. |
| `streams` | SCRAM and bearer writes to a peer that is not a verified TLS stream send no byte. |
| `delivery` | An HTTPS request delivers a bearer to a verified TLS peer while its rendered form shows `[secret]`. A key for another host name sends no request. |
| `grant` | A built program receives its secret from the granted file at each start, under the granted policy. An ungranted parameter does not build, and a missing file refuses the start. |
| `grant_run` | `hirsel run` gives a program its secret from a `Secret` grant, under the granted policy. |
| `terminal` | `stdin.read_secret` reads one hidden line from a terminal into a usable key, and answers `NotTerminal` for other input. |

The installed command does not serve these yet. Move a check into the nightly step when it passes.

| check | waits for |
|---|---|
| `mac_sha1` | a Direct shell with sealed derivation |
| `digest`, `argon2id`, `agreement` | a Direct shell with sealed derivation and reusable agreement keys |
| `redactor` | a Direct shell with `secret.Redactor` |
| `base64` | a Direct shell with sealed derivation and `secret.Redactor`, which shows the result |
| `grant_verify` | the `verify` policy in a `Secret` build grant |
| `terminal_set` | a hidden prompt in `hirsel secret set` |
| `runner_rights` | `runner.secret_rights()` receiving a launcher's rights |
| `app_lifecycle` | `hirsel secret --app`, then `--manifest` and `hirsel dev` |
| `app_manifest` | `hirsel login --local`, then `hirsel secret --manifest` |

`app_lifecycle` and `app_manifest` stop at their first missing command, so their later steps have
never run. Expect to correct them when that command arrives.

These have no positive check, because the installed command cannot do them at all:

| held | reason |
|---|---|
| `protected.qualified` | The runtime refuses every protected call. `library` checks only that a program cannot make one itself. |
| a recorded run holding secrets | `hirsel run --record` is unavailable, so nothing shows yet that a recording omits them. |
| sealing a TLS ticket | It needs a PSK made by a TLS handshake. `protocols` checks only that other keys are refused. |

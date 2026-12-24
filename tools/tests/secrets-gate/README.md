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
  mac_sha1 mac_sha256 mac_sha384 mac_sha512 digest base64 argon2id agreement protocols library \
  render redactor streams delivery grant grant_run grant_empty grant_verify grant_file_uses \
  record_refused manifest_unbound runner_rights runner_edge runner_checkpoint runner_journal \
  runner_fork runner_workspace wrap_only sign_only ticket_only rules failure_detail redactor_type \
  terminal control_dns certs_host
```

Name one or more checks. Each needs a fresh work directory if it is run twice. `state`,
`inventory`, `malformed`, `terminal_set`, `terminal_encrypt`, `terminal_binary` and `app_manifest`
all use the same state directory, and `app_state` and `app_lifecycle` the same App. Give each its
own work directory. `runner_journal`, `runner_fork` and `runner_workspace` need `perl`, which passes
the launcher's connected sockets on. The last two also build and start `fixtures/seat_host.hirsel`,
a seat's host over a simulated bucket.
`control_dns` and `certs_host` build an installed program from this checkout, which can take minutes.

`XDG_CONFIG_HOME` always points inside the work directory, so no check reads or writes the
operator's own host key. On a machine with a TPM, `hirsel secret init` seals that key with
`systemd-creds`, which can need privileges. Nightly skips `state`, `inventory`, `malformed`,
`terminal_set`, `terminal_encrypt`, `terminal_binary`, `app_state` and `app_manifest` there with a
warning.

On a Mac, check by hand that a source which leads to an open descriptor is refused. Run this from
the checkout root in `bash`. It is silent apart from the builds and ends with exit 0:

```bash
(
set -eu
hirsel=$(realpath "$HIRSEL_BIN")
manifest=$PWD/runtime/hirsel-rt-kernel/tests/programs/hirsel.hdata
cd "$(mktemp -d)"
sed '$d' "$manifest" > hirsel.hdata
printf '    program: Some(Program(module: Some("main"))),\n)\n' >> hirsel.hdata
cat > main.hirsel <<'HIRSEL'
pub fn main(key: Secret[Bytes], tree: Dir) -> Result[(), Exit] {
    let _ = tree
    match secret.hmac_sha256(key, b"m") {
        Ok(_) => Ok(()),
        Error(_) => Error(Exit(status: 10)),
    }
}
HIRSEL
mkdir tree apart
(umask 077; printf 'KEY=made-up\n' | tee tree/key > apart/key)
ln -s /dev/fd link
starts() {
  "$hirsel" build . --grant "Secret:key=$1 mac" --grant Dir=tree -o app
  code=0
  ./app 9< tree/key < tree/key 2> shown || code=$?
  test "$code $(head -n 1 shown)" = "$2"
}
starts file:apart/key "0 "
for source in file:/dev/fd/9 file:/dev/./fd/9 file:/dev/stdin file:link/9 'dotenv:/dev/fd/9#KEY'; do
  starts "$source" "103 SecretSource: $source"
done
)
```

Exact step charges and more HTTP delivery cases are laws in `core/std/tests` (`work_steps`,
`http_client`), not checks here.

Every command's output is searched for the synthetic operator values as text, hex and Base64.
So is every file of a sealed state directory.

Nightly runs these:

| check | proves |
|---|---|
| `state` | `hirsel secret` with `--state` seals, rotates, reopens and recovers a value across processes. A repeated set, a wrong generation, name, recipient or recovery key, an empty value and an escaping name are refused and leave every stored byte unchanged. Another host cannot open the state until it recovers it, and the recipient survives recovery. |
| `inventory` | `hirsel secret status --json` lists each sealed name with its generation and no value. |
| `malformed` | An empty, truncated or foreign value entry makes `hirsel secret status --json` refuse and leaves every stored byte unchanged. The restored entry reads again. |
| `terminal_set` | `hirsel secret set` reads a value typed at a terminal without showing it, and seals it. |
| `terminal_encrypt` | `hirsel secret encrypt` reads a hidden line, as `set` does. |
| `terminal_binary` | `recovery-public`, `recover` and `set --encrypted` refuse a terminal instead of reading raw bytes from it. |
| `app_state` | `hirsel secret --app` seals, lists and rotates a stopped App's value, also through a symlink, and matches it to the App's manifest. Every command refuses while another process holds the App's state directory. Another App, a copied workspace, a changed App directory and a Catalog moved from another App are refused and change nothing. |
| `app_manifest` | `hirsel secret status --manifest` with `--state` reports an App's bound secret as missing until the state holds it. |
| `mac_sha1`, `mac_sha256`, `mac_sha384`, `mac_sha512` | Each HMAC gives the published RFC 2202 or RFC 4231 tag, verification refuses a changed message, and a key for another use is refused. |
| `digest`, `base64`, `argon2id` | A digest, Base64 text or stretched key derived from a secret stays sealed and has the known value. A secret for another use, or a use the derivation cannot give, is refused. |
| `agreement` | One agreement key serves two exchanges, and both sides derive the same key each time. An unsupported use and an all-zero peer key are refused. |
| `protocols` | Signing, wrapping, TLS server and ticket keys each refuse the other uses. A changed wrapped key does not open. |
| `library` | A separate library package uses secrets through ordinary functions, with no App or Runner. Rights only narrow, and protocol keys keep their purpose. The library also covers a password in text it relays: a secret without `redact` gets `Denied`, adds no output and leaves nothing charged. A dependency that derives a secret is refused unless its row allows `Secret`. Revealing, formatting, comparing or converting a secret does not compile, and neither does a program's own `secret fn` or qualified call. |
| `render` | `secret.render` answers `[secret]` in a program that seals nothing for TLS. |
| `redactor` | A redactor hides a secret and its Base64 form in a stream, also when split across writes. A secret for another use is refused. |
| `streams` | SCRAM and bearer writes to a process pipe are denied and send no byte. |
| `delivery` | An HTTPS request delivers a bearer to a verified TLS peer while its rendered form shows `[secret]`. A key for another host name sends no request. |
| `grant` | A built program receives its secret from the granted file at each start, under the granted policy. An ungranted parameter does not build, and a missing file refuses the start. A variable and a field of a dotenv file each give their exact bytes; an empty, missing or repeated one refuses the start and names only its designation. A named pipe is read once to its end, also through `hirsel launcher run`. A start that startup's own checks refuse, and a describe launch, leave its writer waiting. A directory or a socket in its place refuses the start. |
| `grant_run` | `hirsel run` gives a program its secret from a `Secret` grant, under the granted policy. `hirsel test` gives each of a test's two secrets its own grant. A `Dir` that contains the file of a `file:` or `dotenv:` source stops the launch, also through a symlink. So does a `Dir` at `/` or on a proc filesystem beside an `env:` source, before the variable is read. So does an `Env` that covers the variable of an `env:` source, by name, prefix or `*`, in either parameter order. |
| `grant_empty` | An empty secret file refuses the start with exit 103 before `main` runs. The same program runs when the file has a value. |
| `grant_verify` | A secret granted for `verify` checks a tag and cannot make one. |
| `grant_file_uses` | P-256, RSA and ML-DSA-65 keys granted from files sign, each under its own `sign(...)` use. OpenSSL makes the first two keys and checks the RSA signature. A value granted for `redact(11)` is hidden in a stream, and one byte more refuses the start. |
| `record_refused` | `hirsel run --record` with a `Secret` grant exits 75 before it reads the secret, enters `main` or touches the tape: a missing secret file gives the same refusal, and an existing tape keeps its bytes. `--set build.recording=true` exits 2 and builds nothing. A program built without recording makes no tape when `HIRSEL_RECORD` is set. |
| `runner_rights` | `runner.secret_rights()`, `dns_right`, `dns_cred` and `bucket_cred` give a program exactly the keys and Creds its launcher passed, each for its own use. A repeated label, another policy, a wrong set or number, a short or truncated descriptor and one meant for another process refuse the start. |
| `runner_edge` | A supervised TLS front serves a certificate whose key was wrapped under the launcher's KEK. Without the KEK, or with other bytes or another generation, it serves no certificate. |
| `runner_checkpoint` | A Fleet bucket holder signs a cut with the launcher's checkpoint key for its own tenant only, and gets separate writer and reader Creds. Another public key, a missing tenant and one Cred used twice refuse the start. |
| `runner_journal` | A streamed seat opens its Store through the three journal sockets its launcher passed. A missing, repeated or non-stream socket, or a launch that serves nothing, is refused. |
| `runner_fork` | A fork worker reads its own Place's objects and the one code object its host granted, and takes each link once. Another Place, another code object, a write and crossed links are refused. A code link without a place link, one socket used twice, a missing coordinate or `--hirsel-wake`, or a fork link next to a journal socket, a workspace ceiling or a Cred refuses the start. |
| `runner_workspace` | A streamed Place opens its Store on workspace its host lends up to the launcher's ceiling, and gives it back before it stops. A ceiling too low for the opening refuses it with the room that was left. Without a ceiling the Place opens on its own room. A malformed or repeated ceiling refuses the start. |
| `control_dns` | The installed Fleet controller starts with the DNS token or key pair its grant names. Without it, or with the wrong set or number, it refuses its DNS steering. |
| `certs_host` | The installed certificate host builds, and installs its Store when its launcher passes the edge KEK. Without the KEK it exits 78 and claims no Store. Told to serve without a launcher's startup record, it refuses. The check cannot supply that record, so it does not reach the host's use of its DNS credentials. `core/hosts/certs/certs_host_laws.hirsel` tests how those match their grants. |
| `manifest_unbound` | A manifest that binds a program's secret to a file passes `check`, but `build` and `run` refuse it by name until the operator grants that secret. |
| `wrap_only`, `sign_only`, `ticket_only` | A program whose only secret use is wrapping, signing or TLS tickets builds and runs. Wrapping and signing work with their own key and refuse another. A forged ticket, another key and a PSK the program sealed itself are refused. |
| `rules` | `check --json` reports SECRET-1 and SECRET-2 at the offending line and column, and admits the same source without the offence. |
| `failure_detail` | A failed unwrap writes the error it held, cut at 256 bytes and five nested values, with a secret as `[secret]`. A program that uses host capabilities and one that uses none write the same text. |
| `redactor_type` | A package can name `secret.Redactor` in a signature, and can hold one only by moving it. |
| `terminal` | `stdin.read_secret` reads one hidden line from a terminal into a usable key, and answers `NotTerminal` for other input. |

The installed command does not serve this yet. It last failed on a compiler built from `6ec2ccd992`, the
only check that did. Move it into the nightly step when it passes.

| check | waits for |
|---|---|
| `app_lifecycle` | `hirsel dev` serving an App by itself. It is also the positive check of a manifest binding, and first repeats `app_state`. |

`app_lifecycle` stops at its first missing step, so its later steps have never run. Expect to
correct them when that step works.

These have no positive check, because the installed command cannot do them at all:

| held | reason |
|---|---|
| `protected.qualified` | The runtime refuses every protected call. `library` checks only that a program cannot make one itself. |
| recording and replaying a run that holds secrets | No recording admits a `Secret` grant or a key the program seals, so this stays held until one does and passes its full synthetic record and replay checks. `record_refused` proves only the refusal of a grant, and the [tape laws](../installed-cli/tape-laws.hirsel) that of a sealed key. A tape would leave out the bytes a `Secret` grant supplies, but it keeps received plaintext and is always [credential-bearing](../../../docs/recording.md#credentials). |
| sealing a TLS ticket | It needs a PSK made by a TLS handshake. `protocols` and `ticket_only` check only that other keys are refused. |
| reading an App's bindings through a login context | `hirsel login --local` is not served, so `app_manifest` names the state itself. |

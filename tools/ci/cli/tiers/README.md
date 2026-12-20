# tiers

The `tiers` subcommand of `tools/ci/cli` posts the Linux CI `ci/main`, `ci/nightly` and `ci/watchdog` commit statuses (see the header of `main.hirsel`):

```
tested REPO HEAD
watchdog REPO HEAD --now SECS --run-url URL [--dry-run]
status CONTEXT REPORTS OUT --needs JSON --window W [--law-parts N] [--strict true]
```

A served `hirsel run` reads no environment and no clock. So the old `NEEDS`, `WINDOW`, `LAW_PARTS`, `STRICT` and `RUN_URL` variables and the current time (`--now "$(date +%s)"`) are passed as flags. `REPORTS` and `OUT` must be relative paths under the checkout.

The program launches only `gh` and `git`, under an Exec policy. Each program is pinned to its resolved image and sha256, and runs in the checkout (`repo`). `gh` reads `GH_TOKEN` as a fixed policy value, so keep the policy under `target/` with umask 077:

```bash
tiers() {
    local t i
    mkdir -p target/tiers
    (umask 077; {
        echo 'exec_v1.Policy(profiles: ['
        for t in gh git; do
            i=$(realpath "$(command -v "$t")")
            echo "    (\"$t\", Profile(image: \"$i\", sha256: \"$(sha256sum "$i" | cut -d' ' -f1)\", argv0: \"$t\", args: [[Rest]], env: [(\"PATH\", Fixed(\"/usr/bin:/bin\")), (\"HOME\", Fixed(\"$HOME\")), (\"GH_TOKEN\", Fixed(\"${GH_TOKEN:-}\"))], dirs: [(\"repo\", \"$PWD\")])),"
        done
        echo '])'
    } > target/tiers/exec.hdata)
    hirsel run tools/ci/cli --grant Stdout --grant Stderr --grant Tasks --grant "Exec=target/tiers/exec.hdata gh,git" --dir . -- tiers "$@"
}

tiers tested "$GITHUB_REPOSITORY" "$(git rev-parse HEAD)"
tiers watchdog "$GITHUB_REPOSITORY" "$(git rev-parse HEAD)" --now "$(date +%s)" --run-url "$RUN_URL" --dry-run
```

`hirsel test tools/ci/cli --all` runs the laws.

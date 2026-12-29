# core/tools/toolchain_pins

Refreshes `core/vendor` from the in-tree package pins (see `docs/spec/packages.md`):

```text
toolchain_pins                      rewrite core/vendor
toolchain_pins --check              write nothing; fail naming each entry core/vendor would change
toolchain_pins --add PACKAGE SOURCE...
                                    hirsel add SOURCE in core/programs/PACKAGE, relock it, rewrite
```

Run it from the repository root. It launches only `hirsel`, under an Exec policy that pins the
image and names two directories. `repo` is the checkout. `package` holds a workspace for
`--add` with the selected member and the packages its source and test dependencies reach.
Work files go under `target/toolchain-pins`.

```bash
pins() {
    local i
    i=$(realpath "$(command -v hirsel)")
    mkdir -p target/toolchain-pins/package
    printf 'exec_v1.Policy(profiles: [("hirsel", Profile(image: "%s", argv0: "hirsel", args: [[Rest]], env: [("PATH", Fixed("/usr/bin:/bin")), ("HOME", Fixed("%s"))], dirs: [("repo", "%s"), ("package", "%s/target/toolchain-pins/package")]))])\n' \
        "$i" "$HOME" "$PWD" "$PWD" > target/toolchain-pins.exec.hdata
    hirsel run core/tools/toolchain_pins --grant Stdin --grant Stdout --grant Stderr \
        --grant "Exec=target/toolchain-pins.exec.hdata hirsel" --dir . -- "$@"
}

pins --check
```

`hirsel test core/tools/toolchain_pins --all` runs the laws.

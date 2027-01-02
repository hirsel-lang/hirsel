# First day with Hirsel

Run a program, give it read-only access to a directory, then test it in a
separate writable directory. Everything through [Add a library](#add-a-library)
works offline after installation. See `hirsel explain index` for the [task map](index.md).

## Install

<!-- bootstrap -->
Install [Hirsel `v0.7.1-pre`](https://github.com/hirsel-lang/hirsel/releases/tag/v0.7.1-pre) on Linux x86-64 (`x86-64-v2`) or ARM64 with glibc 2.28 or later. Musl is unsupported. On macOS or Windows 11 WSL2, follow [Which release do I install?](FAQ.md#which-release-do-i-install).

```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.7.1-pre/install.sh | env HIRSEL_VERSION=v0.7.1-pre sh
```

Open a new terminal and run `hirsel version`. Follow the guide shipped with
your compiler using `hirsel docs show guide/first-day`. Examples here use
the current toolchain. The published installer above may be an earlier version.

Open a new terminal to pick up the installer’s changes.
<!-- /bootstrap -->
Run `hirsel version` to confirm which compiler your shell selected. Use
`hirsel docs show guide/first-day` to read the guide for that compiler.

## Run an application

```sh
hirsel new hello
cd hello
hirsel check
hirsel test --list
hirsel test --exact local/app@1/tests/test_twice
hirsel run
```

The test in `tests/tests.hirsel` passes and the program prints `Hello, Hirsel!`.
Copy test names from `--list`. Here `local/app` is the package in `hirsel.hdata`
and `hello` is the directory. Newly scaffolded manifests use deterministic source
globs (`sources: [("src/**/*.hirsel", "")]` and `tests.sources: [("tests/**/*.hirsel", "")]`)
that honor `.gitignore` and resolve deterministically while `hirsel.lock` locks
external dependencies. Inspect `main.twice` with `hirsel inspect --module main --interface`.
See [Package layout](packages.md#package-layout).

## Read a file

Look up `hirsel inspect std.file.read_string`. It takes a directory, a mutable
output buffer and a path. Replace `src/main.hirsel` with this program and test.
`Args` starts after `--`. The test writes a fixture and passes a read-only
view of its directory to the reader.

```hirsel
pub fn main(argv: Args, files: Dir, out: Stdout) -> Result[(), Exit] {
    let Some(path) = args.get(argv, 0) else {
        fail("give a file name after --")
    }
    let mut text = string.new()
    result.unwrap(std.file.read_string(files, mut text, path))
    result.unwrap(stdout.write(out, text))
    Ok(())
}

@test
fn reads_utf8(files: Dir, out: Stdout) -> Result[(), ()] {
    result.unwrap(std.file.write(files, "note.txt", b"hello\n"))
    let mut text = string.new()
    result.unwrap(std.file.read_string(host.read_only(files), mut text, "note.txt"))
    assert(text == "hello\n")
    result.unwrap(stdout.write(out, text))
    Ok(())
}
```

Remove the `program:` line from `hirsel.hdata` to supply grants on the command
line. Replace the entire `tests:` field. The new test lives in `main`, so
`sources: []` leaves the old `tests/tests.hirsel` out of this build.

```hdata
tests: Some(Tests(sources: [], root_limit: Some(67108864), grants: [Stdout, Dir(".")], runs: [])),
```

The program can read the current directory and write to standard output.
The test's `Dir(".")` starts empty in its own temporary directory.

```sh
printf 'hello\n' > note.txt
hirsel run --grant ReadOnlyDir=. --grant Stdout -- note.txt
hirsel test --exact local/app@1/main/reads_utf8
```

The program prints `hello` and the test passes. If the test reports
`missing --grant Stdout`, restore `Stdout` in `tests.grants` or the test's
[override](spec/hdata.md#tests). Program grants do not apply to tests.

## Add a library

In `hello`, create a library in a sibling directory and pack it for offline use.
The resulting archive goes into the application directory, where you can review
its public API before you add it.

```sh
cd ..
hirsel new example.com/bytesize --lib
cd bytesize
hirsel pack . -o ../hello/bytesize.hpkg
cd ../hello
hirsel inspect ./bytesize.hpkg --interface
hirsel add ./bytesize.hpkg --offline
hirsel inspect bytesize --interface
hirsel audit
hirsel check --frozen
```

The two interface listings expose `lib/answer` and `main/main`. The audit reports
`verdict: pure`. Commit `bytesize.hpkg`, `hirsel.hdata` and `hirsel.lock` together.
For published libraries, see [Packages and registry](packages.md).

## Develop a Place

Create a second project beside `hello`. One Place serves the page, owns the
Store and pushes live query results to the browser over `/hirsel`.

```sh
cd ..
hirsel new notes --place && cd notes
hirsel dev
```

Open the public address printed by `hirsel dev` over HTTP. In another terminal in the same project, run `hirsel dev token` and paste the token into the page. Sign in to a second tab and add a note to see live updates. `hirsel dev` refreshes the browser-only ESM + `.d.ts` SDK in `web/dist/sdk/` (the same tree `hirsel sdk ts . -o web/dist/sdk/main --browser-only` emits), rebuilds as you save edits, and keeps the last working build serving if an edit fails. If `hirsel dev` refuses a schema edit or a query stops returning results, see [Change a table or query](PLACES.md#change-a-table-or-query). Press Ctrl-C in the `hirsel dev` terminal to stop it. To extend the starter, [add a recovered transaction](place-store.md#add-a-recovered-transaction).

## Deploy a Place

Deploying requires a running Hirsel host and a saved host context name in `HIRSEL_CONTEXT` (context file paths are not supported by `op decide` yet). Follow [Deploy a Place](DEPLOY.md) to pair a host, package the web assets, and set the HTTPS route.

`app.hirsel` declares a single-host App release and its members through `compose()`.
Inspect the App and review the plan before deploying.

```sh
hirsel inspect app.hirsel --json
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan
hirsel deploy . --context "$HIRSEL_CONTEXT"
```

If the host requests approval, the last command exits 75 and prints commands with the operation and digest filled in. Inspect the plan before approving it.

```sh
hirsel op inspect "$OPERATION" --context "$HIRSEL_CONTEXT"
hirsel op decide "$OPERATION" --context "$HIRSEL_CONTEXT" --approve "$PLAN_DIGEST"
```

The second command installs the release. Then read the operation back with `hirsel op get "$OPERATION" --context "$HIRSEL_CONTEXT" --wait`, which exits 0 when the release is installed.

## Publish a library

From the parent directory, create a library with a scoped package name. Substitute your own scope for `example.com`.

```sh
hirsel new example.com/mylib --lib
cd mylib
hirsel test --all
```

For package encoding 7, the reader floor is `min_hirsel: "0.6.0"`, while publishing to
the registry with `v0.7.1-pre` requires `min_hirsel: "0.7.1"`. Package encoding 8 is
used by drivers and packages declaring provider inputs, operations, or a protocol.

Enroll a new scope once and follow any domain proof prompt. For existing public owner keys, use `--owner`.

```sh
hirsel registry enroll example.com --generate-owner --generate-recovery
```

Publish with your owner or publisher key.

```sh
hirsel publish
```

For offline `.hpkg` archives and guest compilation closures, see [Pack a library offline](packages.md#pack-a-library-offline). For recovery files, CI publishing, and key rotation, see the [registry CLI reference](spec/cli.md#registry-publication-and-routing).

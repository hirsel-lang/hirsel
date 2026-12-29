# First day with Hirsel

Start here to install Hirsel, build a CLI program that reads a file under explicit grants, audit a library from `pkg.hirsel.ai`, and launch a local Place. Once installed, read this guide offline with `hirsel docs show guide/first-day` (and the [Cookbook](COOKBOOK.md) with `hirsel docs show guide/cookbook`; see the [task map](index.md) for everything else).

## Install

Install [Hirsel `v0.5.2-pre`](https://github.com/hirsel-lang/hirsel/releases/tag/v0.5.2-pre) on Linux x86-64 (`x86-64-v2`) or ARM64 with glibc 2.28+; musl is unsupported. On macOS or Windows 11 WSL2, follow [Which release do I install?](FAQ.md#which-release-do-i-install).

```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.5.2-pre/install.sh | env HIRSEL_VERSION=v0.5.2-pre sh
```

Open a new terminal and check the installed version:

```sh
hirsel version
```

This prints your installed release version (for example, `0.5.2-pre`).

> **Version note.** The install command above targets `v0.5.2-pre`. The Place deploy and library publish walkthroughs below describe current `main`, which is preparing `v0.6.0-pre`, so their `0.6.0` App and package steps do not apply unchanged to `v0.5.2-pre`. If you installed `v0.5.2-pre`, run `hirsel docs show guide/first-day` to read the copy shipped with that CLI.

## Run an application

```sh
hirsel new hello
cd hello
hirsel check
hirsel test --all
hirsel run
```

You should see `Hello, Hirsel!`. Edit `src/main.hirsel` and run the same checks to try a change. The test is in `tests/tests.hirsel`. [Package layout](packages.md#package-layout) shows where each file goes and how to move an older flat package.

## Read a file

Replace `src/main.hirsel` with the program below, remove the `program:` line from `hirsel.hdata` so capabilities are granted on the command line, and update `tests:` as shown (`tests/tests.hirsel` is no longer listed in `tests.sources` and can be deleted). `Args` starts with the first argument after `--`, and `Dir` confines access to paths under the directory passed to `--dir`.

```hirsel
pub fn main(argv: Args, files: Dir, out: Stdout) -> Result[(), Exit] waits {
    let Some(path) = args.get(argv, 0) else {
        fail("give a file name after --")
    }
    let mut text = string.new()
    result.unwrap(std.file.read_string(files, mut text, path))
    result.unwrap(stdout.write(out, text))
    Ok(())
}

@test
fn reads_utf8(files: Dir, out: Stdout) -> Result[(), ()] waits {
    result.unwrap(std.file.write(files, "note.txt", b"hello\n"))
    let mut text = string.new()
    result.unwrap(std.file.read_string(files, mut text, "note.txt"))
    if text != "hello\n" {
        fail("wrong file contents")
    }
    result.unwrap(stdout.write(out, text))
    Ok(())
}
```

In `hirsel.hdata`, replace the `tests:` field so the test suite declares `Stdout` and `Dir(".")` (each test receives a fresh empty directory removed when the test ends; declare `ReadOnlyDir` to read package files):

```hdata
tests: Some(Tests(sources: [], root_limit: Some(67108864), grants: [Stdout, Dir(".")], runs: [])),
```

Run the program and its test:

```sh
printf 'hello\n' > note.txt
hirsel run --dir . --grant Stdout -- note.txt
hirsel test --all
```

`hirsel run` prints `hello`, and `hirsel test --all` passes `reads_utf8`.

`hirsel check` reports `CAP-4` when a test suite or per-test override in [`tests.runs`](spec/hdata.md#tests) lacks a required grant. `hirsel test` gives each test the grants declared there. A test that takes one the manifest does not declare is refused with `missing --grant Stdout`, unless you type that option. `Foreign` always needs one.

## Add a library

From `hello`, add the decimal library and audit its authority:

```sh
hirsel add hirsel.ai/decimal@1.0.3
hirsel audit
hirsel test --all
```

`hirsel audit` prints `verdict: pure` for `hirsel.ai/decimal@1.0.3`, and `reads_utf8` still passes. Naming an exact version selects a release before the preview registry's automatic-selection cooldown ends. Commit both `hirsel.hdata` and `hirsel.lock`. For test-only dependencies (`hirsel add SOURCE --test`), see [Test-only dependencies](packages.md#test-only-dependencies).

## Develop a Place

Create a second project beside `hello`. A Place is Hirsel's default web UI stack: one binary owns durable `store` state, serves live `/hirsel` WebSocket subscriptions and typed calls, and serves plain `index.html`, `app.css`, and `app.js` importing the generated browser ESM + `.d.ts` contract — no npm, Vite, React/Svelte, Datastar, or REST polling needed.

```sh
cd ..
hirsel new notes --place && cd notes
hirsel dev
```

Open the public address printed by `hirsel dev` over HTTP. In another terminal in the same project, run `hirsel dev token` and paste the token into the page. Sign in to a second tab and add a note to see live updates. `hirsel dev` refreshes the browser-only ESM + `.d.ts` SDK in `web/dist/sdk/` (the same tree `hirsel sdk ts . -o web/dist/sdk/main --browser-only` emits), rebuilds as you save edits, and keeps the last working build serving if an edit fails. If `hirsel dev` refuses a schema edit or a query stops returning results, see [Change a table or query](PLACES.md#change-a-table-or-query). Press Ctrl-C in the `hirsel dev` terminal to stop it. To extend the starter, [add a recovered transaction](place-store.md#add-a-recovered-transaction).

## Deploy a Place

Deploying requires a running Hirsel host and a saved host context name in `HIRSEL_CONTEXT` (context file paths are not supported by `op decide` yet). Follow [Deploy a Place](DEPLOY.md) to pair a host, package the web assets, and set the HTTPS route.

On `main` (upcoming `v0.6.0-pre`), `app.hirsel` declares the App release and its members. Check the App, look at the host's plan, and start the deployment:

```sh
hirsel inspect app.hirsel --json
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan
hirsel deploy . --context "$HIRSEL_CONTEXT"
```

The last command exits 75 when the host holds the release for your approval. It prints these two commands with the values filled in. Run the first, check what it shows, and run the second to approve exactly that plan:

```sh
hirsel op inspect "$OPERATION" --context "$HIRSEL_CONTEXT"
hirsel op decide "$OPERATION" --context "$HIRSEL_CONTEXT" --approve "$PLAN_DIGEST"
```

The second command installs the release. In a Fleet, the first one also shows the [node and Place](DEPLOY.md#review-and-apply-the-plan) of a new App. Then read the operation back with `hirsel op get "$OPERATION" --context "$HIRSEL_CONTEXT" --wait`, which exits 0 when the release is installed.

## Publish a library

Create a library with a scoped package name (this writes `example.com/mylib` into `hirsel.hdata` and creates `mylib/`):

```sh
hirsel new example.com/mylib --lib
cd mylib
hirsel test --all
```

On `main` (upcoming `v0.6.0-pre`, package encoding 7), packing and publishing require `min_hirsel: "0.6.0"` or later (`hirsel new` writes `"0.6.0"` on `0.6.0+`; `v0.5.2-pre` uses its own version floor).

If your scope is not enrolled yet, enroll it once and follow any domain proof prompt (or supply existing public owner keys with `--owner`):

```sh
hirsel registry enroll example.com --generate-owner --generate-recovery
```

With an enrolled scope and your owner or publisher key available, publish the package:

```sh
hirsel publish
```

For offline `.hpkg` archives and guest compilation closures, see [Pack a library offline](packages.md#pack-a-library-offline). For recovery files, CI publishing, and key rotation, see the [registry CLI reference](spec/cli.md#registry-publication-and-routing).

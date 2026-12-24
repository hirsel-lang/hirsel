# First day with Hirsel

Run `hirsel help` to see the commands in your installation. If it lists `hirsel explain index`, run that for the [task map](index.md). Read the installed guides offline with `hirsel docs show guide/first-day` and `hirsel docs show guide/cookbook` (or `hirsel explain first-day` and `hirsel explain cookbook` without the bundle).

## Install

Install [Hirsel `v0.5.2-pre`](https://github.com/hirsel-lang/hirsel/releases/tag/v0.5.2-pre) on Linux x86-64 (`x86-64-v2`) or ARM64 with glibc 2.28 or later (musl is unsupported). For macOS (Apple Silicon `v0.4.2-pre` standalone workflow) or Windows 11 WSL2, see [Which release do I install?](FAQ.md#which-release-do-i-install).

```sh
curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.5.2-pre/install.sh | env HIRSEL_VERSION=v0.5.2-pre sh
```

Open a new terminal and check the installed version.

```sh
hirsel version
```

## Run an application

```sh
hirsel new hello
cd hello
hirsel check
hirsel test --all
hirsel run
```

You should see `Hello, Hirsel!`. Edit `main.hirsel` and run the same checks to try a change.

### Grant a capability to a test

If a test takes `out: Stdout`, change `grants: []` to `grants: [Stdout]` inside the existing `tests: Some(Tests(...))` in `hirsel.hdata`. A named test can override those grants through [`tests.runs`](spec/hdata.md#tests).

`hirsel check` reports CAP-4 when a declared test suite or per-test override lacks a required grant. A manifest only declares what a test needs. Approve it when you run the tests, once per kind: `hirsel test --all --grant Stdout`. Without the flag the run refuses with `missing --grant Stdout`.

## Read a file

Replace `main.hirsel`, empty `tests.hirsel`, and remove the manifest's `program` field
to grant capabilities on the command line. `Args` starts with the first argument after
`--`. `Dir` confines access to paths under the directory passed to `--dir`.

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

In `hirsel.hdata`, update the `tests` block. Each test gets a new, empty directory, which `hirsel` removes when the test ends. Putting `Dir(".")` in `grants` lets your tests use it. It does not hold the package's own files; declare a `ReadOnlyDir` for those.

```hdata
tests: Some(Tests(sources: [], root_limit: Some(67108864), grants: [Stdout, Dir(".")], runs: [])),
```

```sh
printf 'hello\n' > note.txt
hirsel run --dir . --grant Stdout -- note.txt
hirsel test --all --grant Stdout --grant Fs
```

`--grant Fs` approves a test's `Dir`, `ReadOnlyDir` or other local directory.

## Add a library

From `hello`, add the decimal library and review the resulting authority.

```sh
hirsel add hirsel.ai/decimal@1.0.3
hirsel audit
hirsel test --all --grant Stdout --grant Fs
```

Hirsel resolves this package through the preview registry. Naming an exact version lets you select a release before the registry's automatic-selection wait ends. Commit both `hirsel.hdata` and `hirsel.lock` with the change.

### Add a test-only dependency

Run `hirsel add SOURCE --test` from the package directory to add a binding to
[`tests.dependencies`](spec/hdata.md#tests). For example, if `../support` is a
member of your workspace, `hirsel add ../support --test --as probe` makes
`probe` available only in the files listed in `tests.sources`. This holds even
when they share a module with production files. Use `hirsel remove probe --test`
to drop the binding.

Commit `hirsel.hdata` and [`hirsel.test.lock`](spec/packages.md#8-hirsellock)
together. Both commands leave the production lock unchanged.

## Develop a Place

From the directory containing `hello`, create a second project. A Place keeps durable state and serves an interface over HTTP.

```sh
hirsel new notes --place && cd notes
hirsel dev
```

Open the loopback sign-in link that `hirsel dev` prints and add a note. `hirsel dev` generates the
web SDK, rebuilds as you save edits and keeps the last working build serving if
an edit fails. If `hirsel dev` refuses a schema edit or a query stops returning results,
see [Change a table or query](PLACES.md#change-a-table-or-query). Press Ctrl-C in
the `hirsel dev` terminal to stop it. To extend the starter, [add a recovered transaction](place-store.md#add-a-recovered-transaction).

## Deploy a Place

Follow [Deploy a Place](DEPLOY.md) to package the web assets and set the HTTPS route. `app.hirsel` declares an App release and its members. Deploy saves each App release on the host as a deployment revision. Use a running host and set `HIRSEL_CONTEXT` to the context name or absolute pin file.

```sh
hirsel data check hirsel.hdata --json
hirsel deploy . --context "$HIRSEL_CONTEXT" --plan --json > deploy-plan.json
hirsel op inspect @deploy-plan.json
hirsel op decide @deploy-plan.json --context "$HIRSEL_CONTEXT" --wait
```

Review the plan before approving it, and review each later held stage before deciding it.

This version has no `--wait` for `hirsel op decide`, so leave it out of the last command. It approves a later release of an installed group. It cannot approve a new group or a release that holds triggers, only [refuse](spec/cli.md#deciding-a-held-deployment) them.

## Publish a library

To share an archive or prepare a dependency closure for guest compilation, see [Pack a library offline](packages.md#pack-a-library-offline).

Create a library with `hirsel new mylib --lib`, enter `mylib`, and set a scoped package name in `hirsel.hdata`. Set `min_hirsel: "0.6.0"` or later before packing or publishing. For an enrolled scope, make your publisher or owner key available to the CLI.

```sh
hirsel test --all
hirsel publish
```

Before publishing to an unclaimed scope, enroll it explicitly with `hirsel registry enroll SCOPE --generate-owner --generate-recovery`, or supply existing public owner keys with `--owner`. Follow the proof instructions if Hirsel asks you to verify control of the scope. See the [registry CLI reference](spec/cli.md#registry-publication-and-routing) for enrollment, recovery and signing details.

# Packages and registry

[`https://pkg.hirsel.ai`](https://pkg.hirsel.ai) serves signed, content-addressed Hirsel libraries alongside their public interfaces and declared capability ceilings. It runs as a single-operator preview; its transparency log has no independent witnesses yet.

## Package layout

`hirsel new` puts program sources in `src/` and tests in `tests/`. `--flat` puts both at the package root:

```text
hirsel new app              hirsel new app --flat

app/                        app/
  hirsel.hdata                hirsel.hdata
  hirsel.lock                 hirsel.lock
  src/                        main.hirsel
    main.hirsel               tests.hirsel
  tests/                      .gitignore
    tests.hirsel              AGENTS.md
  .gitignore
  AGENTS.md
```

Both layouts are fully supported, and a flat package never needs to change. `hirsel new mylib --lib` adds `src/lib.hirsel`, or `lib.hirsel` with `--flat`.

`hirsel.hdata` lists your source files or deterministic glob patterns with their modules. New projects use `sources: [("src/**/*.hirsel", "")]` (and `tests.sources: [("tests/**/*.hirsel", "")]`), respecting `.gitignore` and pinning matched source digests in `hirsel.lock` (`LockedSource`). You can also list explicit file-to-module pairs:

```hdata
sources: [("src/main.hirsel", "main"), ("src/parser.hirsel", "parser")],
```

The module name, not the path, forms definition paths: `parser.parse` stays the same wherever the file is. Two files can share a module. A library can keep its public interface in `src/lib.hirsel`, as `--lib` does, or in `src/MODULE.hirsel` with a module name of your choice. Write paths with `/` on every system, Windows included.

These directories are conventions, and no command reads them on its own:

| Path | Holds |
|---|---|
| `src/` | files that `sources` lists |
| `tests/` | files that `tests.sources` lists |
| `examples/` | example packages, each with its own `hirsel.hdata`; add them to `workspace.members` to check them |
| `docs/` | documentation |
| `scripts/` | tools you start yourself |

What to commit:

| Kind | Files | Commit |
|---|---|---|
| Source | `hirsel.hdata`, `.hirsel` files, assets, docs | yes |
| Generated, needed by others | `hirsel.lock`, `hirsel.test.lock` | yes |
| Build output | `program`, or the path given to `-o` | no |
| Local state | `.hirsel-debug/`: debug data and migration receipts | no |
| Cache | `~/.cache/hirsel`, outside the package | no |

The starter `.gitignore` covers `program` and `.hirsel-debug/`. Add your own output directory, such as `target/`, if you use one.

### Workspaces

Each member is a package with its own manifest, `src/` and `tests/`. The workspace root holds the one `hirsel.lock`. Members can use different layouts:

```text
shop/
  hirsel.hdata        pkg_v1.Workspace(members: ["app", "rates"])
  hirsel.lock
  app/
    hirsel.hdata
    src/main.hirsel
    tests/tests.hirsel
  rates/
    hirsel.hdata
    lib.hirsel
    tests.hirsel
```

### Set up or migrate an existing directory

`hirsel init` creates the starter in a directory that already exists and refuses to overwrite a package. To move a flat package into `src/` and `tests/`, preview the plan, then apply it:

```sh
hirsel init --migrate --dry-run
hirsel init --migrate
hirsel check
hirsel test --all
```

The migration moves only the files that the manifest lists and edits only their paths in `hirsel.hdata`. Module names stay the same, so no code changes. Update any script that names a moved file. In a workspace, migrate one member at a time with `hirsel init rates --migrate`.

`hirsel init --rollback` moves everything back and keeps the edits you made since. It reads the receipt in `.hirsel-debug/layout-migration.json`; delete that file once you are happy with the new layout. The [CLI specification](spec/cli.md#setting-up-an-existing-directory) lists every refusal.

A library's root digest covers its source paths, so a published library gets a new root when it moves. Release it as a new version.

## Browsing and adding packages

You can inspect versions and public interfaces directly in the browser. Open [Decimal 1.0.3](https://pkg.hirsel.ai/p/hirsel.ai/decimal@1/1.0.3) or [search the catalog](https://pkg.hirsel.ai/search); Hirsel points at `https://pkg.hirsel.ai` out of the box.

Publishers can attach a `README.md` or `USAGE.md` to a version (for example, [the Archive README](https://pkg.hirsel.ai/p/hirsel.ai/archive@1/1.0.2/README.html)). The service authenticates those bytes with the version and labels them as untrusted publisher text.

```sh
hirsel add hirsel.ai/archive@1.0.2
```

`hirsel add` binds a library in the current package. Adding a major (`hirsel.ai/archive@1`) selects the newest version that has cleared the 72-hour cooldown. Pin an exact version when you want a newly published build right away.

Set [`host.registry.min_age_s`](launch-settings.md#host-registry-min-age-s) in `~/.config/hirsel/config.hdata` to change the cooldown. This waits 7 days:

```hdata
user_v1.Config(
    routes: [],
    host: Some(ClientHost(registry: Some(RegistryClient(min_age_s: Some(604800))))),
)
```

Use `hirsel update` to advance existing bindings:

```sh
hirsel update
hirsel update hirsel.ai/archive@1.0.3
```

With no argument, `hirsel update` re-reads each binding and selects the newest root every edge accepts. Naming an exact release updates every workspace member that binds `hirsel.ai/archive@1` together — when `hirsel add` refuses a version because another member pins the current one, it prints the exact `hirsel update` command to run.

Git bindings on a branch or tag advance with `hirsel update`. A commit-pinned binding stays fixed, and `hirsel update` prints the `hirsel add` command to repin it. `hirsel add` accepts a branch, a tag, or a full commit hash (40 hex digits for SHA-1, 64 for SHA-256), never a shortened prefix.

### Test-only dependencies

Run `hirsel add SOURCE --test` from the package directory to add a binding to [`tests.dependencies`](spec/hdata.md#tests). For example, if `../support` is a member of your workspace, `hirsel add ../support --test --as probe` makes `probe` available only in the files listed in `tests.sources`, even when they share a module with production files. Use `hirsel remove probe --test` to drop the binding.

Commit `hirsel.hdata` and [`hirsel.test.lock`](spec/packages.md#8-hirsellock) together. Both commands leave the production lock unchanged.

## Pack a library offline

Start a library with a scoped package name. This scaffold writes `example.com/bytesize` into `hirsel.hdata` and creates `bytesize/`. Packaging and publishing require a scoped name, and publishing also requires scope enrollment.

```sh
hirsel new example.com/bytesize --lib
cd bytesize
hirsel check
hirsel test --all
hirsel pack . -o ../bytesize.hpkg
hirsel inspect ../bytesize.hpkg --interface
hirsel prepare-closure ../bytesize.hpkg --output ../bytesize.closure --max-bytes 10000000 --max-packages 10
```

For existing libraries, package encoding 7 requires `min_hirsel: "0.6.0"` or later (drivers and packages declaring provider inputs, operations, or a protocol use encoding 8). When publishing to `pkg.hirsel.ai` with the `0.7.1-pre` compiler, set `min_hirsel: "0.7.1"` so the minimum-version check selects that signed prerelease:

```hdata
min_hirsel: "0.7.1",
```

`hirsel check` validates your source, `hirsel test --all` runs the manifest's suites under their configured grants and limits, and `hirsel pack` bundles the library and its exact dependency closure from local inputs. Run `hirsel inspect . --interface` to preview declarations before packing, and keep the `.hpkg` extension so `hirsel inspect` recognizes the archive and prints its public API.

`hirsel prepare-closure` verifies the archive, exits `0` quietly, and writes the verified bytes to `../bytesize.closure`; `cmp ../bytesize.hpkg ../bytesize.closure` confirms byte equality. Pass that closure to `compiler.closure` for [guest compilation](spec/packing.md#guest-source). `--max-bytes` caps both the stored archive file and the sum of its expanded contents; `--max-packages` counts the root package plus each unique dependency once.

To depend on a packed library offline, copy its `.hpkg` into the consumer workspace and run `hirsel add ./bytesize.hpkg`, keeping its scoped name.

## Auditing package authority

Each external dependency declares an authority ceiling in `hirsel.hdata`. An omitted ceiling counts as empty, and a pure library passes with `authority: []`. When `hirsel add` exits `4` (`needs_allow`) because a package reaches a capability kind, review the printed consent card and rerun with `--allow KIND,...`.

Run [`hirsel audit`](spec/cli-tools.md#auditing-dependencies) to check every external dependency against its declared ceiling; a project using only bundled `std` passes with zero rows. In CI, pass `--since REV` to fail with exit `2` if a branch adds a capability kind to a workspace export, drops a public `noalloc` promise, violates a ceiling, or produces an incomplete comparison.

```sh
hirsel audit
hirsel audit --json
```

## Enrolling a scope and publishing

Enroll a scope once before publishing to it, and follow any domain proof prompt Hirsel prints:

```sh
hirsel registry enroll example.com --generate-owner --generate-recovery
```

To include package docs, place `README.md` or `USAGE.md` in the library directory before packing or publishing; both files share a 64 KiB payload limit including framing. Hirsel hashes documentation under a separate digest, so editing your README leaves the library's code root unchanged.

Once your scope is enrolled, publish one package or a whole workspace in dependency order (see the [registry specification](spec/registry.md) and [packages specification](spec/packages.md)):

```sh
hirsel publish
hirsel publish --workspace
```

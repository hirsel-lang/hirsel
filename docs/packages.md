# Packages and registry

[`https://pkg.hirsel.ai`](https://pkg.hirsel.ai) serves signed, content-addressed Hirsel libraries alongside their public interfaces and declared capability ceilings. It runs as a single-operator preview; its transparency log has no independent witnesses yet.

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

For existing libraries, set `min_hirsel` to `"0.6.0"` or later in `hirsel.hdata` (`hirsel new` writes `"0.6.0"` on `0.6.0+`); package encoding 7 requires Hirsel 0.6.0+:

```hdata
min_hirsel: "0.6.0",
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

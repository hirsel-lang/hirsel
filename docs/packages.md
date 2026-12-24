# Packages and registry

[`https://pkg.hirsel.ai`](https://pkg.hirsel.ai) serves signed, content-addressed Hirsel libraries alongside their public interfaces and declared capability ceilings. It runs as a single-operator preview; its transparency log has no independent witnesses yet.

## Browsing and adding packages

You can inspect versions and public interfaces directly in the browser. Open [Decimal 1.0.2](https://pkg.hirsel.ai/p/hirsel.ai/decimal@1/1.0.2) or [search the catalog](https://pkg.hirsel.ai/search); Hirsel points at `https://pkg.hirsel.ai` out of the box.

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

`hirsel update` moves bindings you already have. With no argument it re-reads every binding and selects the newest root that every edge accepts. `hirsel update hirsel.ai/archive@1.0.3` moves every member that binds `hirsel.ai/archive@1` to that exact release together. When `hirsel add` refuses a version because another member pins the current one, it prints the `hirsel update` command that moves them all.

A Git binding that names a branch or tag moves with `hirsel update`. One that names only a commit stays there, and `hirsel update` prints the `hirsel add` command that changes it. `hirsel add` takes a branch, a tag or a full 40-digit commit, never a shortened one.

## Pack a library offline

Start a library with a scoped package name. This scaffold writes `example.com/bytesize` into `hirsel.hdata` and creates the `bytesize` directory. Packaging and publishing require a scoped name, and publishing also requires scope enrollment. Set `min_hirsel` to the oldest toolchain the package supports; package encoding 7 requires at least `"0.6.0"` for packing and publishing:

```hdata
min_hirsel: "0.6.0",
```

```sh
hirsel new example.com/bytesize --lib
cd bytesize
hirsel check
hirsel test --all
hirsel pack . -o ../bytesize.hpkg
hirsel inspect ../bytesize.hpkg --interface
hirsel prepare-closure ../bytesize.hpkg --output ../bytesize.closure --max-bytes 10000000 --max-packages 10
```

`hirsel check` validates your source, `hirsel test --all` runs the manifest's suites under their configured grants and limits, and `hirsel pack` bundles the library and its exact dependency closure from local inputs. Keep the `.hpkg` extension so `hirsel inspect` recognizes the archive and prints its public API (run `hirsel inspect . --interface` to preview declarations before packing).

`hirsel prepare-closure` verifies the archive, exits `0` quietly, and writes the verified bytes to `../bytesize.closure` (`cmp ../bytesize.hpkg ../bytesize.closure` confirms byte equality). Pass that closure to `compiler.closure` for [guest compilation](/docs/spec/packing/#guest-source). `--max-bytes` caps the complete transfer size, and `--max-packages` counts the root package plus its dependencies.

To depend on a packed library offline, copy its `.hpkg` into the consumer workspace and run `hirsel add ./bytesize.hpkg`, keeping its scoped name.

## Auditing package authority

Each external dependency has an authority ceiling in `hirsel.hdata`. An omitted ceiling counts as empty, and a pure library passes with `authority: []`. If `hirsel add` reports exit `4` (`needs_allow`) because a package reaches authority, inspect the printed consent card and rerun with `--allow KIND,...`. Run [`hirsel audit`](/docs/spec/cli/#auditing-dependencies) to check what each external dependency can reach against the ceiling you declared, or pass `--since REV` in CI to fail with exit `2` if a branch grants any export in your own workspace a new capability kind. A project using only bundled `std` passes with zero rows.

```sh
hirsel audit
hirsel audit --json
```

## Enrolling a scope and publishing

Place `README.md` or `USAGE.md` in the library directory before packing or publishing; both files share a 64 KiB payload limit including framing. Hirsel hashes documentation under a separate digest, so editing your README leaves the library's code root unchanged.

Once your scope is enrolled, publish one package or a whole workspace in dependency order. See the [registry specification](/docs/spec/registry/) and [packages specification](/docs/spec/packages/).

```sh
hirsel publish
hirsel publish --workspace
```

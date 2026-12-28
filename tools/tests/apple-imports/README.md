# Private archive checks

Run the kit laws from the checkout root. The test fixture contains the
Security and CoreFoundation lists for both platforms. On macOS, the Direct shell and
prepared host call the frameworks directly. The Mach-O link check covers their imports.

```bash
hirsel test tools/tests/apple-imports --all --frozen --fixture kit=tools/native-toolchain
```

To check the actual archives, set the seven variables below to the
corresponding archive paths. Supply unmodified POSIX output from `nm`.
Run it on macOS, whose `nm` reads both Mach-O and ELF archives.
The checker compares every external name and kind, including duplicates.

```bash
set -eo pipefail
mkdir -p target
hirsel build tools/tests/apple-imports --frozen -o target/archive-imports
for name in RESOLVER_X86_64 RESOLVER_AARCH64 RESOLVER_DARWIN RESOLVER_IOS RESOLVER_IOS_SIM \
            TRUST_APPLE_IOS TRUST_APPLE_IOS_SIM; do
  xcrun nm --extern-only --print-file-name --format=posix \
    "${!name:?missing archive}" | target/archive-imports "$name"
done
```

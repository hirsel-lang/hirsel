# Measuring Desk Parquet exports

Build the series as a second entry in a disposable copy of the platform
workspace. This gives it access to the private Desk writer without adding a
benchmark command to the shipped program. Run from the repository root on Linux.

```bash
set -e
work=target/desk-series
mkdir -p "$work"
test ! -e "$work/programs"
cp -R core/programs "$work/"
d=$work/programs/platform
cp tools/tests/desk-export/series.hirsel "$d/"
sed -i '/("store-desk.hirsel", "store_desk"),/a\        ("series.hirsel", "store_desk"),' "$d/hirsel.hdata"
sed -i '/^    tests: Some/i\    build: Some(Build(root_limit: Some(134217728))),' "$d/hirsel.hdata"
hirsel build "$d" --entry platform@1/store_desk/series_main --release --frozen \
  --package-store "$PWD/core/vendor" --grant Stdout --grant Clock \
  --dir . --grant ReadOnlyDir=/proc/self -o "$work/desk"
cd "$work"
for pass in verify time time time time time; do
  for pair in narrow:512 narrow:16384 wide:512 wide:8192 many:32768 many:262144; do
    for delay in 0 1000000; do
      for mode in "$pass" fail; do
        ./desk "${pair%:*}" "${pair#*:}" "$delay" "$mode"
      done
    done
  done
done
```

Run `desk wide 131072 DELAY time` separately in a fresh disposable directory
for each delay. Record a capacity refusal and inspect the directory for
published output before removing it. An unhandled capacity fault can leave
staging files. Never include a refusal in the successful throughput samples.

The measured interval includes key and value encoding, Desk collection
writing, finalization, manifest creation and a directory rename. It excludes
source paging, fixture pool generation and readback. The harness supplies
a filesystem sink, staging, publication and cleanup. It delays each data
record by the requested nanoseconds. The narrow and many-group series use
unsigned integers. The wide series uses a fixed pool of 512-byte strings
with a 24 KiB string every sixteenth row. All use the same 128 MiB root grant.

CSV fields are shape, rows, delay ns, mode, encoded input bytes, Parquet bytes,
groups, largest compressed group bytes, parts, first complete group ns,
publication ns and peak process RSS KiB through publication. First group time
comes from the first completed sink write covering the last byte of that
group, located using the published footer. Divide input by Parquet bytes
for the compression ratio and rows by publication seconds for throughput.
Verification also decodes and compares every key and value in order. Failure
runs return the first four fields and cleanup ns from the injected error
after the first data write through removal of the temporary directory.

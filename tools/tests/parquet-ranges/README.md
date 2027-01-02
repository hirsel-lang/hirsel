# Selective Parquet reads over S3

Run on Linux from the repository root. The exact Parquet and S3 packages are
in `core/vendor`. The simulator law checks the conditional GETs against the
independent writer's column offsets. The live run also reuses the analytics
interoperability fixture.

```bash
set -e
p=tools/tests/parquet-ranges
mkdir -p target/ranges
git clone https://github.com/hirsel-lang/analytics.git target/ranges/analytics
git -C target/ranges/analytics checkout --detach cdcc806968cba7390cc4ad98ed4ec88627345e0a
cp target/ranges/analytics/fixtures/events.parquet target/ranges/
hirsel test "$p" --exact local/parquet_ranges@1/main/partial_footer_retry_preserves_typed_results_and_wire_accounting \
  --frozen --package-store core/vendor \
  --grant Clock --test-timeout 300
hirsel build "$p" --frozen --package-store core/vendor \
  --grant Stdout --grant Clock --grant Random --grant Tasks \
  --grant 'Net=Connect 127.0.0.1/32 19074-19074;Resolve 127.0.0.1' \
  --dir . --grant ReadOnlyDir=/proc/self -o target/ranges/read
cd target/ranges
for g in 8 16 32 64 256; do hirsel launcher run ./read -- write "$g"; done
```

The four-group object comes from PyArrow. Larger objects keep the same schema,
32 rows per group, uncompressed pages and 1 KiB of payload between projected
columns. Copy the six Parquet files unchanged to a separate host. From the
checkout root on that host, build the [native local bucket](../../../core/programs/local_bucket/cli.hirsel)
and serve a fresh in-memory store. The `serve` entry reads the configuration
through `START` and keeps serving after stdin closes. Keep the fixture running
through verification and timing, then interrupt it to release the scratch directory.

```bash
set -e
mkdir -p target
hirsel build core/programs/local_bucket --frozen --package-store core/vendor \
  --entry hirsel.ai/local_bucket@1/local_bucket_main/serve \
  --grant Stdin --grant Stdout --grant Stderr --grant Clock --grant Random --grant Tasks \
  --grant 'Net=Listen 127.0.0.1/32 19074-19074' --dir . \
  --set build.root_limit=536870912 -o target/local-serve
(
  bucket=$PWD/target/local-serve
  work=$(mktemp -d /dev/shm/hirsel-ranges.XXXXXXXX)
  trap 'rm -rf -- "$work"' EXIT
  seed=$(openssl rand -hex 32)
  printf 'machine 127.0.0.1 login seed password %s\n' "$seed" >"$work/netrc"
  printf 'Upload credentials file is %s/netrc\n' "$work"
  mkdir "$work/store"
  cd "$work/store"
  "$bucket" <<CFG
bucket drill
region us-east-1
port 19074
max_body 16777216
max_connections 2
handler_bytes 67108864
principal seed $seed
grant drill * 01000
principal reader reader-fixture-secret
grant drill * 10000
START
CFG
)
```

After `READY`, run the following in a second terminal in the directory containing
the six files. The bucket verifies SigV4 and signs replies. Only `seed` can
write, and only `reader` can read. Set `NETRC` to the temporary file path
printed on startup. The reader key is public fixture data for loopback only.
The conditional uploads refuse to replace existing objects. Make no further
writes during the run.

```bash
set -e
for name in events.parquet rows-{8,16,32,64,256}.parquet; do
  curl --fail --silent --show-error --aws-sigv4 aws:amz:us-east-1:s3 \
    --netrc-file "${NETRC:?set NETRC to the printed path}" -H 'Expect:' -H 'If-None-Match: *' \
    --upload-file "$name" "http://127.0.0.1:19074/drill/$name"
done
```

On the reader host, forward the fixture with
`ssh -N -L 127.0.0.1:19074:127.0.0.1:19074 HOST`. Use a fixed CPU set.
Run the entire verification matrix before collecting timings. Each verification
reads every field of every local row without a predicate and compares all
projected rows in order. The timed arms share a typed projection and filter.
Only the download plan differs. One process reads an empty cache then reuses
its bytes with the same query. There is one outstanding request at a time.

```bash
set -e
for mode in verify time; do
  reps=1
  if test "$mode" = time; then reps=7; fi
  for rep in $(seq 1 "$reps"); do
    for g in 4 8 16 32 64 256; do
      name=rows-$g.parquet
      if test "$g" = 4; then name=events.parquet; fi
      size=$(stat -c %s "$name")
      for query in cluster scatter dense empty; do
        arms="ranges whole"
        if ((rep % 2 == 0)); then arms="whole ranges"; fi
        for arm in $arms; do
          hirsel launcher run ./read -- "$mode" "$g" "$size" "$query" "$arm"
        done
      done
    done
  done
done
```

CSV fields are object, size, query, whole, warm, rows, sum, requests,
serial rounds, response body bytes, peak live input bytes, first typed row ns
(`NA` for no match), completion ns and process high-water RSS KiB.
Peak input includes the staged data and live reply during copying. RSS includes
decoder and runtime allocations. Completion includes all typed rows and excludes
the summary checksum and reporting. Report min, median and max separately for
each cache state. Compare all sums and row counts with the verification pass.

Use immutable objects. The cold scan includes one HEAD to pin the strong ETag
and length. Both arms use conditional GETs, including the single full-length
GET. A warm scan reuses that revision without another HEAD. The fault laws count interrupted payloads and
their retries. A hidden transport retry invalidates a timed sample because
the client exposes attempt counts but no byte count for a discarded prefix.
For a wire trace, record method, Range, If-Match, response code,
Content-Range, ETag and delivered length on the fixture loopback. HEAD has
no response body. Match every GET against the opening ETag and verify that
the sum of response lengths agrees with the client.

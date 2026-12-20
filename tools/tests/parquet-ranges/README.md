# Selective Parquet reads over S3

Run on Linux from the repository root. Reuse the analytics interoperability
fixture and its exact Parquet and S3 packages. Its simulator law checks the
conditional GETs against the independent writer's column offsets.

```bash
set -e
p=tools/tests/parquet-ranges
mkdir -p target/ranges
git clone https://github.com/hirsel-lang/analytics.git target/ranges/analytics
(
  cd target/ranges/analytics
  git checkout --detach cdcc806968cba7390cc4ad98ed4ec88627345e0a
  hirsel vendor . --output packages
)
store=$PWD/target/ranges/analytics/packages
cp target/ranges/analytics/fixtures/events.parquet target/ranges/
hirsel test "$p" --all -j 2 --no-cache --frozen --package-store "$store" \
  --grant Clock --test-timeout 300
hirsel build "$p" --release --frozen --package-store "$store" \
  --grant Stdout --grant Clock --grant Random --grant Tasks \
  --grant 'Net=Connect 127.0.0.1/32 19074-19074;Resolve 127.0.0.1' \
  --dir . --grant ReadOnlyDir=/proc/self -o target/ranges/read
cd target/ranges
for g in 8 16 32 64 256; do hirsel launcher run ./read -- write "$g"; done
```

The four-group object comes from PyArrow. Larger objects keep the same schema,
32 rows per group, uncompressed pages and 1 KiB of payload between projected
columns. Copy the six Parquet files unchanged to a separate host. Serve them from memory with
the repository's signed object fixture. From the repository root on the
fixture host, run the following with the fixture directory as the argument.
Keep the fixture alive during verification and timing.

```bash
PYTHONPATH=tools/tests python3 -B - /path/to/objects <<'PY'
import functools, pathlib, sys
from http.server import ThreadingHTTPServer
import store_object_server as fixture
fixture.ObjectHandler.disable_nagle_algorithm = True
fixture.etag = functools.lru_cache(maxsize=10)(fixture.etag)
with ThreadingHTTPServer(("127.0.0.1", 19074), fixture.ObjectHandler) as server:
    server.objects = {p.name: p.read_bytes() for p in pathlib.Path(sys.argv[1]).glob("*.parquet")}
    server.denied, server.requests = [], []
    for data in server.objects.values():
        fixture.etag(data)
    server.serve_forever()
PY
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
For a server-side trace, record method, Range, If-Match, response code,
Content-Range, ETag and delivered length at ObjectHandler.answer. HEAD has
no response body. Match every GET against the opening ETag and verify that
the sum of response lengths agrees with the client.

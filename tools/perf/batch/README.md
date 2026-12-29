# Batch record readers

Each program prepares 256 byte buffers before timing and rotates through them
in a fixed permutation. Both fold over length-prefixed records with a scoped
callback. The short probe uses a one-byte count and one-byte record lengths.
The wide probe reads a variable-width count and two-byte lengths on its timed
path. A separate four-byte decoder returns a length and its width. The compiler
law exercises that decoder with complete and truncated records.

Run from this directory. Set `RUN` to an existing output directory and `CPU` to
an available core. Use a release build of the compiler being measured.

```bash
set -euo pipefail
export HIRSEL_CACHE_DIR="$HOME/.cache/hirsel"
HIRSEL="$HIRSEL_CACHE_DIR/compiler-kit/hirsel"
for shape in short-batch wide-batch; do
    "$HIRSEL" build "$shape" --release --locked -o "$RUN/$shape"
done
for round in {1..12}; do
    for key in a b c d; do
        for shape in short-batch wide-batch; do
            if [[ "$shape" == short-batch && "$key" == d ]]; then continue; fi
            printf '%s' "$key" | taskset -c "$CPU" perf stat -x, \
                -e instructions:u,cycles:u,branches:u,branch-misses:u \
                -o "$RUN/$shape.$key.$round.perf" "$RUN/$shape" \
                > "$RUN/$shape.$key.$round.out"
        done
    done
done
```

The three output fields are checksum, operations and elapsed nanoseconds.
Check the checksum before dividing time and counters by operations. Use the
median per operation across rounds. Process counters include setup and output.
When comparing revisions, interleave their binaries for each key in each round.

| Key | Work per operation | Operations | Short checksum | Wide checksum |
| --- | --- | ---: | ---: | ---: |
| a | Fold one record | 8,000,000 | 15125313636503892480 | 4267559898508706816 |
| b | Fold 16 with the final payload one byte short | 1,000,000 | 7819324268772970336 | 7819324268772970336 |
| c | Fold 16 complete records | 1,000,000 | 7169389859803702784 | 7080891318851996160 |
| d | Validate 16 complete records | 1,000,000 | — | 10995083876928051264 |

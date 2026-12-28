# Store Moonshot Consumers (`store_moonshot_consumers`)

Representative pure-Hirsel Store consumers used to gate Store page/write layout work and semantic WAL replay work on matched `perf stat` / ABBA receipts before changing engine internals.

## Consumers

1. **Consumer (2) — YCSB E + Wide-Row Scan (`ycsb_e.hirsel`):**
   - `ycsb_preload_only`, `ycsb_read_empty`, `ycsb_seek_only`, `ycsb_scan_only`, `ycsb_insert_only`, `ycsb_mixed`: 100,000 rows (16 B keys, 100 B values), 20,000 ops (95% range scan `1..100` + 5% single-row insert). Additive subtraction isolates `read_tx_open`, `seek`, `leaf walk`, and `insert`.
   - `wide_preload_only`, `wide_seek_only`, `wide_full_scan`, `wide_narrow_scan`: 20,000 wide rows (10-field ~1 KiB `WideRow` vs projected 2-field `NarrowRow`), 10,000 range scans `1..50` with identical keys and digest oracle, isolating `projection` decode/allocation overhead.
2. **Consumer (4) — Overwrite-Heavy `recovered·40` / Hot-Key Replay (`reopen.hirsel`):**
   - `reopen_streams_write` + `reopen_run`: 32 ordered streams, 1,000 turns × 16 ordered calls = 16,000 frames (`durable` every 4 turns = 64 calls/group).
   - `reopen_mixed_write` + `reopen_run`: combined ordered streams + hot 1,000-key balance table overwrites inside each ordered body.
   - `reopen_table_hot_write` + `reopen_run`: 1,000 hot keys × 16 overwrites = 16,000 commits (exercises `[Store Reopen Opt v5]` sorted-batch `TableOverlay`).
   - `reopen_table_net_write` + `reopen_run`: semantic-equivalent final state (1,000 net keys × 1 write).
3. **Smoke check:** `smoke` runs bounded `ycsb_mixed`, `wide_full_scan`, and `wide_narrow_scan` checks.

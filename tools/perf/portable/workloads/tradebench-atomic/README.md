# Fixed-layout trading and settlement

The [atomic specification](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/specs/atomic.md)
fixes message generation, order storage, matching, settlement and the final
hashes. Unlike the matching-only [order book](../orderbook/README.md), this
row exercises balance and position holds, fees, replacement, self-trade
prevention and reconciliation across one million messages.

The [Hirsel implementation](hirsel/main.hirsel) uses six typed arrays for
metadata, quantity, held funds, previous and next links, and activity. Each
side keeps price-level bitsets and FIFO heads and tails. The [C++ peer](peer.cpp)
adapts [upstream C++](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/cpp/tradebench_atomic.cpp)
with local timing and JSON output under the [MIT license](LICENSE). Its array
accesses use unchecked offsets. The [safe Rust control](peer.rs) adapts
[upstream Rust](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/rust/src/main_atomic.rs)
with checked array access, local timing and JSON output. All three engines
finish the ledger and book hashes before returning a result.

[Shared setup](../../tradebench.mk) runs all three executables at 1, 1,000 and
1,000,000 messages and compares every field except elapsed time with the
[reference answers](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/reference/expected_atomic.json).
Every timed sample must agree with the full reference, including fills, fees,
volume, notional, work count and all four hashes. The [laws](hirsel/laws.hirsel)
exercise queue order, price-word boundaries and conservation of holds.

Epoch 2 measures the whole process, including allocation, message generation,
reconciliation, reporting and exit. The portable runner takes five samples
after a warmup on a pinned CPU. The internal `kernel_ns` value is diagnostic.
The upstream 93-run experiment uses different hardware and sampling.

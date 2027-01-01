# Batch settlement

Both rows process five million transactions against 4,096 accounts. At the end
of each 65,536-message batch and at the end of the last partial batch, each
account with a nonzero pending balance receives one posting. Net volume counts
positive postings. Both rows hash all final balances in account order.

* [`settle`](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/specs/baseline.md#settle-algorithm)
  starts each account at one trillion units. A transfer to the same account
  goes to the next account instead.
* [`settle2`](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/specs/exchange.md#settle2-n)
  starts each account at one million units and reserves the final account for
  fees. It tracks transaction IDs in a byte array and rejects duplicate IDs,
  transfers to the same account and debits exceeding available funds. The
  funds check includes pending entries. A rejection at a batch boundary still
  triggers settlement.

The [Hirsel ledger](hirsel/ledger.hirsel) generates each sequence by adding
its stride. It retains the low 16 bits and reduces the state by the output
modulus shifted left by 16. At a 64-bit wrap it restarts the sequence at the
wrapped value within the same batch. The [C++ control](peer.cpp) evaluates
the specified multiplication, shift and remainder for each transaction.
The [safe Rust control](peer.rs) adapts both kernels from [upstream Rust](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/rust/src/main_safe.rs)
under the [MIT license](LICENSE). It shares the batch posting loop and
keeps the original layouts, with separate balance and pending arrays for
`settle` and an array of account records for `settle2`.

[Shared setup](../../tradebench.mk) checks all three binaries against seven answers
from the MIT-licensed upstream [baseline](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/reference/expected_baseline.json)
and [exchange](https://github.com/mazshakibaii/modern-systems-benchmark/blob/5edbfc33b3a870807c45bbb24de893d303fda365/tradebench/reference/expected_exchange.json)
fixtures. Message 23 is a duplicate. The [laws](hirsel/laws.hirsel) also
force a duplicate on the last message of a full batch and check every balance.

The portable runner measures each whole process, including startup, allocation,
reconciliation and output. Every sample checks the counters, checksum and work
against both the pinned answer and the other engines. `kernel_ns` is diagnostic.

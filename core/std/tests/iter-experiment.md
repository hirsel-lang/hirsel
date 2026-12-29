# Stdlib Optimization Experiment 2

This checked experiment compares four pure-Hirsel pipeline shapes with the
handwritten loop used by the consumer.

- next is a pull cursor returning Option[T].
- push is a sink-driven filter/map/emit pipeline.
- each is a single internal-iterator callback.
- fold passes the accumulator through one callback.
- chunks passes borrowed 64-element views to an inner loop.

The sources in iter.hirsel are retained as executable negative results. No
public iterator module is shipped. Each candidate inlines, but none beats the
handwritten loop and the reference peers on the measured consumer shapes.

## Reproduction

The run used an x86-64 P-core runner, the shared compiler kit at revision
6ceb70bdeb91ae8cd796d9d9a77a6328f0fe34a1, and P-core affinity from
/sys/devices/cpu_core/cpus. Every counter run used

    taskset -c "$(cat /sys/devices/cpu_core/cpus)" perf stat -e instructions:u,cycles:u,branch-misses:u

cpu_atom was <not counted> for every run. The score and byte rows were
interleaved direct/push/direct/push for three pairs. Values below are the
middle of the three direct/push counter readings. The peer rows are one
matching counter run. Wall values are the consumer's own
mono_ns reading in nanoseconds.

| consumer and shape | instructions | cycles | branch misses | wall ns |
| --- | ---: | ---: | ---: | ---: |
| score handwritten loop | 1,469,890,259 | 447,218,674 | 1,503,616 | 117,968,048 |
| score pull cursor | 2,476,523,260 | 779,607,501 | 3,345,606 | 216,163,128 |
| score push sink | 1,287,961,424 | 648,808,746 | 1,671,625 | 171,414,597 |
| score Rust iterator peer | 881,409,817 | 408,755,192 | 6,884 | 106,975,227 |
| score C++ ranges peer | 1,456,249,591 | 513,807,101 | 40,072 | 135,122,863 |
| byte handwritten loop | 1,447,804,438 | 407,632,847 | 337,271 | 108,926,255 |
| byte pull cursor | 2,454,437,467 | 731,140,835 | 584,786 | 236,584,643 |
| byte push sink | 2,106,128,330 | 712,031,544 | 4,492,743 | 191,168,929 |
| byte Rust iterator peer | 881,411,844 | 414,841,046 | 8,846 | 106,478,781 |
| byte C++ ranges peer | 1,757,067,071 | 468,366,674 | 526,747 | 120,158,815 |
| frame-log handwritten loop | 328,073,719 | 134,366,864 | 1,302,345 | 28,134,191 |
| frame-log chunked views | 330,440,393 | 135,739,308 | 1,309,371 | 41,313,818 |

The frame-log consumer's output remained
sha256=f73513fa2ed92c740b7590abb4837b9a4b90e201e86798bba53f114f6ecfc9dd
for both shapes. The collections oracle remains checked separately.

The negative result is the representation cost, rather than a compiler
correctness failure. The pull cursor's generated score_pull body is 174
bytes of machine code versus 108 for the direct loop. The guarded cursor is
111 bytes, but does not improve the real frame-log consumer. The profiler and
DWARF report all scoped callbacks as inlined. No minimal general compiler miss
was isolated, so this experiment routes no compiler change.

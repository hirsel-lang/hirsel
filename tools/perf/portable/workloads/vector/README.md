# Vector reductions and scale

Hirsel and safe Rust run 200 passes over a ramp of 1,000,003 unsigned 32-bit integers. Each row visits 200,000,600 elements. The final three elements exercise the scalar tail even with eight packed lanes.

| Row | Work per pass | Expected answer |
|---|---|---:|
| `sum` | Replace element zero with the pass number, then sum the whole array with wrapping addition | 776467732 |
| `count` | Count elements below the pass number and accumulate the counts | 19900 |
| `scale` | Multiply every element by three with wrapping arithmetic and report the final value at index one | 2868424865 |

The runner checks each answer and element count on every launch. During setup, `scale check` also verifies each element against its index times 3²⁰⁰ modulo 2³². This checks the tail and keeps every store observable.

The two programs use `x86-64-v3`. Select one idle performance core with the caller's affinity mask. The portable runner records the Rust version, warms both programs once and alternates the order over five measured samples. The `kernel_ns` timer excludes ramp creation. The user instruction and cycle counters cover the whole process. Divide those counters by 200,000,600 for cost per element.

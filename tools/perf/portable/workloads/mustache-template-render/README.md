# Mustache template rendering

Each round compiles or renders 128 different reports. Each report has a 1,000-row
table, a nested context 1 to 24 sections deep, dotted lookups, a header that
includes a second partial, and UTF-8 fields containing all five HTML-sensitive
characters. SplitMix64 starts at `0x4d555354` and advances once per report and
once per row. The same files feed both engines.

## Reproduce

Run `make check HIRSEL=/path/to/hirsel` in this directory. The working directory
is `.hirsel/benchmark`. The portable runner uses its own setup directory instead.
The Hirsel build works offline. The first peer build needs curl, tar, a C++17
compiler, OpenSSL development files and an x86-64-v3 host. The archive and JSON
header are pinned in `mustache.sha256`. Subsequent runs reuse the checked binary
under `~/.cache/hirsel-bench-peers/mustache-template-render`.

- The three library modules come from [hirsel-lang/template at 385bd16c0e9e](https://github.com/hirsel-lang/template/tree/385bd16c0e9e1fddd49dbe356b64f2fdc7e7ebaa).
  The vendored copy spells out exhaustive match arms and lets `render_html` and
  `render_text` take an empty reserved string through to the renderer's state.
  The original functions allocate that string internally.
- The peer uses [kainjow/Mustache 4.1 at c66fdd87f01f](https://github.com/kainjow/Mustache/tree/c66fdd87f01f0b2d1ba704192f27355b77746a5b).
  nlohmann/json 3.12.0 converts fixture data before measurement. Kainjow takes
  numbers as strings and uses false for null. Its escape callback emits
  `&amp;`, `&lt;`, `&gt;`, `&quot;` and `&#39;` for HTML and passes text through.

## Oracle

`corpus.sha256` covers the case list and each template, partial dictionary and
JSON context. `make check` compares the two output directories byte for byte
and checks every file against `answers.txt`. There are 216 HTML and 216 text
outputs, plus eight compile refusals. An unexpected acceptance or rejection
fails the run.

Alongside the reports, 88 examples exercise interpolation, sections, inversions,
dotted names, comments, delimiter changes and partials. Names identify the suite
and zero-based index in [mustache/spec at e8ec001db7f5](https://github.com/mustache/spec/tree/e8ec001db7f594521e773c34866aca2b5d6b0037/specs).
Of these, 85 are verbatim and three use inline delimiter changes. Kainjow 4.1
retains a newline for a standalone delimiter change in delimiters 2, 3 and 4.
The Hirsel laws also check those three original templates against the published
answers. Neither engine's output is normalized.

## Timing

Run `make measure CPU=2` with an available P-core. Each of five interleaved pairs
runs under `taskset` and `setarch x86_64 -R`. The target checks positive core
counts and uncounted atom events on every invocation. It leaves the counters
and kernel times in `results/` below the working directory.

| Row | Rounds | Work per round |
|---|---:|---|
| `compile` | 256 | Compile 66,143 source bytes, retaining the final batch for an HTML check |
| `render_html` | 4 | Render 21,685,767 bytes with escaping |
| `render_text` | 4 | Render 13,038,209 bytes without escaping |

Both drivers preload sources, partials and contexts, and reserve 256 KiB for
each output. The render rows reuse compiled top-level templates and output
storage. Hirsel compiles partials up front. Kainjow parses partial strings
internally at each inclusion. The FIFO window excludes startup, input loading,
buffer allocation, and SHA-256 of the last batch in page order. Kainjow's
internal line buffer and other allocations inside either renderer are included.

## Admission measurement

On an i9-13900, CPU 1, with Hirsel `de506201b406` and GCC 15.2, the medians of
five pairs gave these per-page results. All 30 FIFO windows counted both events
on the core PMU at 100% and left both atom events uncounted. The host was
shared, so the instruction counts are more repeatable than elapsed time.

| Row | Hirsel µs | Kainjow µs | Hirsel instructions | Kainjow instructions |
|---|---:|---:|---:|---:|
| `compile` | 0.999 | 9.054 | 23,476 | 116,052 |
| `render_html` | 294.602 | 742.623 | 5,324,014 | 7,445,787 |
| `render_text` | 213.303 | 524.720 | 3,485,344 | 5,098,771 |

On a second i9-13900, CPU 4, a longer profile confirmed the same hotspots.
`hirsel prof exec ./hirsel --out html.hprof --set host.prof.cpu_hz=197 -- render_html 320`
captured 3,154 samples covering 94.3% of counted cycles, with none lost or
unresolved and seven failed unwinds. `escape.push_html` accounted for 34.7%
of sampled self cycles and `value.get` for 10.3%. In the key scan, a failed
length check sends Hirsel back to compute the address of the next 24-byte
entry from its index. GCC advances a pointer by 24 instead.

The [standalone scan](../../../mine/veins/x64-linear-key-scan/) isolates this
length check with identical hit and miss sequences. Seven repetitions at each
of three sizes gave 153.53 instructions per probe in Hirsel, 106.22 in GCC
and 74.71 in Clang 21.1. The corresponding cycle counts were 21.97, 21.07
and 16.49. The baseline uses GCC and the difference between the largest and
smallest median counts.

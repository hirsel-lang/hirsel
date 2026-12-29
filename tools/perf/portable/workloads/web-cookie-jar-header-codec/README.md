# HTTP cookie headers and cookie jar

Measures the cookie API of `hirsel.ai/web` at
`93734e448042c54737a25e23224de59e009bba79` against two Rust crates:

- `cookie` (cookie-rs) 0.18.4 at `583059dead6d14ccbc31ce4941047a7bb8c7601e`,
  for the header rows;
- `cookie_store` 0.22.1 at `f29b1cf2cce8bd906ce4acec93d48dc9040b2b6d`, for the
  jar rows, with its `preserve_order` feature so lookups return cookies in the
  order RFC 6265 asks for.

Both are the `cookie_store` engine in the results. `write-cookie-8` has a second
peer, `push_str`: eight plain `String::push_str` rounds with no validation. The
peer is built with `opt-level=3`, fat LTO, one codegen unit and
`target-cpu=x86-64-v3`; Hirsel targets `x86-64-v3` too.

## Rows

| Row | One operation |
|---|---|
| `set-short`, `set-full`, `set-long-4k` | parse one `Set-Cookie` line into a borrowed view: two attributes, all attributes, 4 KiB value |
| `owned-parse` | parse one `Set-Cookie` line into an owned cookie |
| `cookie-1`, `cookie-8`, `cookie-32` | split one `Cookie` header of that many pairs |
| `write-set-noexpires`, `write-set-expires` | write one `Set-Cookie` line into a reused buffer |
| `write-cookie-8` | write one eight-pair `Cookie` header into a reused buffer |
| `jar-50` | one store or lookup: store 50 cookies of one site, then 1,000 lookups |
| `jar-3000` | one store or lookup: store 3,000 cookies from 300 hosts, then 30 lookups that return 10 each |
| `jar-header-3000` | the same, and each lookup also writes the request header |
| `jar-replace` | one store or lookup: replace one cookie 100 times, then 30 lookups |
| `jar-expiry` | one store or lookup: four stores and deletions, then 30 lookups |

Every jar cookie is stored for the host that sent it.

## What is timed

Counters run only inside the window, which each program opens and closes
through the `perf stat` control pipe. Inside it are the parse, write, store or
lookup, plus a small fold over the results (lengths, flags, first and last
bytes) that keeps the work alive. Reading the corpus, splitting it into lines,
preparing pairs, hosts and expiry times, and hashing every result field all
happen outside, on both sides.

`harness-ROW` runs the same loop and fold over results prepared in advance, so
its count is the part of a row that is not cookie work. The ratios below include
it on both sides.

`corpus.rs` generates the input and `corpus.sha256` pins it. Setup runs
`make check`, which runs every row, every engine and every `harness-ROW` and
stops unless the field digest, fold, operation count, byte count and number of
matched cookies all agree.

## Result

Hirsel divided by the peer, best sample, so below 1.00 Hirsel needs less. The
last two columns are the harness's share of Hirsel's own cycles.

| Row | Peer | Instructions | Cycles, Intel i9-13900 | Cycles, AMD EPYC 7401P | Harness, Intel | Harness, AMD |
|---|---|---:|---:|---:|---:|---:|
| `set-short` | cookie_store | 0.67 | 0.52 | 0.63 | 35% | 18% |
| `set-full` | cookie_store | 0.48 | 0.32 | 0.41 | 14% | 7% |
| `set-long-4k` | cookie_store | 0.68 | 0.66 | 0.76 | 8% | 5% |
| `owned-parse` | cookie_store | 0.83 | 0.59 | 0.77 | 9% | 9% |
| `cookie-1` | cookie_store | 0.67 | 0.38 | 0.47 | 34% | 50% |
| `cookie-8` | cookie_store | 0.50 | 0.34 | 0.33 | 37% | 28% |
| `cookie-32` | cookie_store | 0.47 | 0.40 | 0.29 | 31% | 27% |
| `write-set-noexpires` | cookie_store | 1.17 | 0.83 | 0.92 | 13% | 9% |
| `write-set-expires` | cookie_store | 0.44 | 0.29 | 0.34 | 6% | 3% |
| `write-cookie-8` | cookie_store | 0.31 | 0.26 | 0.33 | 6% | 4% |
| `write-cookie-8` | push_str | 1.48 | 0.98 | 1.37 | 6% | 4% |
| `jar-50` | cookie_store | 0.25 | 0.16 | 0.17 | 5% | 4% |
| `jar-3000` | cookie_store | 0.47 | 0.39 | 0.44 | 0% | 0% |
| `jar-header-3000` | cookie_store | 0.37 | 0.34 | 0.36 | 0% | 0% |
| `jar-replace` | cookie_store | 0.66 | 0.48 | 0.53 | 3% | 3% |
| `jar-expiry` | cookie_store | 0.26 | 0.23 | 0.25 | 2% | 4% |

Hirsel is slower in one place: on the AMD CPU, plain pushes write a `Cookie`
header in fewer cycles. Hirsel validates every name and value first, which is a
little over half of that difference; the rest is copying. On the Intel CPU the
two are level. `write-set-noexpires` takes more instructions than cookie-rs but
fewer cycles on both.

## What the two sides do differently

- cookie-rs accepts control bytes and malformed names that Hirsel rejects. The
  corpus holds only input that both accept; the package's own laws cover the
  rejected forms.
- cookie-rs writes attributes in another order when there are several, so the
  write rows use combinations that both write the same way.
- Percent-encoded names and values are left out: Hirsel's writer does not encode.
- Header rows call `Cookie::parse` and `Cookie::split_parse`; `write-cookie-8`
  writes each cookie with `stripped()`; the jar rows call `CookieStore::parse`
  and `get_request_values`.

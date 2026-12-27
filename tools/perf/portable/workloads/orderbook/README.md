# Order book

Run `bash hirsel-perf/run --rows orderbook` in a Linux x86-64 bundle with G++, GNU Make, the
OpenSSL headers and AVX2. Each row runs on one thread.

`stream` matches 10,000,000 orders by price and then by time, twice. `latency` reads the clock
before and after every order of one pass and reports the 50th, 99th and 99.99th percentiles. Its
other metrics include those clock reads. A unit is one order or cancellation.

## Peer

`peer.cpp` is the same book in C++, built with G++ `-O3 -march=x86-64-v3`: resting orders in one
array, linked by index into a queue for each price, and a bitmap of the prices that hold orders.

## Input

Both engines draw the orders from one 64-bit linear congruential generator, inside the clock.

## Oracle

Setup compares both engines with [`expected.txt`](expected.txt): the number of trades, the volume
and the SHA-256 of the final book, with every resting order in its queue. Every sample repeats the
three. The laws in [`hirsel/laws.hirsel`](hirsel/laws.hirsel) compare the book with hand-derived
matches.

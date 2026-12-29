# Redis RESP wire parser (`redis_resp_wire_parse`)

Measures `hirsel-lang/redis` `resp.hirsel` at source revision `ac70d6f4706f58db8f7a977d4f3b074087b0dd45` against `redis/hiredis` `v1.5.1`, peeled commit `644e39907c7722a992a51e54f892f4d416a910bd`. The peer is compiled with `clang -std=c11 -O3 -march=x86-64-v3 -flto` and uses `redisReaderFeed`, `redisReaderGetReply`, and `redisFormatCommandArgv`.

## Corpus and oracle

The SplitMix64 seed is `0x52455350`. The corpus has 1,048,576 deterministic pipelined command frames, approximately 64 MiB on the wire. The common mix is GET, SET, HGET and ZADD with 4..64 byte bulk fields and integer scores. Sparse frames add MGET and MSET batches with 16..256 elements plus EXEC. A second preloaded stream contains RESP2 arrays and RESP3 maps, sets, integers and doubles. Fragmented rows feed the immutable command stream in deterministic 17..1460 byte slices. The check also runs 256 malformed length, CRLF and prefix cases.

`make check` compares the generated wire stream, normalized parsed argument records, fragmented records, reply stream and negative status vector byte-for-byte. The frozen [answers.sha256](answers.sha256) records the wire stream, parsed-frame, fragmented-frame, negative-refusal and reply-stream SHA-256 digests. Socket I/O, corpus generation, hashing and process startup are outside the timed interval.

Rows are `parse-full`, `parse-fragmented`, `encode-command` and `encode-reply`. The parser rows use `resp.parse` and hiredis reader APIs. The command encoder row uses `resp.array` and bulk helpers against `redisFormatCommandArgv`. The reply encoder row exercises the RESP2/RESP3 reply helpers and verifies its wire bytes through hiredis before timing.

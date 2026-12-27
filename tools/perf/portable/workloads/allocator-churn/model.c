// Writes the allocation trace, and predicts what every operation on it must do.
//   model trace CAP OUT
//   model expect TRACE CAP TOUCH OBSERVED
// The prediction reads only the trace and allocates no block: it keeps each block's contents as
// runs of one byte.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { OPS = 10000000, CLASSES = 8, LARGEST = 65536 };
static const uint32_t sizes[CLASSES] = {0, 1, 7, 16, 64, 256, 4096, LARGEST};

static void require(int ok, const char *what) {
    if (ok) return;
    fprintf(stderr, "%s\n", what);
    exit(1);
}

static uint64_t splitmix64(uint64_t *state) {
    uint64_t z = *state += 0x9e3779b97f4a7c15;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9;
    z = (z ^ (z >> 27)) * 0x94d049bb133111eb;
    return z ^ (z >> 31);
}

static uint64_t capacity(const char *text) {
    uint64_t cap = strtoull(text, 0, 10);
    require(cap >= 1 && cap <= 1 << 24, "cap");
    return cap;
}

static void trace(uint64_t cap, const char *path) {
    uint32_t *held = malloc(cap * 4), *empty = malloc(cap * 4), *ops = malloc(OPS * 4);
    require(held && empty && ops, "memory");
    for (uint64_t i = 0; i < cap; i++) empty[i] = cap - 1 - i;
    uint64_t seed = 0xdeadbeef, live = 0, count[3] = {0};
    for (uint64_t i = 0; i < OPS; i++) {
        uint64_t draw = splitmix64(&seed), pick = splitmix64(&seed), tenth = draw % 10;
        uint32_t class = draw >> 61, kind = tenth < 2 ? 1 : tenth < 7 ? 0 : 2, slot;
        if (live == 0) kind = 0;
        if (kind == 0 && live == cap) kind = 2;
        if (kind == 0) {
            slot = empty[cap - live - 1];
            held[live++] = slot;
        } else {
            uint64_t at = pick % live;
            slot = held[at];
            if (kind == 2) {
                class = 0;
                held[at] = held[--live];
                empty[cap - live - 1] = slot;
            }
        }
        count[kind]++;
        ops[i] = kind | class << 2 | slot << 5;
    }
    FILE *f = fopen(path, "wb");
    require(f && fwrite(ops, 4, OPS, f) == OPS && !fclose(f), "write trace");
    printf("cap=%lu ops=%d alloc=%lu realloc=%lu free=%lu live=%lu\n", cap, OPS, count[0],
           count[1], count[2], live);
}

struct run { uint32_t end; uint8_t byte; };
// Sizes only grow by appending a run, so a block never has more runs than there are sizes.
struct block { uint32_t held, size, runs; struct run run[CLASSES]; };

static uint64_t digest(const struct block *b, uint32_t touch) {
    static uint8_t raw[LARGEST + 8];
    uint32_t n = b->size < touch ? b->size : touch, at = 0;
    for (uint32_t r = 0; r < b->runs && at < n; r++) {
        uint32_t end = b->run[r].end < n ? b->run[r].end : n;
        memset(raw + at, b->run[r].byte, end - at);
        at = end;
    }
    require(at == n, "runs");
    memset(raw + n, 0, 8);
    uint64_t h = n;
    for (at = 0; at < n; at += 8) {
        uint64_t w;
        memcpy(&w, raw + at, 8);
        h ^= w;
        h = (h << 29 | h >> 35) * 0x9e3779b97f4a7c15;
    }
    return h;
}

static void expect(const char *input, uint64_t cap, uint32_t touch, const char *output) {
    FILE *in = fopen(input, "rb"), *out = fopen(output, "wb");
    struct block *blocks = calloc(cap, sizeof *blocks);
    require(in && out && blocks, "open");
    uint64_t live = 0, bytes = 0, peak = 0, ops = 0;
    uint32_t op;
    for (; fread(&op, 4, 1, in) == 1; ops++) {
        uint32_t kind = op & 3, size = sizes[op >> 2 & 7];
        require(kind < 3 && op >> 5 < cap, "operation");
        struct block *b = &blocks[op >> 5];
        require(b->held == (kind != 0), "slot");
        if (kind == 2) {
            struct { uint64_t bytes; uint32_t live, size; uint64_t digest; } seen =
                {bytes -= b->size, --live, b->size, digest(b, touch)};
            require(fwrite(&seen, 24, 1, out) == 1, "write");
            b->held = 0;
            continue;
        }
        if (kind == 0) {
            *b = (struct block){.held = 1};
            live++;
        }
        bytes += size - (uint64_t)b->size;
        while (b->runs && (b->runs > 1 ? b->run[b->runs - 2].end : 0) >= size) b->runs--;
        if (b->runs && b->run[b->runs - 1].end > size) b->run[b->runs - 1].end = size;
        if (size > b->size) {
            require(b->runs < CLASSES, "run count");
            b->run[b->runs++] = (struct run){size, 1 + ops % 255};
        }
        b->size = size;
        if (bytes > peak) peak = bytes;
        struct { uint64_t bytes; uint32_t live, size; uint64_t digest; } seen =
            {bytes, live, size, digest(b, touch)};
        require(fwrite(&seen, 24, 1, out) == 1, "write");
    }
    require(ops == OPS && feof(in) && !fclose(out), "length");
    uint64_t all = 0;
    for (uint64_t i = 0; i < cap; i++) {
        if (blocks[i].held) all = (all ^ digest(&blocks[i], touch)) * 0x100000001b3 + i;
    }
    printf("ops=%lu live=%lu bytes=%lu digest=%lu\n", ops, live, bytes, all);
    fprintf(stderr, "peak live bytes %lu\n", peak);
}

int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "trace")) trace(capacity(argv[2]), argv[3]);
    else if (argc == 6 && !strcmp(argv[1], "expect"))
        expect(argv[2], capacity(argv[3]), strtoul(argv[4], 0, 10), argv[5]);
    else require(0, "model trace CAP OUT | model expect TRACE CAP TOUCH OBSERVED");
}

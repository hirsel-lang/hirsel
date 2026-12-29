#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t state = 0x47504431;

static uint64_t next(void) {
    uint64_t x = (state += UINT64_C(0x9e3779b97f4a7c15));
    x = (x ^ (x >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)) * UINT64_C(0x94d049bb133111eb);
    return x ^ (x >> 31);
}

static FILE *open_file(const char *row, const char *suffix) {
    char path[80];
    snprintf(path, sizeof(path), "%s.%s", row, suffix);
    FILE *f = fopen(path, "wb");
    if (!f) exit(1);
    return f;
}

static void number(FILE *f, uint64_t x) {
    for (int i = 0; i < 8; ++i, x >>= 8) fputc(x & 255, f);
}

static void blob(FILE *f, const uint8_t *bytes, unsigned n) {
    number(f, n);
    if (fwrite(bytes, 1, n, f) != n) exit(1);
}

static unsigned header(uint8_t *p, unsigned n) {
    unsigned used = 0;
    while (n >= 128) {
        p[used++] = 128 | (n & 127);
        n >>= 7;
    }
    p[used++] = n;
    return used;
}

static unsigned copy(uint8_t *p, unsigned at, unsigned n) {
    uint64_t fields = at | ((uint64_t)(n == 65536 ? 0 : n) << 32);
    unsigned used = 1;
    p[0] = 128;
    for (int i = 0; i < 7; ++i, fields >>= 8) {
        if (fields & 255) {
            p[0] |= 1 << i;
            p[used++] = fields & 255;
        }
    }
    return used;
}

static void fill(uint8_t *p, unsigned n, int source) {
    const char text[] = "fn read(data: Bytes) -> u64 {\n    list.len(data)\n}\n";
    unsigned start = next() % (sizeof(text) - 1);
    for (unsigned i = 0; i < n; ++i)
        p[i] = source ? (uint8_t)text[(start + i) % (sizeof(text) - 1)] : (uint8_t)next();
}

enum { MAX = 2 << 20 };
static uint8_t base[MAX], target[MAX], delta[2 * MAX + 64];

static void row(const char *name, unsigned count, int large, int inserts, unsigned hops) {
    FILE *all = open_file(name, "bin"), *bases = open_file(name, "bases");
    FILE *programs = open_file(name, "programs"), *targets = open_file(name, "targets");
    number(all, count);
    for (unsigned i = 0; i < count; ++i) {
        unsigned n = large ? (8192 + next() % 98305) : (64 + next() % 961);
        if (!i) n = large ? MAX : 64;
        if (i == 1) n = large ? 65536 : 1024;
        if (hops > 1) n = 1024 + next() % 14337;
        fill(base, n, i & 1);
        blob(all, base, n);
        blob(bases, base, n);
        number(all, hops);
        for (unsigned h = 0; h < hops; ++h) {
            memcpy(target, base, n);
            unsigned k = header(delta, n);
            k += header(delta + k, n);
            unsigned pos = 0;
            while (pos < n) {
                unsigned span = inserts ? 1 + next() % 15 : 64 + next() % (large ? 16384 : 448);
                if (large && i < 2 && !pos) span = i ? 65536 : 131071;
                if (span > n - pos) span = n - pos;
                k += copy(delta + k, pos, span);
                pos += span;
                if (pos == n) break;
                unsigned patch = inserts ? 16 + next() % 112 : 1 + next() % 13;
                if (patch > n - pos) patch = n - pos;
                fill(target + pos, patch, i & 1);
                delta[k++] = patch;
                memcpy(delta + k, target + pos, patch);
                k += patch;
                pos += patch;
            }
            blob(all, delta, k);
            blob(all, target, n);
            blob(programs, delta, k);
            blob(targets, target, n);
            memcpy(base, target, n);
        }
    }
    if (fclose(all) || fclose(bases) || fclose(programs) || fclose(targets)) exit(1);
}

int main(void) {
    row("small-copy", 768, 0, 0, 1);
    row("small-insert", 768, 0, 1, 1);
    row("large-copy", 192, 1, 0, 1);
    row("large-insert", 192, 1, 1, 1);
    row("chain", 128, 1, 0, 16);
    FILE *f = open_file("edges", "bin");
    number(f, 2);
    blob(f, base, 0);
    number(f, 1);
    blob(f, (const uint8_t *)"\0\1\1x", 4);
    blob(f, (const uint8_t *)"x", 1);
    blob(f, (const uint8_t *)"x", 1);
    number(f, 1);
    blob(f, (const uint8_t *)"\1\0", 2);
    blob(f, base, 0);
    if (fclose(f)) return 1;
    f = open_file("damaged", "bin");
    number(f, 6);
    blob(f, (const uint8_t *)"\200", 1);
    blob(f, (const uint8_t *)"\1\2\220\2", 4);
    blob(f, (const uint8_t *)"\1\0\0", 3);
    blob(f, (const uint8_t *)"\1\2\1x", 4);
    blob(f, (const uint8_t *)"\1\1\1x\1y", 6);
    blob(f, (const uint8_t *)"\1\200\200\200\1", 5);
    return fclose(f) != 0;
}

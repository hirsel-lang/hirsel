#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { uint64_t present; char *label; uint64_t fields[22]; } Row;
static void drop(Row *rows) {
    for (int j = 0; j < 32; ++j) if (rows[j].present) free(rows[j].label);
    free(rows);
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), acc = 17;
    Row *rows = calloc(32, sizeof(Row));
    for (int i = 0; i < 32; ++i)
        for (int j = 0; j < 22; ++j) rows[i].fields[j] = i;
    for (uint64_t i = 0; i < n; ++i) {
        rows[i & 31].fields[i % 22] = acc ^ i;
        Row *next = malloc(32 * sizeof(Row));
        for (int j = 0; j < 32; ++j) {
            next[j] = rows[j];
            if (rows[j].present) next[j].label = strdup(rows[j].label);
        }
        acc = acc * 31 ^ next[(i + 11) & 31].fields[(i + 7) % 22];
        drop(rows); rows = next;
    }
    for (int i = 0; i < 32; ++i)
        for (int j = 0; j < 22; ++j) acc = acc * 31 ^ rows[i].fields[j];
    drop(rows); printf("%llu\n", (unsigned long long)acc);
}

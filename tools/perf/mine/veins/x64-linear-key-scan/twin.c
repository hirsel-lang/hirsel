#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { char *data; uint64_t len; } Key;
typedef struct { Key *key; uint64_t a, b; } Entry;

int main(int argc, char **argv) {
    if (argc != 2) return 1;
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 7;
    Entry *entries = malloc(24 * sizeof *entries);
    for (size_t i = 1; i <= 24; ++i) {
        Key *key = malloc(sizeof *key);
        *key = (Key){memset(malloc(i), 'x', i), i};
        entries[i - 1] = (Entry){key, i * 19, i * 53};
    }
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t len = 1 + ((i ^ (sum >> 9)) & 31), v = 0;
        for (size_t j = 0; j < 24; ++j) {
            if (entries[j].key->len == len) {
                v = entries[j].a ^ entries[j].b;
                break;
            }
        }
        sum = sum * 31 + v;
    }
    printf("%llu\n", (unsigned long long)sum);
}

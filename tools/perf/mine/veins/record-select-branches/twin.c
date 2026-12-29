#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct {
    uint64_t key, value;
} Entry;
int main(int argc, char **argv) {
    if (argc < 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    Entry es[256];
    for (int i = 0; i < 256; i++) es[i] = (Entry){9, 5};
    for (uint64_t i = 0; i < n; i++) {
        Entry l = es[i & 254], r = es[(i & 254) | 1];
        uint64_t m = -(uint64_t)(r.key < l.key);
        Entry least = {l.key ^ ((l.key ^ r.key) & m), l.value ^ ((l.value ^ r.value) & m)};
        sum = ((sum ^ least.key) + i) * 0x9e3779b97f4a7c15u;
        es[i & 255] = (Entry){sum, least.value ^ i};
    }
    printf("%llu\n", (unsigned long long)(sum ^ es[7].value));
}

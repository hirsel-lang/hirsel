#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t a, b, c; } Hit;
static inline uint64_t first_hit(const uint8_t *d, size_t n) {
    for (size_t i = 0; i < n; i++) if ((d[i] ^ (uint8_t)(i & 3)) == 0x61) return i;
    return 0;
}
static inline uint64_t collect(const uint8_t *d, size_t n, Hit *hits, size_t cap) {
    size_t k = 0;
    for (size_t i = 0; i < n; i++) {
        if ((d[i] ^ (uint8_t)(i & 3)) == 0x61) {
            if (k == cap) return i + k;
            hits[k++] = (Hit){ i & 7, i, i + 1 };
        }
    }
    return k;
}
int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], NULL, 10), sum = 0;
    uint8_t d[1024]; for (size_t j = 0; j < 1024; j++) d[j] = 0x61;
    Hit *hits = malloc(512 * sizeof(Hit));
    for (uint64_t i = 0; i < n; i++) {
        uint64_t got = ((i & 15) == 0) ? first_hit(d, 1024) : collect(d, 1024, hits, 512);
        sum = sum * 31ULL + got;
    }
    printf("%llu\n", (unsigned long long)sum);
    free(hits);
}

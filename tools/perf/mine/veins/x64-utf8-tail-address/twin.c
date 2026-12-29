#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t code; uint64_t next; } Scalar;

static Scalar scalar(const unsigned char *data, uint64_t len, uint64_t at) {
    if (at >= len) abort();
    uint32_t x = data[at];
    if (at + 1 >= len) abort();
    uint32_t y = data[at + 1] & 63;
    if (x < 224) return (Scalar){((x & 31) << 6) | y, at + 2};
    if (at + 2 >= len) abort();
    uint32_t z = data[at + 2] & 63;
    return (Scalar){((x & 15) << 12) | (y << 6) | z, at + 3};
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], NULL, 10), at = 0, hash = 7;
    static const unsigned char data[] = "ÉΣ한가ﬃςßİ€각눈ᄒ";
    for (uint64_t i = 0; i < n; ++i) {
        Scalar a = scalar(data, sizeof data - 1, at), b = scalar(data, sizeof data - 1, a.next);
        hash = (hash ^ (a.code ^ b.code)) * 1000003;
        at = b.next == sizeof data - 1 ? 0 : b.next;
    }
    printf("%" PRIu64 "\n", hash);
}

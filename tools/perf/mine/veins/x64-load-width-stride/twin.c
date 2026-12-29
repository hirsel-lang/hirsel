#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static uint64_t hash(const uint8_t *data, uint64_t size) {
    uint64_t hash = size, i = 0;
    while (i < size) {
        uint64_t part;
        if (size - i >= 8) memcpy(&part, data + i, 8);
        else part = data[i];
        hash = (hash ^ part ^ (hash >> 32)) * UINT64_C(0x9e3779b97f4a7c15);
        i += size - i >= 8 ? 8 : 1;
    }
    return hash;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    static const uint8_t data[] = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_";
    for (uint64_t i = 0; i < n; i++) sum = sum * 31 + hash(data, (i & 63) + 1);
    printf("%llu\n", (unsigned long long)sum);
}

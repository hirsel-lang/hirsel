#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint8_t byte(const uint8_t *input, size_t size, uint64_t at) {
    return at < size ? input[at] : 0;
}

static int horizontal(uint8_t head) {
    return head == 32 || head == 9;
}

static uint64_t scan(const uint8_t *input, size_t size, uint64_t n) {
    uint64_t h = 0;
    for (uint64_t i = 0; i < n; ++i) {
        uint64_t at = i & 15;
        while (horizontal(byte(input, size, at))) ++at;
        h = h * 31 + at;
    }
    return h;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const uint8_t input[] = "=  \t\t   =\t   == ";
    printf("%llu\n", (unsigned long long)scan(input, 16, strtoull(argv[1], NULL, 10)));
}

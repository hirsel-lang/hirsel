#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static uint8_t byte(const uint8_t *s, uint64_t len, uint64_t at) {
    return at < len ? s[at] : 0;
}

static uint64_t scan(const uint8_t *s, uint64_t len, uint64_t n) {
    uint64_t hash = 1;
    for (uint64_t i = 0; i < n; ++i)
        hash = hash * 31 + byte(s, len, i & 63);
    return hash;
}

int main(int argc, char **argv) {
    static const uint8_t s[] = "**word** [link](path)\\* `inline` <b>text</b>\n";
    uint64_t hash = scan(s, sizeof s - 1, strtoull(argv[1], NULL, 10));
    printf("%llu\n", (unsigned long long)hash);
    return 0;
}

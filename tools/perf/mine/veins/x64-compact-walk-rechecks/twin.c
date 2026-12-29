#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
/* The same bytes std.json writes: tag, count, body length, elements, then one end offset for each. */
static const char blob[] = "\5\10\0\0\0\62\0\0\0" "\3\1\0\0\0" "1" "\3\2\0\0\0" "22" "\4\3\0\0\0" "abc" "\0"
    "\3\5\0\0\0" "55555" "\4\0\0\0\0" "\2" "\3\7\0\0\0" "1234567"
    "\6\0\0\0\15\0\0\0\25\0\0\0\26\0\0\0\40\0\0\0\45\0\0\0\46\0\0\0\62\0\0";
static uint32_t rd(const uint8_t *p) { uint32_t v; memcpy(&v, p, 4); return v; }

__attribute__((noinline)) static uint64_t total(const uint8_t *doc, uint64_t size) {
    if (size < 9 || doc[0] != 5) return 0;
    uint64_t count = rd(doc + 1), bytes = rd(doc + 5), at = 0, sum = 0;
    if (9 + bytes + 4 * count > size) abort();
    const uint8_t *body = doc + 9, *ends = body + bytes;
    for (uint64_t i = 0; i < count; i++) {
        uint64_t end = rd(ends + 4 * i);
        if (end <= at || end > bytes) abort();
        int text = body[at] == 3 || body[at] == 4;
        if (text && end - at < 5) abort();
        sum += text ? rd(body + at + 1) : 1;
        at = end;
    }
    return sum;
}

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    uint8_t *doc = memcpy(malloc(sizeof blob), blob, sizeof blob);
    for (uint64_t i = 0; i < n; i++) sum = sum * 3 + (total(doc, sizeof blob) ^ i);
    printf("%llu\n", (unsigned long long)sum);
}

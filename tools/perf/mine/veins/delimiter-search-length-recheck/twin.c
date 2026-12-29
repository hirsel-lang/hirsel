#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
struct Input { const unsigned char *data; size_t len; };
static uint64_t scan(const struct Input *s, uint64_t n) {
    const size_t len = s->len;
    uint64_t hash = 7, at = 0;
    for (uint64_t i = 0; i < n; ++i) {
        if (at >= len) {
            at = hash & 7;
            continue;
        }
        if (at >= s->len) abort();
        unsigned char b = s->data[at];
        hash = (hash ^ b) * 31;
        if (b == '/') {
            const unsigned char *p = memchr(s->data + at, '\n', len - at);
            at = p ? (size_t)(p - s->data) : len;
        } else {
            ++at;
        }
    }
    return hash;
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    static const unsigned char text[] = "let total_length = input.len() + count + advance; // next\n";
    printf("%" PRIu64 "\n", scan(&(struct Input){text, sizeof(text)-1}, strtoull(argv[1], NULL, 10)));
}

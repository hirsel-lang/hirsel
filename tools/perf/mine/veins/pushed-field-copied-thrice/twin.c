// Workloads: concurrent_queue. Native copies a large field once, straight into the pushed record.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t w[32]; } Body;
typedef struct { uint64_t tag; Body body; } Event;

__attribute__((noinline)) static uint64_t fill(const Body *pool, Event *out, uint64_t n) {
    uint64_t s = 1, len = 0;
    for (uint64_t i = 0; i < n; i++) {
        out[len].tag = s ^ i, out[len++].body = pool[i & 7];
        if (len == 16) {
            const Event *e = &out[s & 15];
            s = s * 30 + (e->tag ^ e->body.w[s >> 59]);
            len = 0;
        }
    }
    return s;
}

int main(int argc, char **argv) {
    static Body pool[8];
    static Event out[16];
    for (int i = 0; i < 8; i++)
        for (int j = 0; j < 32; j++) pool[i].w[j] = (i * 32 + j) * 77 + 1;
    printf("%lu\n", fill(pool, out, strtoull(argv[1], 0, 10)));
}

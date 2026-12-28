#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

struct Str { char *ptr; uint64_t len, cap; };
struct FlagDesc { struct Str name, value, help, fallback; };

static inline void drop_str(struct Str s) {
    if (s.cap) free(s.ptr);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    uint64_t acc = 0;
    for (uint64_t i = 0; i < n; i++) {
        struct FlagDesc f;
        switch ((i ^ (acc & 3)) & 3) {
        case 0: f = (struct FlagDesc){{"color",5,0},{"MODE",4,0},{"Control color",13,0},{"auto",4,0}}; break;
        case 1: f = (struct FlagDesc){{"format",6,0},{"FMT",3,0},{"Output format",13,0},{"json",4,0}}; break;
        case 2: f = (struct FlagDesc){{"config",6,0},{"PATH",4,0},{"Config path",11,0},{"none",4,0}}; break;
        default: f = (struct FlagDesc){{"jobs",4,0},{"N",1,0},{"Worker count",12,0},{"4",1,0}}; break;
        }
        uint64_t s = f.name.len + f.value.len + f.help.len + f.fallback.len;
        acc = (acc ^ (acc >> 7) ^ (s + i)) & 0xffffffffULL;
        drop_str(f.name); drop_str(f.value); drop_str(f.help); drop_str(f.fallback);
    }
    printf("%llu\n", (unsigned long long)acc);
}

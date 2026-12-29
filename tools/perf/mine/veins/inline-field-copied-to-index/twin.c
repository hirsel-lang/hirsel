#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint64_t key; uint32_t next[13]; uint32_t tower; } Node;

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    uint64_t n = strtoull(argv[1], 0, 10);
    Node *nodes = malloc(64 * sizeof *nodes);
    for (uint32_t i = 0; i < 64; i++) {
        nodes[i].key = i * 7;
        nodes[i].tower = i;
        for (uint32_t lvl = 0; lvl < 13; lvl++) nodes[i].next[lvl] = (i * 5 + lvl * 2 + 1) & 63;
    }
    uint64_t cur = 0, lvl = 7, sum = 0;
    for (uint64_t i = 0; i < n; i++) {
        cur = nodes[cur].next[lvl];
        if (cur >= 64) abort();
        sum += nodes[cur].key;
        lvl = (lvl + 5) & 7;
    }
    printf("%llu\n", (unsigned long long)sum);
    free(nodes);
}

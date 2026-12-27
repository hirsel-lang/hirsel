#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
typedef struct { uint32_t refs, kids, shown, named, size, cost; } Node;
typedef struct { Node *p; uint64_t n; } List;
static Node *at(List *v, uint64_t i) { if (i >= v->n) abort(); return v->p + i; }

int main(int argc, char **argv) {
    uint64_t n = strtoull(argv[1], 0, 10), sum = 0;
    List *v = malloc(sizeof *v);
    *v = (List){malloc(64 * sizeof(Node)), 64};
    for (int i = 0; i < 64; i++) v->p[i] = (Node){1, 2, 3, 4, 7, 6};
    for (uint64_t i = 0; i < n; i++) {
        Node node = *at(v, i & 63);
        node.size += at(v, (i + 1) & 63)->cost;
        node.cost = (node.cost ^ at(v, (i + 1) & 63)->size) + (uint32_t)i;
        *at(v, i & 63) = node;
    }
    for (uint64_t i = 0; i < 64 * 24; i++) {
        Node a = *at(v, i / 24);
        uint32_t word[6] = {a.refs, a.kids, a.shown, a.named, a.size, a.cost};
        sum = sum * 31 + (word[i / 4 % 6] >> (i % 4 * 8) & 255);
    }
    printf("%lu\n", sum);
}

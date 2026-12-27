static unsigned add(unsigned x, unsigned y) { return x + y; }
static unsigned mix(unsigned x, unsigned y) { return (x ^ y) * 16777619; }
static unsigned sub(unsigned x, unsigned y) { return y - x; }
static unsigned rot(unsigned x, unsigned y) { return __builtin_rotateright32(x, y); }

static unsigned (*const ops[])(unsigned, unsigned) = {add, mix, sub, rot};

unsigned run(unsigned n) {
    unsigned x = 13;
    for (unsigned i = 0; i < n; ++i) x = ops[(x + i) & 3](x, i);
    return x;
}

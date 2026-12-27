#include <stdint.h>

enum { WIDTH = 80, HEIGHT = 64 };
struct vertex { int x, y, z; };
static uint16_t depth[WIDTH * HEIGHT];
static uint32_t color[WIDTH * HEIGHT];
static const uint32_t palette[] = {
    0x8c2631, 0x1d94ab, 0xf2da59, 0x38683c,
    0xa62ee2, 0xb14017, 0xa13470, 0x88af23
};

static int edge(struct vertex a, struct vertex b, int x, int y) {
    return (x - a.x) * (b.y - a.y) - (y - a.y) * (b.x - a.x);
}

static int low(int a, int b, int c) {
    int m = a < b ? a : b;
    m = m < c ? m : c;
    return m < 0 ? 0 : m;
}

static int high(int a, int b, int c, int limit) {
    int m = a > b ? a : b;
    m = m > c ? m : c;
    return m < limit ? m : limit - 1;
}

__attribute__((noinline))
static void triangle(struct vertex a, struct vertex b, struct vertex c, unsigned rgb) {
    int area = edge(a, b, c.x, c.y);
    if (area <= 0) return;
    int x0 = low(a.x, b.x, c.x), x1 = high(a.x, b.x, c.x, WIDTH);
    int y0 = low(a.y, b.y, c.y), y1 = high(a.y, b.y, c.y, HEIGHT);
    for (int y = y0; y <= y1; ++y) {
        for (int x = x0; x <= x1; ++x) {
            int u = edge(b, c, x, y), v = edge(c, a, x, y);
            int w = area - u - v;
            if ((u | v | w) < 0) continue;
            unsigned z = (u * a.z + v * b.z + w * c.z) / area;
            int at = y * WIDTH + x;
            if (z <= depth[at]) continue;
            depth[at] = z;
            unsigned light = 128 + (z >> 5);
            unsigned rb = ((rgb & 0xff00ff) * light >> 8) & 0xff00ff;
            unsigned g = ((rgb & 0x00ff00) * light >> 8) & 0x00ff00;
            color[at] = rb | g;
        }
    }
}

static struct vertex point(unsigned i) {
    unsigned k = i * 2654435761u;
    return (struct vertex){(int)(k % 100) - 10, (int)((k >> 9) % 80) - 8,
                           (int)((k >> 20) & 4095)};
}

unsigned run(unsigned n) {
    for (unsigned i = 0; i < n; ++i)
        triangle(point(3*i), point(3*i+1), point(3*i+2), palette[i % 8]);
    unsigned hash = 0;
    for (unsigned i = 0; i < WIDTH * HEIGHT; ++i) hash = hash * 31 + color[i];
    return hash;
}

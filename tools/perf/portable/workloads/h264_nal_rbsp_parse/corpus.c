#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { RECORDS = 131072, MALFORMED = 512, VALID = RECORDS - MALFORMED };
static uint64_t state = 0x48323634ULL;
static uint64_t next64(void) {
    state += 0x9e3779b97f4a7c15ULL;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return z ^ (z >> 31);
}
static void put16(FILE *f, uint16_t x) { fputc(x, f); fputc(x >> 8, f); }
static void put32(FILE *f, uint32_t x) { for (unsigned i=0;i<4;i++) fputc(x >> (8*i), f); }
static void rec(FILE *f, uint8_t kind, uint8_t profile, const uint8_t *p, uint16_t n) {
    fputc(kind, f); fputc(profile, f); put16(f, n); if (n && fwrite(p, 1, n, f) != n) exit(2);
}
int main(int argc, char **argv) {
    const char *dir = argc > 1 ? argv[1] : ".";
    char path[4096]; snprintf(path, sizeof path, "%s/corpus.bin", dir);
    FILE *f = fopen(path, "wb"); if (!f) return 1;
    fwrite("H264COR1", 1, 8, f); put32(f, RECORDS); put32(f, MALFORMED);
    static const uint8_t sps0[] = {0x67,0x42,0xc0,0x1e,0x8c,0x8d,0x40,0xf8,0x63,0xd4,0x44,0x03,0xc2,0x21,0x1a,0x80};
    static const uint8_t sps1[] = {0x67,0x42,0xc0,0x1f,0x8c,0x68,0x0a,0x02,0xff,0x96,0x6a,0x0c,0x0c,0x0c,0x0f,0x08,0x84,0x6a,0x00};
    static const uint8_t sps2[] = {0x67,0x64,0x00,0x1e,0xac,0xd9,0x40,0xa0,0x2f,0xf9,0x70,0x11,0x00,0x00,0x03,0x00,0x01,0x00,0x00,0x03,0x00,0x32,0x0f,0x16,0x2d,0x96};
    static const uint8_t pps0[] = {0x68,0xce,0x3c,0x80};
    static const uint8_t pps1[] = {0x68,0xeb,0xe3,0xcb,0x22,0xc0};
    static const uint8_t slices[][3] = {{0x65,0xe0,0x00},{0x61,0x49,0x00},{0x65,0x23,0x60}};
    for (unsigned i = 0; i < VALID; i++) {
        unsigned slot = i % 12u;
        if (slot == 0 || slot == 6 || slot == 9) {
            unsigned p = (i / 12u) % 3u;
            const uint8_t *b = p == 0 ? sps0 : p == 1 ? sps1 : sps2;
            uint16_t n = p == 0 ? sizeof sps0 : p == 1 ? sizeof sps1 : sizeof sps2;
            rec(f, 0, (uint8_t)p, b, n);
        } else if (slot == 1 || slot == 7 || slot == 10) {
            unsigned p = (i / 12u) & 1u;
            rec(f, 1, (uint8_t)p, p ? pps1 : pps0, p ? sizeof pps1 : sizeof pps0);
        } else if (slot == 2 || slot == 8 || slot == 11) {
            unsigned p = i % 3u;
            uint16_t n = 960;
            uint8_t *b = malloc(n); if (!b) return 2;
            memcpy(b, slices[p], 3);
            for (unsigned j = 3; j < n; j++) b[j] = (uint8_t)(next64() >> 56);
            rec(f, 2, (uint8_t)p, b, n); free(b);
        } else if (slot == 3) {
            const uint8_t b[] = {0x65}; rec(f, 3, 0, b, sizeof b);
        } else if (slot == 4) {
            const uint8_t b[] = {0x78, 0x00, 0x01, 0x65}; rec(f, 3, 1, b, sizeof b);
        } else {
            const uint8_t b[] = {0x7c, 0x85}; rec(f, 3, 2, b, sizeof b);
        }
    }
    for (unsigned i = 0; i < MALFORMED; i++) {
        uint8_t b[8]; uint16_t n;
        switch (i & 3u) {
        case 0: b[0] = 0x80; n = 1; break;
        case 1: b[0] = 0x7c; b[1] = 0xc5; n = 2; break;
        case 2: b[0] = 0x78; b[1] = 0; b[2] = 2; b[3] = 0x65; n = 4; break;
        default: b[0] = 0x79; n = 1; break;
        }
        rec(f, 4, (uint8_t)(i & 3u), b, n);
    }
    int ok = fclose(f) == 0;
    if (!ok) return 1;
    return 0;
}

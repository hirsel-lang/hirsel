#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
// Nettle's public hash descriptor (nettle-meta.h), test oracle only.
extern const struct {
    const char *name;
    unsigned context_size, digest_size, block_size;
    void (*init)(void *);
    void (*update)(void *, size_t, const uint8_t *);
    void (*digest)(void *, size_t, uint8_t *);
} nettle_sha256;

typedef uint64_t word;
typedef unsigned char byte;
extern word XXH3_64bits(const void *, size_t);
#include "../../include/hirsel_rt.h"

#include "xxh3.h"

static void digest(const byte *p, size_t n) {
    byte padded[10432] = {0}, expected[32];
    size_t end = (n + 72) & ~(size_t)63;
    memcpy(padded, p, n);
    padded[n] = 128;
    for (int i = 0; i < 8; i++) padded[end - 1 - i] = (n * 8) >> (8 * i);
    uint32_t h[] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                    0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    hirsel_core_sha256_blocks(h, padded, end / 64);
    for (int i = 0; i < 8; i++) h[i] = __builtin_bswap32(h[i]);
    uint64_t ctx[32];
    assert(nettle_sha256.context_size <= sizeof ctx && nettle_sha256.digest_size == sizeof expected);
    nettle_sha256.init(ctx);
    nettle_sha256.update(ctx, n, p);
    nettle_sha256.digest(ctx, sizeof expected, expected);
    assert(!memcmp(h, expected, sizeof expected));
}

int main(void) {
    byte data[10241];
    byte *p = data + 1;
    for (int i = 0; i < 10240; i++) p[i] = i % 251;
    // twox-hash 2.1.5, xxhash3_64 oneshot vectors.
    const struct { size_t n; word digest; } vectors[] = {
        {1, 0xc44bdff4074eecdb},
        {2, 0xd6645fc3051a9457},
        {3, 0x5f4299fc161c9cbb},
        {4, 0x60dab036a58211f2},
        {5, 0xb075753a84ca0fbe},
        {6, 0xa6584d1d9a6ae704},
        {7, 0x0cd2084a62406b69},
        {8, 0x3a1c2d7c85af88f8},
        {9, 0xe9612598145bb9dc},
        {10, 0xab69a08ef83d8f77},
        {11, 0x1cf396aa4de6198d},
        {12, 0x5ace6a511c10894b},
        {13, 0xb7a5d8a8309a2cb9},
        {14, 0x4cf45c944a9a2237},
        {15, 0x55ecedc2b87bb042},
        {16, 0x8355e3a6f61770db},
        {17, 0x9ef341a99de37328},
        {18, 0xf6912490d4c0eed5},
        {19, 0x60e726143cf50312},
        {31, 0x4f36db8e4df378fd},
        {32, 0x3523581fe96e4c05},
        {33, 0xe68c56ba88991e58},
        {126, 0x6c2a9eb7459cdc61},
        {127, 0x120b9787f8425f2f},
        {128, 0x85c6174c7ff4c46b},
        {129, 0xec7642b431ba3e5a},
        {130, 0x4d3224b100908a87},
        {131, 0xe57f7ea6741fe3a0},
        {238, 0x30449a0b4899dee9},
        {239, 0x972b14e3c46f214b},
        {240, 0x375a384d957fe865},
        {241, 0x02e8cd95421c6d02},
        {242, 0xddcb33c494051832},
        {243, 0x8835f9529193e3dc},
        {244, 0xbc17c91ec3cf8d7f},
        {1024, 0xe5d78bafa45b2aa5},
        {10240, 0xbcd63266df6e2244},
    };
    for (size_t i = 0; i < sizeof vectors / sizeof *vectors; i++) {
        assert(hash(p, vectors[i].n) == vectors[i].digest);
        digest(p, vectors[i].n);
    }
    for (int i = 0; i < 10240; i++) p[i] = (i * 197 + (i >> 5)) ^ 0xa5;
    for (size_t n = 0; n <= 10240; n++) assert(hash(p, n) == XXH3_64bits(p, n));
    for (size_t n = 0; n <= 129; n++) digest(p, n);
    const byte digits[] = "123456789";
    assert(hirsel_core_crc32(hirsel_core_crc32(0, digits, 4), digits + 4, 5) == 0xcbf43926);
    assert(hirsel_core_crc32c(0, digits, 9) == 0xe3069283);
    memset(data, 42, sizeof data);
    hirsel_core_zero_bytes(data, p, 10239);
    assert(data[0] == 42 && data[10240] == 42);
    for (int i = 0; i < 10239; i++) assert(!p[i]);
    assert(hirsel_core_compare_bytes(p, 9, p + 1, 9) == 0);
    assert(hirsel_core_compare_bytes(p, 9, data, 9) == -1);
    assert(hirsel_core_compare_bytes(p, 10, p, 9) == 1);
    puts("37 twox-hash, 10241 libxxhash, 167 SHA256, CRC32/C, wipe and compare passed");
}

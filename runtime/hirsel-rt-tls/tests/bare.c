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

static void sha256_init_state(uint32_t h[8]) {
    const uint32_t iv[8] = {0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                            0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19};
    memcpy(h, iv, sizeof iv);
}

static size_t sha256_pad(byte *dst, const byte *p, size_t n) {
    size_t end = (n + 72) & ~(size_t)63;
    memset(dst, 0, end);
    memcpy(dst, p, n);
    dst[n] = 128;
    for (int i = 0; i < 8; i++) dst[end - 1 - i] = (n * 8) >> (8 * i);
    return end;
}

static void digest(const byte *p, size_t n) {
    byte padded[10432], expected[32];
    size_t end = sha256_pad(padded, p, n);
    uint32_t h[8];
    sha256_init_state(h);
    hirsel_core_sha256_blocks(h, padded, end / 64);
    for (int i = 0; i < 8; i++) h[i] = __builtin_bswap32(h[i]);
    uint64_t ctx[32];
    assert(nettle_sha256.context_size <= sizeof ctx && nettle_sha256.digest_size == sizeof expected);
    nettle_sha256.init(ctx);
    nettle_sha256.update(ctx, n, p);
    nettle_sha256.digest(ctx, sizeof expected, expected);
    assert(!memcmp(h, expected, sizeof expected));
}

static void check_sha256_stream_and_unaligned(void) {
    byte raw[2048 + 16];
    byte padbuf[2200 + 16];
    for (size_t i = 0; i < sizeof raw; i++) raw[i] = (byte)((i * 131 + (i >> 3) + 17) ^ 0x5a);
    const size_t lengths[] = {0, 1, 7, 8, 55, 56, 63, 64, 65, 119, 120, 127, 128, 129, 257, 513, 1345};
    const size_t block_chunks[] = {1, 2, 3, 5, 1, 7, 2};
    const size_t nettle_chunks[] = {1, 3, 7, 17, 63, 64, 65, 129};
    for (size_t off = 0; off < 16; off++) {
        const byte *src = raw + off;
        for (size_t li = 0; li < sizeof lengths / sizeof *lengths; li++) {
            size_t n = lengths[li];
            byte *padded = padbuf + off;
            size_t end = sha256_pad(padded, src, n);
            size_t blocks = end / 64;
            uint32_t h_one[8], h_stream[8];
            sha256_init_state(h_one);
            hirsel_core_sha256_blocks(h_one, padded, blocks);
            sha256_init_state(h_stream);
            hirsel_core_sha256_blocks(h_stream, padded, 0);
            size_t done = 0, ci = 0;
            while (done < blocks) {
                size_t take = block_chunks[ci % (sizeof block_chunks / sizeof *block_chunks)];
                if (take > blocks - done) take = blocks - done;
                hirsel_core_sha256_blocks(h_stream, padded + done * 64, take);
                done += take;
                ci++;
            }
            assert(!memcmp(h_one, h_stream, sizeof h_one));
            for (int i = 0; i < 8; i++) h_stream[i] = __builtin_bswap32(h_stream[i]);
            uint64_t ctx[32];
            byte expected[32];
            nettle_sha256.init(ctx);
            size_t pos = 0, ni = 0;
            while (pos < n) {
                size_t take = nettle_chunks[ni % (sizeof nettle_chunks / sizeof *nettle_chunks)];
                if (take > n - pos) take = n - pos;
                nettle_sha256.update(ctx, take, src + pos);
                pos += take;
                ni++;
            }
            nettle_sha256.digest(ctx, sizeof expected, expected);
            assert(!memcmp(h_stream, expected, sizeof expected));
        }
        uint32_t c_one = hirsel_core_crc32(0, src, 513);
        uint32_t c_stream = 0;
        uint32_t cc_one = hirsel_core_crc32c(0, src, 513);
        uint32_t cc_stream = 0;
        size_t pos = 0, ni = 0;
        while (pos < 513) {
            size_t take = nettle_chunks[ni % (sizeof nettle_chunks / sizeof *nettle_chunks)];
            if (take > 513 - pos) take = 513 - pos;
            c_stream = hirsel_core_crc32(c_stream, src + pos, take);
            cc_stream = hirsel_core_crc32c(cc_stream, src + pos, take);
            pos += take;
            ni++;
        }
        assert(c_stream == c_one && cc_stream == cc_one);
    }
}

struct ht_connection {
    ht_result drain, step;
    ht_input input;
    ht_output output;
    int drains, steps;
};

static ht_result law_drain(ht_connection *c, ht_output out) {
    c->drains++;
    assert(out.p == c->output.p && out.n == c->output.n);
    return c->drain;
}

static ht_result law_step(ht_connection *c, ht_input in, ht_output out) {
    size_t held = c->drain.wire_produced;
    assert(held < c->output.n);
    assert(in.p == c->input.p && in.n == c->input.n);
    assert(out.p == c->output.p + held && out.n == c->output.n - held);
    c->steps++;
    return c->step;
}

static void check_overrun(ht_result r) {
    assert(r.status == HT_ERROR && !r.consumed && !r.wire_produced && !r.produced && !r.alert);
}

// Whatever sizes a provider reports, `hirsel_core_tls_advance` passes on only sizes within
// its caller's spans, and never offers the handshake a span outside them.
static void check_tls_counts(ht_input in, ht_output out) {
    const size_t sizes[] = {0, 1, 2, 63, 64, 65, 16384, SIZE_MAX / 2, SIZE_MAX - 64, SIZE_MAX - 63,
                            SIZE_MAX - 1, SIZE_MAX};
    const size_t count = sizeof sizes / sizeof *sizes;
    for (int status = HT_NEED_INPUT; status <= HT_ERROR; status++)
        for (size_t i = 0; i < count; i++)
            for (size_t j = 0; j < count; j++)
                for (size_t k = 0; k < count; k++) {
                    size_t held = sizes[i], wire = sizes[j], used = sizes[k];
                    ht_connection c = {
                        .input = in, .output = out,
                        .drain = {.status = status, .wire_produced = held, .alert = 7},
                        .step = {.status = HT_NEED_INPUT, .consumed = used, .wire_produced = wire, .alert = 9},
                    };
                    ht_result r = hirsel_core_tls_advance(&c, in, out, law_drain, law_step);
                    bool stepped = status == HT_READY && held < out.n;
                    bool broken = held > out.n || (stepped && (wire > out.n - held || used > in.n));
                    assert(c.drains == 1 && c.steps == stepped);
                    if (broken) {
                        check_overrun(r);
                    } else if (stepped) {
                        assert(r.status == HT_NEED_INPUT && r.consumed == used && r.alert == 9);
                        assert(r.wire_produced == held + wire);
                    } else {
                        assert(r.status == (status == HT_READY ? HT_NEED_OUTPUT : (ht_status)status));
                        assert(!r.consumed && r.wire_produced == held);
                        assert(r.alert == (status == HT_READY ? 0u : 7u));
                    }
                }
}

static void check_tls_spans(void) {
    byte src[2], dst[64];
    ht_input in = {src, sizeof src};
    ht_output out = {dst, sizeof dst};
    check_tls_counts(in, out);
    check_tls_counts((ht_input){0}, (ht_output){dst, 1});
    check_tls_counts(in, (ht_output){0});

    ht_connection c = {.input = in, .output = out, .drain.status = HT_READY};
    check_overrun(hirsel_core_tls_advance(&c, (ht_input){src, SIZE_MAX}, out, law_drain, law_step));
    check_overrun(hirsel_core_tls_advance(&c, in, (ht_output){dst, SIZE_MAX}, law_drain, law_step));
    check_overrun(hirsel_core_tls_advance(&c, (ht_input){NULL, 1}, out, law_drain, law_step));
    check_overrun(hirsel_core_tls_advance(&c, in, (ht_output){NULL, 1}, law_drain, law_step));
    assert(!c.drains && !c.steps);

    c.drain = (ht_result){.status = HT_NEED_OUTPUT, .consumed = 1};
    check_overrun(hirsel_core_tls_advance(&c, in, out, law_drain, law_step));
    c.drain = (ht_result){.status = HT_READY, .produced = 1};
    check_overrun(hirsel_core_tls_advance(&c, in, out, law_drain, law_step));
    assert(c.drains == 2 && !c.steps);
    c.drain = (ht_result){.status = HT_READY, .wire_produced = 1};
    c.step = (ht_result){.status = HT_READY, .produced = 1};
    check_overrun(hirsel_core_tls_advance(&c, in, out, law_drain, law_step));
    assert(c.drains == 3 && c.steps == 1);
}

static void check_byte_spans(void) {
    byte a[67], b[67];
    for (size_t n = 0; n <= 65; n++) {
        memset(a, 0x80, sizeof a);
        memset(b, 0x80, sizeof b);
        assert(hirsel_core_compare_bytes(a + 1, n, b + 1, n) == 0);
        assert(hirsel_core_compare_bytes(a + 1, n, b + 1, n + 1) == -1);
        assert(hirsel_core_compare_bytes(a + 1, n + 1, b + 1, n) == 1);
        for (size_t i = 0; i < n; i++) {
            b[1 + i] = 0x7f;
            assert(hirsel_core_compare_bytes(a + 1, n, b + 1, n) == 1);
            assert(hirsel_core_compare_bytes(b + 1, n, a + 1, n) == -1);
            b[1 + i] = 0x80;
        }
        hirsel_core_zero_bytes(a, a + 1, n);
        assert(a[0] == 0x80 && a[n + 1] == 0x80);
        for (size_t i = 0; i < n; i++) assert(!a[1 + i]);
    }
}

int main(void) {
    check_tls_spans();
    check_byte_spans();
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
    check_sha256_stream_and_unaligned();
    const byte digits[] = "123456789";
    assert(hirsel_core_crc32(hirsel_core_crc32(0, digits, 4), digits + 4, 5) == 0xcbf43926);
    assert(hirsel_core_crc32c(0, digits, 9) == 0xe3069283);
    memset(data, 42, sizeof data);
    hirsel_core_zero_bytes(data, p, 10239);
    assert(data[0] == 42 && data[10240] == 42);
    for (int i = 0; i < 10239; i++) assert(!p[i]);
    puts("TLS spans, 37 twox-hash, 10241 libxxhash, 167 SHA256, CRC32/C, wipe and compare passed");
}

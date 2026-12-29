#include <errno.h>
#include <inttypes.h>
#include <sodium.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

enum { HEAD = 108, TEXT_LEN = 1048576, TAG = 16, LONGEST = 20480 };

static unsigned char stream[HEAD + TEXT_LEN];
static const unsigned char *key = stream, *iv = stream + 32, *aad = stream + 44,
                           *text = stream + HEAD;

static void require(int ok, const char *what)
{
    if (!ok) {
        fprintf(stderr, "failed: %s\n", what);
        exit(1);
    }
}

static uint64_t draw(uint64_t *state)
{
    uint64_t z = *state += 0x9e3779b97f4a7c15;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9;
    z = (z ^ (z >> 27)) * 0x94d049bb133111eb;
    return z ^ (z >> 31);
}

static uint64_t word(const unsigned char *p)
{
    uint64_t w;
    memcpy(&w, p, sizeof w);
    return w;
}

static void packet_nonce(unsigned char nonce[12], uint64_t i)
{
    uint64_t base = word(iv + 4) ^ __builtin_bswap64(i);
    memcpy(nonce, iv, 4);
    memcpy(nonce + 4, &base, 8);
}

static uint64_t mix(uint64_t guard, const unsigned char *p)
{
    return guard * 31 + word(p);
}

static uint64_t seal(size_t size, size_t packets, size_t rounds, size_t ad, unsigned char *out)
{
    uint64_t guard = 0;
    for (size_t r = 0; r < rounds; r++)
        for (size_t i = 0; i < packets; i++) {
            unsigned char nonce[12], *to = out + i * (size + TAG);
            unsigned long long n;
            packet_nonce(nonce, i);
            require(crypto_aead_chacha20poly1305_ietf_encrypt(to, &n, text + i * size, size, aad,
                                                             ad, NULL, nonce, key) == 0, "seal");
            guard = mix(guard, to + n - 8);
        }
    return guard;
}

static uint64_t open_all(size_t size, size_t packets, size_t rounds, size_t ad,
                         const unsigned char *wire, unsigned char *out)
{
    uint64_t guard = 0;
    for (size_t r = 0; r < rounds; r++)
        for (size_t i = 0; i < packets; i++) {
            unsigned char nonce[12], *to = out + i * size;
            unsigned long long n;
            packet_nonce(nonce, i);
            require(crypto_aead_chacha20poly1305_ietf_decrypt(to, &n, NULL,
                                                             wire + i * (size + TAG), size + TAG,
                                                             aad, ad, nonce, key) == 0, "open");
            guard = n < 8 ? guard + 1 : mix(guard, to + n - 8);
        }
    return guard;
}

static uint64_t mac(size_t size, size_t packets, size_t rounds, unsigned char *out)
{
    uint64_t guard = 0;
    for (size_t r = 0; r < rounds; r++)
        for (size_t i = 0; i < packets; i++) {
            require(crypto_onetimeauth_poly1305(out + i * TAG, text + i * size, size, key) == 0,
                    "mac");
            guard = mix(guard, out + i * TAG + 8);
        }
    return guard;
}

static uint64_t now(void)
{
    struct timespec t;
    require(clock_gettime(CLOCK_MONOTONIC, &t) == 0, "clock");
    return (uint64_t)t.tv_sec * 1000000000 + t.tv_nsec;
}

static void toggle(const char *ctl, const char *ack, const char *message)
{
    if (!ctl)
        return;
    FILE *f = fopen(ctl, "w");
    require(f && fputs(message, f) >= 0 && fclose(f) == 0, ctl);
    char response[5];
    f = fopen(ack, "r");
    require(f && fread(response, 1, sizeof response, f) == sizeof response &&
            !memcmp(response, "ack\n", sizeof response) && fclose(f) == 0, ack);
}

static int refuses(unsigned char *back, const unsigned char *packet, size_t n, const unsigned char *ad,
                   size_t ad_len, const unsigned char *nonce, const unsigned char *k)
{
    unsigned long long m = 1;
    memset(back, 0xa5, LONGEST);
    if (crypto_aead_chacha20poly1305_ietf_decrypt(back, &m, NULL, packet, n, ad, ad_len, nonce, k) == 0 || m != 0)
        return 0;
    for (size_t i = 0; n >= TAG && i < n - TAG; i++)
        if (back[i] != 0)
            return 0;
    return 1;
}

static void check(uint64_t state, uint64_t count)
{
    static unsigned char wire[LONGEST + TAG], back[LONGEST], bad[LONGEST + TAG];
    crypto_hash_sha256_state hash;
    crypto_hash_sha256_init(&hash);
    uint64_t total = 0, refusals = 0;
    for (uint64_t i = 0; i < count; i++) {
        unsigned char k[32], nonce[16], ad[80];
        for (int j = 0; j < 4; j++) {
            uint64_t w = draw(&state);
            memcpy(k + 8 * j, &w, 8);
        }
        for (int j = 0; j < 2; j++) {
            uint64_t w = draw(&state);
            memcpy(nonce + 8 * j, &w, 8);
        }
        uint64_t shape = draw(&state);
        size_t n = i <= 1100 ? i : (shape >> 32) % (shape % 64 == 0 ? LONGEST + 1 : 4097);
        size_t ad_len = (shape >> 20) % 81;
        memcpy(ad, text + (shape >> 8) % 4096, ad_len);
        const unsigned char *plain = text + draw(&state) % (TEXT_LEN - LONGEST);
        uint64_t harm = draw(&state), spot = harm >> 8;
        unsigned char bit = 1u << (harm % 8);
        unsigned long long m;
        require(crypto_aead_chacha20poly1305_ietf_encrypt(wire, &m, plain, n, ad, ad_len, NULL,
                                                         nonce, k) == 0 && m == n + TAG, "seal");
        require(crypto_aead_chacha20poly1305_ietf_decrypt(back, &m, NULL, wire, n + TAG, ad, ad_len,
                                                         nonce, k) == 0 && m == n &&
                !memcmp(back, plain, n), "open");
        crypto_hash_sha256_update(&hash, nonce, 12);
        crypto_hash_sha256_update(&hash, wire, n + TAG);
        total += n;
        memcpy(bad, wire, n + TAG);
        bad[n + spot % TAG] ^= bit;
        int held = refuses(back, bad, n + TAG, ad, ad_len, nonce, k);
        bad[n + spot % TAG] ^= bit;
        if (n) {
            bad[spot % n] ^= bit;
            held &= refuses(back, bad, n + TAG, ad, ad_len, nonce, k);
        }
        if (ad_len) {
            ad[spot % ad_len] ^= bit;
            held &= refuses(back, wire, n + TAG, ad, ad_len, nonce, k);
            ad[spot % ad_len] ^= bit;
        }
        held &= refuses(back, wire, spot % TAG, ad, ad_len, nonce, k);
        require(held, "refusal of a damaged packet");
        refusals++;
    }
    unsigned char sum[32];
    char hex[65];
    crypto_hash_sha256_final(&hash, sum);
    printf("packets=%" PRIu64 " bytes=%" PRIu64 " refused=%" PRIu64 " sha256=%s\n", count, total,
           refusals, sodium_bin2hex(hex, sizeof hex, sum, sizeof sum));
}

int main(int argc, char **argv)
{
    require(sodium_init() >= 0, "sodium_init");
    if (argc == 2 && !strcmp(argv[1], "features")) {
        printf("libsodium %s ssse3=%d avx2=%d avx512f=%d\n", sodium_version_string(),
               sodium_runtime_has_ssse3(), sodium_runtime_has_avx2(),
               sodium_runtime_has_avx512f());
        return 0;
    }
    require(argc >= 5, "check SETUP SEED COUNT or run SETUP OP SIZE ROUNDS [CTL ACK]");
    require(chdir(argv[2]) == 0, "setup directory");
    FILE *f = fopen("stream.bin", "rb");
    require(f && fread(stream, 1, sizeof stream, f) == sizeof stream && fgetc(f) == EOF &&
            fclose(f) == 0, "stream.bin");
    if (!strcmp(argv[1], "check")) {
        check(strtoull(argv[3], NULL, 10), strtoull(argv[4], NULL, 10));
        return 0;
    }
    require((argc == 6 || argc == 8) && !strcmp(argv[1], "run"), "arguments");
    const char *op = argv[3], *ctl = argc == 8 ? argv[6] : NULL, *ack = argc == 8 ? argv[7] : NULL;
    if (ctl && access(ctl, F_OK) != 0 && errno == ENOENT)
        ctl = NULL;
    size_t size = strtoull(argv[4], NULL, 10), rounds = strtoull(argv[5], NULL, 10);
    require(size <= TEXT_LEN && rounds > 0, "size or rounds");
    size_t packets = size == 0 || TEXT_LEN / size > 64 ? 64 : TEXT_LEN / size;
    size_t ad = size == 16384 ? 5 : size == TEXT_LEN ? 12 : 13;
    size_t room = packets * (size + TAG), used = room;
    unsigned char *wire = malloc(room), *out = malloc(room);
    require(wire && out, "allocate");
    seal(size, packets, 1, ad, wire);
    memset(out, 0xa5, room);
    __asm__ volatile("" : : "r"(out), "r"(wire) : "memory");
    uint64_t guard = 0;
    toggle(ctl, ack, "enable\n");
    uint64_t start = now();
    if (!strcmp(op, "seal")) {
        guard = seal(size, packets, rounds, ad, out);
    } else if (!strcmp(op, "open")) {
        guard = open_all(size, packets, rounds, ad, wire, out);
        used = packets * size;
    } else if (!strcmp(op, "mac")) {
        guard = mac(size, packets, rounds, out);
        used = packets * TAG;
    } else {
        require(0, "unknown operation");
    }
    uint64_t ns = now() - start;
    toggle(ctl, ack, "disable\n");
    unsigned char sum[32];
    char hex[65];
    crypto_hash_sha256(sum, out, used);
    printf("{\"packets\":%zu,\"bytes\":%zu,\"digest\":\"%s\",\"guard\":\"%" PRIu64
           "\",\"kernel_ns\":%" PRIu64 "}\n", packets * rounds, packets * rounds * size,
           sodium_bin2hex(hex, sizeof hex, sum, sizeof sum), guard, ns);
    free(wire);
    free(out);
    return 0;
}

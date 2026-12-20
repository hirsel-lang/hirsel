#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_provide_random(Word, Word, Word);
extern Outcome hirsel_core_provide_random_tape(Word, Buffer *, Word);
extern Outcome hirsel_core_provide_dir(Word, Word, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Buffer *, uint8_t, Word);
extern Outcome hirsel_core_secret_sign_key(Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_tls_server_verify(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_seal(Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Word hirsel_core_p256_verify(const void *, const void *, Word, const void *);
extern Word hirsel_core_ed_verify(const void *, const void *, Word, const void *);

#define TEXT(s) {(unsigned char *)(s), sizeof(s) - 1, 0}
static Buffer p256 = TEXT("sign(p256)"), tls = TEXT("tls_serve sign(p256)");
static Buffer ed = TEXT("sign(ed25519)"), sample = TEXT("sample");

static Word ok(Outcome r) {
    assert(!r.error && !r.status);
    return r.value;
}

static void hex(unsigned char *dst, const char *src) {
    while (*src) {
        assert(sscanf(src, "%2hhx", dst++) == 1);
        src += 2;
    }
}

static void vector(Word ctx, Word alg, Buffer *uses, Buffer *msg, const char *seed,
                   const char *public_hex, const char *signature_hex) {
    unsigned char entropy[96] = {0}, point[66] = {42}, sig[65] = {99}, expected[65];
    Word n = alg ? 65 : 32;
    Word skip = alg ? 64 : 0;
    // P-256 rejects 0 and n, then takes the published scalar.
    if (alg) hex(entropy + 32, "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551");
    hex(entropy + skip, seed);
    Buffer input = {entropy, skip + 32, 0}, pub = {point, 1, n}, out = {sig, 1, 65};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &input, 0));
    Outcome short_key = hirsel_core_secret_sign_key(ctx, alg, rng, uses, &pub, 0);
    assert(short_key.error == 4 && short_key.value == n && short_key.written == n - 1 && pub.len == 1);
    pub.cap++;
    Word key = ok(hirsel_core_secret_sign_key(ctx, alg, rng, uses, &pub, 0));
    hex(expected, public_hex);
    assert(key && pub.len == n + 1 && point[0] == 42 && !memcmp(point + 1, expected, n));
    assert(ok(hirsel_core_secret_sign(ctx, key, alg, rng, msg, &out, 0)) == 64);
    hex(expected, signature_hex);
    assert(out.len == 65 && sig[0] == 99 && !memcmp(sig + 1, expected, 64));
    Word (*verify)(const void *, const void *, Word, const void *) =
        alg ? hirsel_core_p256_verify : hirsel_core_ed_verify;
    assert(verify(point + 1, msg->data, msg->len, sig + 1) == 1);
    sig[1] ^= 1;
    assert(!verify(point + 1, msg->data, msg->len, sig + 1));
    out.len = 1;
    assert(hirsel_core_secret_sign(ctx, key, alg ^ 1, rng, msg, &out, 0).error == 1);
    assert(hirsel_core_secret_sign(ctx, key, alg, 4, msg, &out, 0).error == 1);
    assert(hirsel_core_secret_sign_tls_server_verify(ctx, key, alg, rng, msg, &out, 0).error == 1);
    assert(out.len == 1);
    hirsel_core_secret_drop(ctx, key);
}

static void generated(Word ctx, Word rng, Word alg) {
    unsigned char pk[65], sig[64], again[64], content[130] = {0};
    Buffer pub = {pk, 0, 65}, out = {sig, 0, 64}, second = {again, 0, 64};
    Buffer reversed = TEXT("sign(p256) tls_serve");
    Buffer *uses = alg ? (rng == 4 ? &reversed : &tls) : &ed;
    Word key = ok(hirsel_core_secret_sign_key(ctx, alg, rng, uses, &pub, 0));
    assert(key && pub.len == (alg ? 65 : 32));
    assert(ok(hirsel_core_secret_sign(ctx, key, alg, rng, &sample, &out, 0)) == 64);
    assert(ok(hirsel_core_secret_sign(ctx, key, alg, rng, &sample, &second, 0)) == 64);
    assert(out.len == 64 && second.len == 64);
    if (alg) {
        assert(pk[0] == 4 && hirsel_core_p256_verify(pk, sample.data, sample.len, sig));
        assert(hirsel_core_p256_verify(pk, sample.data, sample.len, again));
        assert(!hirsel_core_p256_verify(pk, "rample", 6, sig));
        assert((memcmp(sig, again, 64) != 0) == (rng == 4));
        out.len = 0;
        if (rng == 4) {
            Word provided = ok(hirsel_core_provide_random(ctx, 7, 0));
            assert(hirsel_core_secret_sign(ctx, key, alg, provided, &sample, &out, 0).error == 1);
            assert(out.len == 0);
        }
        memset(content, 32, 64);
        memcpy(content + 64, "TLS 1.3, server CertificateVerify", 33);
        Buffer hash = {content + 98, 32, 0};
        Buffer serve = TEXT("tls_serve");
        Word confined = ok(hirsel_core_secret_narrow(ctx, key, &serve, 0));
        Word generic = ok(hirsel_core_secret_narrow(ctx, key, &p256, 0));
        assert(hirsel_core_secret_sign(ctx, confined, alg, rng, &sample, &out, 0).error == 1);
        assert(hirsel_core_secret_sign_tls_server_verify(ctx, generic, alg, rng, &hash, &out, 0).error == 1);
        assert(hirsel_core_secret_sign_tls_server_verify(ctx, confined, alg, rng, &sample, &out, 0).error == 2);
        assert(out.len == 0);
        assert(ok(hirsel_core_secret_sign_tls_server_verify(ctx, confined, alg, rng, &hash, &out, 0)) == 64);
        hirsel_core_secret_drop(ctx, confined);
        hirsel_core_secret_drop(ctx, generic);
        assert(hirsel_core_p256_verify(pk, content, sizeof content, sig));
        pk[1] ^= 1;
        assert(!hirsel_core_p256_verify(pk, content, sizeof content, sig));
        pk[1] ^= 1;
        memset(sig + 32, 0, 32);
        assert(!hirsel_core_p256_verify(pk, content, sizeof content, sig));
    } else {
        assert(!memcmp(sig, again, 64) && hirsel_core_ed_verify(pk, sample.data, sample.len, sig));
    }
    hirsel_core_secret_drop(ctx, key);
}

static uint8_t provided(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    unsigned char pk[65], bytes[32], reference[32], invalid[138] = {0};
    Buffer pub = {pk, 0, 65}, empty = TEXT(""), a = {bytes, 0, 32}, b = {reference, 0, 32};
    assert(hirsel_core_secret_sign_key(ctx, 1, 4, &p256, &pub, 0).error == 1);
    Word dir = ok(hirsel_core_provide_dir(ctx, 64, 0));
    assert(hirsel_core_secret_sign_key(ctx, 1, dir, &p256, &pub, 0).error == 1);
    Word rng = ok(hirsel_core_provide_random(ctx, 6455, 0));
    Word control = ok(hirsel_core_provide_random(ctx, 6455, 0));
    assert(hirsel_core_secret_sign_key(ctx, 1, rng, &ed, &pub, 0).error == 2 && !pub.len);
    Buffer bad = {invalid, sizeof invalid, 0};
    Word sealed = ok(hirsel_core_secret_seal(ctx, &bad, &p256, 0));
    assert(hirsel_core_secret_sign(ctx, sealed, 1, rng, &sample, &pub, 0).error == 2 && !pub.len);
    hirsel_core_secret_drop(ctx, sealed);
    generated(ctx, rng, 1);
    generated(ctx, rng, 0);
    ok(hirsel_core_host_io(ctx, 18, rng, &a, 0, 0));
    for (int i = 0; i < 3; i++) ok(hirsel_core_host_io(ctx, 18, control, &b, 0, 0));
    assert(!memcmp(bytes, reference, 32));
    // RFC 6979 A.2.5, SHA-256, and RFC 8032 section 7.1, test 1.
    vector(ctx, 1, &p256, &sample,
           "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721",
           "0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6"
           "7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299",
           "efd48b2aacb6a8fd1140dd9cd45e81d69d2c877b56aaf991c34d0ea84eaf3716"
           "f7cb1c942d657c41d436c7a1b6e29f65f3e900dbb9aff4064dc4ab2f843acda8");
    vector(ctx, 0, &ed, &empty,
           "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
           "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
           "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155"
           "5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b");
    return 0;
}

static uint8_t live(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    generated(ctx, 4, 1);
    return 0;
}

int main(void) {
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, provided));
    Word params[] = {3, 0};
    input[5] = 8;
    input[7] = (Word)params;
    input[8] = 1;
    assert(!hirsel_core_os_run(input, 0, live));
    puts("P-256 and Ed25519 live/provided signing, RFC vectors, TLS and refusals passed");
}

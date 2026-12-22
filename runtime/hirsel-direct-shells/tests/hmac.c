#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef uintptr_t Word;
typedef uint8_t (*Entry)(Word, Word, Word);
typedef struct { Word value, error, written; uint8_t status, kind; } Outcome;
typedef struct { unsigned char *data; Word len, cap; } Buffer;
typedef struct { Word ptr, requested, available; } Allocation;
extern uint8_t hirsel_core_os_run(Word *, Word, Entry);
extern Outcome hirsel_core_secret_seal(Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern void hirsel_core_secret_drop(Word, Word);
extern Outcome hirsel_core_secret_derive_hmac_sha256(Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_jws_hmac_sign(Word, Word, Buffer *, unsigned char *, Word, Word);
extern Outcome hirsel_core_secret_jws_hmac_verify(Word, Word, Buffer *, Buffer *, Word, Word);
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, Word *, uint8_t, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, unsigned char *, Word);
extern Outcome hirsel_core_secret_hmac_sha512(Word, Word, Buffer *, unsigned char *, Word);
extern Outcome hirsel_core_secret_verify_hmac_sha512(Word, Word, Buffer *, Buffer *, Word);
extern Word *hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word *);

#define TEXT(s) {(unsigned char *)(s), sizeof(s) - 1, 0}
static Buffer mac = TEXT("mac"), verify = TEXT("verify"), kdf = TEXT("kdf");
static Buffer msg = TEXT("header.payload"), empty = {0};

static Word ok(Outcome r) {
    assert(!r.error && !r.status && !r.written);
    return r.value;
}

static void refused(Outcome r, Word error) {
    assert(r.error == error && !r.status && !r.value && !r.written);
}

static Word seal(Word ctx, Word n, Buffer *uses) {
    unsigned char bytes[64];
    for (Word i = 0; i < n; ++i) bytes[i] = i;
    Buffer input = {bytes, n, 0};
    Word id = ok(hirsel_core_secret_seal(ctx, &input, uses, 0));
    assert(id);
    return id;
}

static void narrow(Word ctx) {
    Buffer both = TEXT("mac kdf"), mixed = TEXT("digest verify"), bad = TEXT("mac verify");
    unsigned char out[64];
    Buffer tag = {out, 32, 0};
    Word key = seal(ctx, 32, &both);
    ok(hirsel_core_secret_jws_hmac_sign(ctx, key, &msg, out, 0, 0));
    Word limited = ok(hirsel_core_secret_narrow(ctx, key, &verify, 0));
    Word partial = ok(hirsel_core_secret_narrow(ctx, key, &mixed, 0));
    Word again = ok(hirsel_core_secret_narrow(ctx, limited, &both, 0));
    refused(hirsel_core_secret_narrow(ctx, key, &bad, 0), 1);
    hirsel_core_secret_drop(ctx, key);
    Word views[] = {limited, partial, again};
    for (Word i = 0; i < sizeof views / sizeof *views; ++i) {
        Word id = views[i];
        assert(ok(hirsel_core_secret_jws_hmac_verify(ctx, id, &msg, &tag, 0, 0)) == 1);
        refused(hirsel_core_secret_jws_hmac_sign(ctx, id, &msg, out, 0, 0), 1);
        refused(hirsel_core_secret_derive_hmac_sha256(ctx, id, &empty, &msg, &mac, 0), 1);
        refused(hirsel_core_secret_narrow(ctx, id, &kdf, 0), 1);
        refused(hirsel_core_secret_narrow(ctx, id, &(Buffer)TEXT("digest"), 0), 1);
        hirsel_core_secret_drop(ctx, id);
    }

    Buffer bound = TEXT("tls_send(*.a.test,x.b.test) mac aead(aes256-gcm) redact(32)");
    Buffer wanted = TEXT("tls_send(x.a.test,*.b.test) open(aes256-gcm) redact(64)");
    key = seal(ctx, 32, &bound);
    limited = ok(hirsel_core_secret_narrow(ctx, key, &wanted, 0));
    Buffer kept[] = {TEXT("tls_send(X.A.TEST.)"), TEXT("tls_send(x.b.test)"), TEXT("open(aes256-gcm)")};
    Buffer denied[] = {TEXT("tls_send(y.a.test)"), TEXT("tls_send(y.b.test)"),
                       TEXT("open(aes128-gcm)"), TEXT("redact(32)"), TEXT("redact(64)"), TEXT("verify")};
    for (Word i = 0; i < sizeof kept / sizeof *kept; ++i)
        hirsel_core_secret_drop(ctx, ok(hirsel_core_secret_narrow(ctx, limited, kept + i, 0)));
    for (Word i = 0; i < sizeof denied / sizeof *denied; ++i)
        refused(hirsel_core_secret_narrow(ctx, limited, denied + i, 0), 1);
    hirsel_core_secret_drop(ctx, limited);
    hirsel_core_secret_drop(ctx, key);
}

static void signed_tag(Word ctx, Word id, Word alg, unsigned char *out, const char *hex) {
    unsigned char expected[64] = {0};
    assert(strlen(hex) == 2 * (32 + 16 * alg));
    for (Word i = 0; hex[2*i]; ++i) assert(sscanf(hex + 2*i, "%2hhx", expected + i) == 1);
    memset(out, 0xaa, 64);
    assert(!ok(hirsel_core_secret_jws_hmac_sign(ctx, id, &msg, out, alg, 0)));
    assert(!memcmp(out, expected, 64));
}

static void jws(Word ctx, Word alg, const char *hex) {
    Word size = 32 + 16 * alg;
    Word id = seal(ctx, size, &mac);
    Word limited = ok(hirsel_core_secret_narrow(ctx, id, &verify, 0));
    unsigned char out[64], untouched[64];
    Buffer tag = {out, size, 0};
    signed_tag(ctx, id, alg, out, hex);
    assert(ok(hirsel_core_secret_jws_hmac_verify(ctx, id, &msg, &tag, alg, 0)) == 1);
    assert(ok(hirsel_core_secret_jws_hmac_verify(ctx, limited, &msg, &tag, alg, 0)) == 1);
    out[size - 1] ^= 1;
    assert(!ok(hirsel_core_secret_jws_hmac_verify(ctx, limited, &msg, &tag, alg, 0)));
    out[size - 1] ^= 1;
    tag.len--;
    assert(!ok(hirsel_core_secret_jws_hmac_verify(ctx, id, &msg, &tag, alg, 0)));
    tag.len++;
    memset(untouched, 0x55, sizeof untouched);
    refused(hirsel_core_secret_jws_hmac_sign(ctx, limited, &msg, untouched, alg, 0), 1);
    refused(hirsel_core_secret_jws_hmac_sign(ctx, limited, &msg, untouched, 3, 0), 1);
    Word small = seal(ctx, size - 1, &mac);
    refused(hirsel_core_secret_jws_hmac_sign(ctx, small, &msg, untouched, alg, 0), 2);
    refused(hirsel_core_secret_jws_hmac_verify(ctx, small, &msg, &tag, alg, 0), 2);
    for (Word i = 0; i < 64; ++i) assert(untouched[i] == 0x55);
    hirsel_core_secret_drop(ctx, small);
    hirsel_core_secret_drop(ctx, limited);
    hirsel_core_secret_drop(ctx, id);
}

// RFC 4231 sections 4.2 and 4.7: one key below and one above the JWS minimum.
static void sha512(Word ctx, int byte, Word n, Buffer data, const char *hex) {
    unsigned char bytes[131], expected[64], out[64], slot[64];
    memset(bytes, byte, n);
    Word id = ok(hirsel_core_secret_seal(ctx, &(Buffer){bytes, n, 0}, &mac, 0));
    Word limited = ok(hirsel_core_secret_narrow(ctx, id, &verify, 0));
    for (Word i = 0; i < 64; ++i) assert(sscanf(hex + 2*i, "%2hhx", expected + i) == 1);
    ok(hirsel_core_secret_hmac_sha512(ctx, id, &data, out, 0));
    ok(hirsel_core_secret_jws_hmac_sign(ctx, id, &data, slot, 6, 0));
    assert(!memcmp(out, expected, 64) && !memcmp(slot, expected, 64));
    Buffer tag = {out, 64, 0};
    for (Word good = 2; good--;) {
        assert(ok(hirsel_core_secret_verify_hmac_sha512(ctx, limited, &data, &tag, 0)) == good);
        assert(ok(hirsel_core_secret_jws_hmac_verify(ctx, limited, &data, &tag, 6, 0)) == good);
        out[63] ^= 1;
    }
    memset(slot, 0x55, 64);
    refused(hirsel_core_secret_hmac_sha512(ctx, limited, &data, slot, 0), 1);
    refused(hirsel_core_secret_jws_hmac_sign(ctx, limited, &data, slot, 6, 0), 1);
    for (Word i = 0; i < 64; ++i) assert(slot[i] == 0x55);
    hirsel_core_secret_drop(ctx, limited);
    hirsel_core_secret_drop(ctx, id);
}

static void derive(Word ctx, Word parent, Word n, const char *hex) {
    unsigned char bytes[199], out[64];
    for (Word i = 0; i < n; ++i) bytes[i] = i;
    Buffer prefix = {bytes, n, 0}, date = TEXT("date"), region = TEXT("region");
    Buffer combined = TEXT("verify kdf");
    Word first = ok(hirsel_core_secret_derive_hmac_sha256(ctx, parent, &prefix, &date, &combined, 0));
    refused(hirsel_core_secret_jws_hmac_sign(ctx, first, &msg, out, 0, 0), 1);
    Word next = ok(hirsel_core_secret_derive_hmac_sha256(ctx, first, &empty, &region, &mac, 0));
    hirsel_core_secret_drop(ctx, first);
    refused(hirsel_core_secret_derive_hmac_sha256(ctx, next, &empty, &region, &mac, 0), 1);
    signed_tag(ctx, next, 0, out, hex);
    hirsel_core_secret_drop(ctx, next);
}

// RFC 2202 section 3, cases 1 and 6.
static void sha1(Word ctx, int byte, Word n, Buffer data, const char *hex) {
    unsigned char bytes[80], expected[20], out[24];
    memset(bytes, byte, n);
    memset(out, 0x55, sizeof out);
    Word id = ok(hirsel_core_secret_seal(ctx, &(Buffer){bytes, n, 0}, &mac, 0));
    Word limited = ok(hirsel_core_secret_narrow(ctx, id, &verify, 0));
    for (Word i = 0; i < 20; ++i) assert(sscanf(hex + 2*i, "%2hhx", expected + i) == 1);
    Buffer tag = {out, 20, 0};
    Word sign[] = {(Word)&data, (Word)out}, check[] = {(Word)&data, (Word)&tag};
    refused(hirsel_core_host_io(ctx, 236, limited, sign, 1, 0), 1);
    assert(out[0] == 0x55);
    ok(hirsel_core_host_io(ctx, 236, id, sign, 1, 0));
    assert(!memcmp(out, expected, 20) && out[20] == 0x55);
    assert(ok(hirsel_core_host_io(ctx, 236, limited, check, 2, 0)) == 1);
    tag.len = 19;
    assert(!ok(hirsel_core_host_io(ctx, 236, limited, check, 2, 0)));
    tag.len = 20;
    out[0] ^= 1;
    assert(!ok(hirsel_core_host_io(ctx, 236, limited, check, 2, 0)));
    hirsel_core_secret_drop(ctx, limited);
    hirsel_core_secret_drop(ctx, id);
}

static Outcome digest(Word ctx, Word id, Word alg, Word encoded, Buffer *prefix, Buffer *suffix, Buffer *uses) {
    Word args[] = {alg, encoded, (Word)prefix, (Word)suffix, (Word)uses};
    return hirsel_core_host_io(ctx, 236, id, args, 3, 0);
}

// Each expected tag is Python hmac over hashlib and base64 of the same input.
static void digests(Word ctx) {
    unsigned char bytes[70], out[32], expected[32];
    for (Word i = 0; i < sizeof bytes; ++i) bytes[i] = i;
    Buffer both = TEXT("digest mac"), pre = TEXT("pre:"), post = TEXT(":post"), crossing = {bytes, 70, 0};
    Word id = seal(ctx, 32, &both), other = seal(ctx, 32, &mac);
    const struct { Word alg, encoded; Buffer *prefix, *suffix; const char *hex; } cases[] = {
        {0, 0, &pre, &post, "361975e5128aea7ec7f1eaf1707c50ec87de9844b66993460de099a0cf55e76f"},
        {0, 0, &empty, &empty, "fd725633c5cbe12ec6ba0a87e730597458ea291ed0096b1cd280cca440c50396"},
        {0, 1, &crossing, &empty, "9a1349df6fdfacb948e2686b2a15b3df275598005b13dd32f8fb607c50d2fb44"},
        {1, 0, &pre, &post, "9fdc77a2edb7d34fa716b25a9ed2936d80a587d4f20903ee821d4fc315632831"},
        {1, 1, &pre, &post, "6370dcca1ac24c132a56d6c64a563ad5df0db76715b9d30c9da90c88750105c6"},
        {1, 1, &empty, &empty, "bccf782652cd59d6f48dd8bc0bb2cad3137cfca33447602f6d27ada4be39881a"},
    };
    for (Word i = 0; i < sizeof cases / sizeof *cases; ++i) {
        Word charge = cases[i].alg ? 64 : 48;
        assert(hirsel_core_limit_enter(ctx, charge - 1).ptr);
        Outcome full = digest(ctx, id, cases[i].alg, cases[i].encoded, cases[i].prefix, cases[i].suffix, &mac);
        assert(!full.status && full.error == 2 && full.value == charge && full.written == charge - 1);
        hirsel_core_limit_exit(ctx);
        assert(hirsel_core_limit_enter(ctx, charge).ptr);
        for (int twice = 0; twice < 2; ++twice) {
            Word child = ok(digest(ctx, id, cases[i].alg, cases[i].encoded, cases[i].prefix, cases[i].suffix, &mac));
            ok(hirsel_core_secret_hmac_sha256(ctx, child, &msg, out, 0));
            for (Word j = 0; j < 32; ++j) assert(sscanf(cases[i].hex + 2*j, "%2hhx", expected + j) == 1);
            assert(!memcmp(out, expected, 32));
            hirsel_core_secret_drop(ctx, child);
        }
        hirsel_core_limit_exit(ctx);
    }
    // SHA-256 of a long key is the key HMAC-SHA256 would use for it.
    refused(digest(ctx, id, 1, 0, &empty, &empty, &mac), 1);
    refused(digest(ctx, id, 2, 0, &pre, &post, &mac), 1);
    refused(digest(ctx, id, 0, 2, &pre, &post, &mac), 1);
    refused(digest(ctx, id, 0, 0, &pre, &post, &kdf), 1);
    refused(digest(ctx, id, 0, 0, &pre, &post, &(Buffer)TEXT("digest")), 1);
    refused(digest(ctx, id, 0, 0, &pre, &post, &(Buffer)TEXT("wrap")), 1);
    refused(digest(ctx, other, 0, 0, &pre, &post, &mac), 1);
    refused(digest(ctx, 0, 0, 0, &pre, &post, &mac), 1);
    hirsel_core_secret_drop(ctx, id);
    refused(digest(ctx, id, 0, 0, &pre, &post, &mac), 1);
    hirsel_core_secret_drop(ctx, other);
}

static void full(Outcome r, Word needed, Word available) {
    assert(!r.status && r.error == 2 && r.value == needed && r.written == available);
}

// TLS-5: a pattern charges 32 and its name. A seal adds the length and 32, a
// narrow only 32, and sealed bytes stay charged until their last designation.
static void charges(Word ctx) {
    Buffer pencil = TEXT("pencil"), alpha = TEXT("tls_send(alpha.test)");
    Buffer both = TEXT("tls_send(alpha.test) mtls_client_id(b.test)");
    assert(hirsel_core_limit_enter(ctx, 160).ptr);
    for (int twice = 0; twice < 2; ++twice) {
        Word id = ok(hirsel_core_secret_seal(ctx, &pencil, &alpha, 0));
        full(hirsel_core_secret_seal(ctx, &pencil, &both, 0), 120, 80);
        Word held = ok(hirsel_core_secret_narrow(ctx, id, &alpha, 0));
        assert(held != id);
        full(hirsel_core_secret_narrow(ctx, held, &alpha, 0), 80, 0);
        hirsel_core_secret_drop(ctx, id);
        full(hirsel_core_secret_narrow(ctx, held, &alpha, 0), 80, 0);
        hirsel_core_secret_drop(ctx, held);
    }
    hirsel_core_limit_exit(ctx);

    // A narrow of any length charges 32, a refused one nothing.
    static unsigned char raw[8192] = {1};
    Buffer big = {raw, sizeof raw, 0};
    assert(hirsel_core_limit_enter(ctx, sizeof raw + 64).ptr);
    for (int twice = 0; twice < 2; ++twice) {
        unsigned char before[32], after[32];
        Word id = ok(hirsel_core_secret_seal(ctx, &big, &mac, 0));
        ok(hirsel_core_secret_hmac_sha256(ctx, id, &msg, before, 0));
        refused(hirsel_core_secret_narrow(ctx, id, &kdf, 0), 1);
        Word held = ok(hirsel_core_secret_narrow(ctx, id, &mac, 0));
        hirsel_core_secret_drop(ctx, id);
        refused(hirsel_core_secret_narrow(ctx, held, &kdf, 0), 1);
        full(hirsel_core_secret_narrow(ctx, held, &mac, 0), 32, 0);
        ok(hirsel_core_secret_hmac_sha256(ctx, held, &msg, after, 0));
        assert(!memcmp(before, after, 32));
        hirsel_core_secret_drop(ctx, held);
    }
    hirsel_core_limit_exit(ctx);
}

static void imports(Word ctx) {
    Buffer uses[] = {TEXT("srtp_import(send)"), TEXT("srtp_import(receive)")};
    Buffer mixed = TEXT("srtp_import(send) mac"), unknown = TEXT("srtp_import(both)");
    for (Word i = 0; i < 2; ++i) {
        Word id = seal(ctx, 30, uses + i);
        hirsel_core_secret_drop(ctx, ok(hirsel_core_secret_narrow(ctx, id, uses + i, 0)));
        refused(hirsel_core_secret_narrow(ctx, id, uses + 1 - i, 0), 1);
        refused(hirsel_core_secret_hmac_sha256(ctx, id, &msg, (unsigned char[32]){0}, 0), 1);
        hirsel_core_secret_drop(ctx, id);
    }
    refused(hirsel_core_secret_seal(ctx, &msg, &mixed, 0), 1);
    refused(hirsel_core_secret_seal(ctx, &msg, &unknown, 0), 1);
}

static uint8_t exercise(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    narrow(ctx);
    jws(ctx, 0, "0c0be2fb1f7591da03ebb53a1e6ad2f4c897023f506629e34bea9be40596b824");
    jws(ctx, 1, "8de301eb7911c55d4ab2018c78d51bf134cc9a2654f09b7ebefcd53125b7aa3f"
                "0887b269b6468569d455524e38497698");
    jws(ctx, 2, "6de45ce5771becd58c7faafe9ee2214f14e83b4815ff2699d223f6e144e4577f"
                "d2fa0e8363e2dbcee4f8383e5bd115a5a7ed4e36b38aee935afd31604d6942b4");
    sha512(ctx, 0x0b, 20, (Buffer)TEXT("Hi There"),
        "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cde"
        "daa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854");
    sha512(ctx, 0xaa, 131, (Buffer)TEXT("Test Using Larger Than Block-Size Key - Hash Key First"),
        "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f352"
        "6b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598");
    sha1(ctx, 0x0b, 20, (Buffer)TEXT("Hi There"), "b617318655057264e28bc0b6fb378c8ef146be00");
    sha1(ctx, 0xaa, 80, (Buffer)TEXT("Test Using Larger Than Block-Size Key - Hash Key First"),
        "aa4ae5e15272d00e95705637ce8a3b55ed402112");
    digests(ctx);
    charges(ctx);
    imports(ctx);
    Word parent = seal(ctx, 32, &kdf);
    refused(hirsel_core_secret_jws_hmac_verify(ctx, parent, &msg, &empty, 0, 0), 1);
    Buffer bad[] = {TEXT("wrap"), TEXT("nonce(aes256-gcm)"), TEXT("sign(p256)"),
                    TEXT("mac verify"), TEXT("kdf kdf"), TEXT("mac  kdf"), TEXT(""),
                    TEXT("mac wrap"), TEXT("open(aes128-gcm) aead(aes256-gcm)")};
    for (Word i = 0; i < sizeof bad / sizeof *bad; ++i)
        refused(hirsel_core_secret_derive_hmac_sha256(ctx, parent, &empty, &msg, bad + i, 0), 1);
    derive(ctx, parent, 4, "5e2d7e5619c2b75cc6813b13338ca9a0ed4426d9508828a5f81234cccacfb424");
    derive(ctx, parent, 32, "701e6b913bfd9ee4d85a94cabe70edee7b28f211a90d193affc1c21e03900696");
    derive(ctx, parent, 33, "839e3a654b2a566499581257a709d3ec2f2cc8a8ff0f4bed2cf94e3e5fa98131");
    derive(ctx, parent, 199, "27e7c60971b0bc79166dd1850ec848096d7318e41726e1c81e0978713f653bc7");
    hirsel_core_secret_drop(ctx, parent);
    Word id = seal(ctx, 32, &verify);
    assert(!hirsel_core_causes_take(ctx));
    assert(hirsel_core_secret_jws_hmac_verify(ctx, id, &msg, &empty, UINT64_MAX, 42).status == 1);
    Word *cause = hirsel_core_causes_take(ctx);
    assert(cause && cause[2] == (UINT64_C(1) << 63) + 1 && cause[3] == 42 && !cause[4]);
    hirsel_core_causes_drop(cause);
    hirsel_core_secret_drop(ctx, id);
    return 0;
}

int main(void) {
    Word input[40] = {1048576};
    assert(!hirsel_core_os_run(input, 0, exercise));
    puts("Chained HMAC derivation, JWS HS256/384/512, plain HMAC-SHA512 and SHA-1, digest derivation, charges, imports, policy, key length and Bounds passed");
}

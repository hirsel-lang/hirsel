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
extern Outcome hirsel_core_host_io(Word, uint8_t, Word, void *, uint8_t, Word);
typedef struct { Word ptr, requested, available; } Allocation;
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Outcome hirsel_core_secret_sign_key(Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_tls_server_verify(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_seal(Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_wrap(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_unwrap(Word, Word, Buffer *, Buffer *, Word);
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

static Outcome public_key(Word ctx, Word key, Word alg, Buffer *out) {
    Word args[] = {alg, (Word)out};
    return hirsel_core_host_io(ctx, 227, key, args, 0, 42);
}

static void check_public(Word ctx, Word key, Word alg, const unsigned char *expected) {
    unsigned char bytes[1953], before[1953];
    memset(bytes, 0x5a, sizeof bytes);
    memcpy(before, bytes, sizeof bytes);
    Word n = alg == 3 ? 1952 : alg ? 65 : 32;
    Buffer out = {bytes, 1, n};
    assert(public_key(ctx, key, alg == 3 ? 0 : alg ^ 1, &out).error == 1);
    assert(public_key(ctx, key, 2, &out).error == 1);
    assert(public_key(ctx, 0, alg, &out).error == 1);
    Outcome r = public_key(ctx, key, alg, &out);
    assert(!r.status && r.error == 4 && r.value == n && r.written == n - 1);
    assert(out.len == 1 && !memcmp(bytes, before, sizeof bytes));
    out.cap++;
    r = public_key(ctx, key, alg, &out);
    assert(ok(r) == n && !r.written && !r.kind);
    assert(out.len == n + 1 && bytes[0] == 0x5a && !memcmp(bytes + 1, expected, n));
}

static Outcome from_seed(Word ctx, Word alg, Word seed, Buffer *uses, Buffer *pub) {
    Word args[] = {alg, (Word)uses, (Word)pub};
    return hirsel_core_host_io(ctx, 225, seed, args, 0, 0);
}

static void capacity(Outcome r, Word requested, Word available) {
    assert(!r.status && !r.kind && r.error == 4 && r.value == requested && r.written == available);
}

static void refused(Outcome r, Word tag) {
    assert(!r.status && !r.kind && r.error == tag && !r.value && !r.written);
}

static void wrapped_identity(Word ctx, Word alg, Word key, Word size, const unsigned char *point) {
    Buffer raw = TEXT("0123456789abcdef0123456789abcdef"), wrap = TEXT("wrap");
    Buffer serve = TEXT("tls_serve"), dual = TEXT("tls_serve sign(ed25519)");
    Buffer reversed = TEXT("sign(p256) tls_serve"), more = TEXT("tls_serve sign(p256) kdf");
    Buffer kdf = TEXT("kdf"), aead = TEXT("aead"), cipher = TEXT("aead(aes128-gcm)");
    Buffer *full = alg ? &tls : &dual, *sign = alg ? &p256 : &ed;
    Word kek = ok(hirsel_core_secret_seal(ctx, &raw, &wrap, 0));
    Word total = 53 + full->len + size;
    unsigned char data[512] = {42}, sig[64] = {0}, digest[32] = {0};
    Buffer out = {data, 1, total}, hash = {digest, 32, 0}, signature = {sig, 0, 64};
    capacity(hirsel_core_secret_wrap(ctx, kek, key, &out, 0), total, total - 1);
    assert(out.len == 1 && !memcmp(data, (unsigned char[512]){42}, sizeof data));
    out.cap++;
    assert(ok(hirsel_core_secret_wrap(ctx, kek, key, &out, 0)) == total);
    assert(out.len == total + 1 && data[0] == 42);
    Buffer blob = {data + 1, total, 0};
    assert(blob.data[0] == 2 && blob.data[1] == full->len && !memcmp(blob.data + 2, "\0\0\0", 3));
    assert(!memcmp(blob.data + 5, full->data, full->len));
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, &aead, 0), 2);
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, &cipher, 0), 1);
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, &kdf, 0), 1);
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, &more, 0), 1);
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, alg ? &ed : &p256, 0), 1);
    Word offsets[] = {0, 1, 4, 5, 5 + full->len, total - 1};
    for (unsigned i = 0; i < sizeof offsets / sizeof *offsets; ++i) {
        blob.data[offsets[i]] ^= 1;
        refused(hirsel_core_secret_unwrap(ctx, kek, &blob, sign, 0), 3);
        blob.data[offsets[i]] ^= 1;
    }
    Word both = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, full, 0));
    Word generic = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, sign, 0));
    Word server = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, &serve, 0));
    check_public(ctx, both, alg, point);
    check_public(ctx, generic, alg, point);
    Word rng = alg ? ok(hirsel_core_provide_random(ctx, 71, 0)) : 4;
    refused(hirsel_core_secret_sign(ctx, server, alg, rng, &sample, &signature, 0), 1);
    refused(hirsel_core_secret_sign_tls_server_verify(ctx, generic, alg, rng, &hash, &signature, 0), 1);
    assert(!signature.len && !memcmp(sig, (unsigned char[64]){0}, 64));
    assert(ok(hirsel_core_secret_sign_tls_server_verify(ctx, server, alg, rng, &hash, &signature, 0)) == 64);
    if (alg) {
        Word reverse = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, &reversed, 0));
        check_public(ctx, reverse, alg, point);
        hirsel_core_secret_drop(ctx, reverse);
    } else {
        // Independent HKDF-SHA512 / ChaCha20-Poly1305 envelope, salt 00..1f.
        hex(blob.data, "0217000000746c735f7365727665207369676e28656432353531392900010203"
                       "0405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f59f974c1"
                       "77eba74a115294c857d0f2b0fd79c855d4a11ba0d37aca0955e6924d982e894d"
                       "a3727158f7f81dbf0812b9c41d3c800bfe7ba2aaade25e60e11877eb");
        Word external = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, &ed, 0));
        check_public(ctx, external, 0, point);
        hirsel_core_secret_drop(ctx, external);
    }
    blob.len = 0;
    blob.cap = sizeof data - 1;
    ok(hirsel_core_secret_wrap(ctx, kek, generic, &blob, 0));
    refused(hirsel_core_secret_unwrap(ctx, kek, &blob, full, 0), 1);
    hirsel_core_secret_drop(ctx, server);
    hirsel_core_secret_drop(ctx, generic);
    hirsel_core_secret_drop(ctx, both);
    hirsel_core_secret_drop(ctx, kek);
}

static void wrapped_permissions(Word ctx) {
    Buffer raw = TEXT("0123456789abcdef0123456789abcdef"), wrap = TEXT("kdf wrap");
    Buffer other = TEXT("0123456789abcdef0123456789abcdeg");
    Buffer policy = TEXT("redact(32) aead(aes128-gcm) kdf mac tls_send(*.EXAMPLE.org.)");
    Buffer canonical = TEXT("tls_send(*.example.org) mac kdf aead(aes128-gcm) redact(32)");
    Buffer allowed[] = {TEXT("open(aes128-gcm) verify"), TEXT("kdf mac"), TEXT("redact(32)"),
                        TEXT("tls_send(a.example.org,*.b.example.org)")};
    Buffer denied[] = {TEXT("wrap"), TEXT("digest"), TEXT("open(aes256-gcm)"), TEXT("redact(31)"),
                       TEXT("tls_send(example.org)"), TEXT("tls_send(a.example.org,*.org)"),
                       TEXT("mtls_client_id(a.example.org)")};
    Buffer invalid[] = {TEXT(""), TEXT("mac verify"), TEXT("kdf  mac"), TEXT("mac mac"), TEXT("kdf "),
                        TEXT("tls_ticket kdf"), TEXT("nonce(aes128-gcm) mac"), TEXT("traffic_import(send)"),
                        TEXT("aead(aes128-gcm) open(aes256-gcm)"), TEXT("redact(032)")};
    Word kek = ok(hirsel_core_secret_seal(ctx, &raw, &wrap, 0));
    Word wrong = ok(hirsel_core_secret_seal(ctx, &other, &wrap, 0));
    Word key = ok(hirsel_core_secret_seal(ctx, &raw, &policy, 0));
    unsigned char data[256];
    Buffer blob = {data, 0, sizeof data};
    assert(ok(hirsel_core_secret_wrap(ctx, kek, key, &blob, 0)) == 53 + canonical.len + raw.len);
    assert(data[1] == canonical.len && !memcmp(data + 5, canonical.data, canonical.len));
    refused(hirsel_core_secret_unwrap(ctx, wrong, &blob, allowed, 0), 3);
    assert(hirsel_core_limit_enter(ctx, 63).ptr);
    capacity(hirsel_core_secret_unwrap(ctx, kek, &blob, allowed, 0), 64, 63);
    hirsel_core_limit_exit(ctx);
    for (unsigned i = 0; i < sizeof denied / sizeof *denied; ++i)
        refused(hirsel_core_secret_unwrap(ctx, kek, &blob, denied + i, 0), 1);
    for (unsigned i = 0; i < sizeof invalid / sizeof *invalid; ++i)
        refused(hirsel_core_secret_unwrap(ctx, kek, &blob, invalid + i, 0), 2);
    for (unsigned i = 0; i < sizeof allowed / sizeof *allowed; ++i) {
        Word child = ok(hirsel_core_secret_unwrap(ctx, kek, &blob, allowed + i, 0));
        hirsel_core_secret_drop(ctx, child);
    }
    hirsel_core_secret_drop(ctx, key);
    hirsel_core_secret_drop(ctx, wrong);
    hirsel_core_secret_drop(ctx, kek);
}

static void seeded_ed(Word ctx, Word rng, Buffer *msg, const char *seed_hex,
                      const char *public_hex, const char *signature_hex) {
    Buffer policy = TEXT("seed(ed25519)"), both = TEXT("sign(ed25519) tls_serve");
    Buffer bad = TEXT("sign(ed25519) mac"), rsa = TEXT("sign(rs256)"), dsa = TEXT("sign(mldsa65)");
    unsigned char raw[32], point[33] = {42}, sig[64], expected[64];
    Buffer input = {raw, 32, 32}, pub = {point, 1, 32}, out = {sig, 0, 64};
    hex(raw, seed_hex);
    Word seed = ok(hirsel_core_secret_seal(ctx, &input, &policy, 0));
    assert(seed && !memcmp(raw, (unsigned char[32]){0}, 32));
    refused(hirsel_core_secret_sign(ctx, seed, 0, rng, msg, &out, 0), 1);
    refused(public_key(ctx, seed, 0, &pub), 1);
    refused(from_seed(ctx, 1, seed, &p256, &pub), 2);
    refused(from_seed(ctx, 2, seed, &rsa, &pub), 2);
    refused(from_seed(ctx, 3, seed, &dsa, &pub), 1);
    refused(from_seed(ctx, 0, seed, &bad, &pub), 2);
    refused(from_seed(ctx, 0, seed, &policy, &pub), 2);
    refused(from_seed(ctx, 0, seed, &dsa, &pub), 2);
    refused(hirsel_core_host_io(ctx, 225, seed, NULL, 0, 0), 2);
    capacity(from_seed(ctx, 0, seed, &ed, &pub), 32, 31);
    pub.cap++;
    assert(hirsel_core_limit_enter(ctx, 79).ptr);
    capacity(from_seed(ctx, 0, seed, &ed, &pub), 80, 79);
    hirsel_core_limit_exit(ctx);
    input.len = 31;
    Word short_seed = ok(hirsel_core_secret_seal(ctx, &input, &policy, 0));
    refused(from_seed(ctx, 0, short_seed, &ed, &pub), 2);
    hirsel_core_secret_drop(ctx, short_seed);
    assert(!out.len && pub.len == 1 && !memcmp(point, (unsigned char[33]){42}, 33));

    Word key = ok(from_seed(ctx, 0, seed, &ed, &pub));
    hex(expected, public_hex);
    assert(key && key != seed && pub.len == 33 && point[0] == 42 && !memcmp(point + 1, expected, 32));
    pub.len = 1;
    memset(point + 1, 0, 32);
    Word dual = ok(from_seed(ctx, 0, seed, &both, &pub));
    assert(dual && dual != key && pub.len == 33 && !memcmp(point + 1, expected, 32));
    hirsel_core_secret_drop(ctx, seed);
    pub.len = 1;
    check_public(ctx, key, 0, expected);
    refused(from_seed(ctx, 0, seed, &ed, &pub), 1);
    refused(from_seed(ctx, 0, key, &ed, &pub), 1);
    refused(hirsel_core_secret_sign(ctx, key, 3, rng, msg, &out, 0), 1);
    Buffer hash = {point + 1, 32, 0};
    refused(hirsel_core_secret_sign_tls_server_verify(ctx, key, 0, rng, &hash, &out, 0), 1);
    assert(pub.len == 1 && !out.len);
    assert(ok(hirsel_core_secret_sign_tls_server_verify(ctx, dual, 0, rng, &hash, &out, 0)) == 64);
    hirsel_core_secret_drop(ctx, dual);
    out.len = 0;
    assert(ok(hirsel_core_secret_sign(ctx, key, 0, rng, msg, &out, 0)) == 64);
    hex(expected, signature_hex);
    assert(out.len == 64 && !memcmp(sig, expected, 64));
    hirsel_core_secret_drop(ctx, key);
}

static Word verify_dsa(Word ctx, Word handle, Buffer **args, uint8_t mode) {
    Outcome r = hirsel_core_host_io(ctx, 232, handle, args, mode, 42);
    assert(!r.error && !r.written && !r.status && !r.kind);
    return r.value;
}

static void check_dsa_verify(Word ctx, unsigned char *point, unsigned char *sig) {
    unsigned char text[] = "Hello world";
    Buffer key = {point, 1952, 0}, msg = {text, sizeof text - 1, 0}, signature = {sig, 3309, 0};
    Buffer *args[] = {&key, &msg, &signature};
    assert(hirsel_core_limit_enter(ctx, 0).ptr);
    assert(verify_dsa(ctx, 0, args, 0) == 1);
    text[0] ^= 1;
    assert(!verify_dsa(ctx, 0, args, 0));
    text[0] ^= 1;
    sig[0] ^= 1;
    assert(!verify_dsa(ctx, 0, args, 0));
    sig[0] ^= 1;
    key.len--;
    assert(!verify_dsa(ctx, 0, args, 0));
    key.len++;
    signature.len--;
    assert(!verify_dsa(ctx, 0, args, 0));
    signature.len++;
    assert(!verify_dsa(ctx, 0, NULL, 0));
    for (unsigned i = 0; i < 3; ++i) {
        Buffer *saved = args[i];
        args[i] = NULL;
        assert(!verify_dsa(ctx, 0, args, 0));
        args[i] = saved;
        unsigned char *data = saved->data;
        saved->data = NULL;
        assert(!verify_dsa(ctx, 0, args, 0));
        saved->data = data;
    }
    assert(!verify_dsa(ctx, 1, args, 0));
    assert(!verify_dsa(ctx, 0, args, 1));
    assert(verify_dsa(ctx, 0, args, 0) == 1);
    assert(!memcmp(text, "Hello world", sizeof text));
    hirsel_core_limit_exit(ctx);
}

// The draw is the seed itself, so the seeded vector also pins a generated key.
static void generated_dsa(Word ctx, const unsigned char *vector) {
    unsigned char raw[32], point[1953] = {42}, sig[3309], zeros[32] = {0};
    memcpy(raw, vector, 32);
    Buffer uses = TEXT("sign(mldsa65)"), serve = TEXT("tls_serve sign(mldsa65)");
    Buffer seed = {raw, 32, 0}, hedge = {zeros, 32, 0}, msg = TEXT("Hello world");
    Buffer pub = {point, 1, 1952}, out = {sig, 0, 3309};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &seed, 0));
    refused(hirsel_core_secret_sign_key(ctx, 3, rng, &serve, &pub, 0), 2);
    refused(hirsel_core_secret_sign_key(ctx, 3, rng, &ed, &pub, 0), 2);
    refused(hirsel_core_secret_sign_key(ctx, 0, rng, &uses, &pub, 0), 2);
    capacity(hirsel_core_secret_sign_key(ctx, 3, rng, &uses, &pub, 0), 1952, 1951);
    pub.cap++;
    assert(hirsel_core_limit_enter(ctx, 87).ptr);
    capacity(hirsel_core_secret_sign_key(ctx, 3, rng, &uses, &pub, 0), 88, 87);
    hirsel_core_limit_exit(ctx);
    assert(pub.len == 1);
    Word key = ok(hirsel_core_secret_sign_key(ctx, 3, rng, &uses, &pub, 0));
    assert(key && pub.len == 1953 && point[0] == 42 && !memcmp(point + 1, vector + 32, 1952));
    check_public(ctx, key, 3, vector + 32);
    rng = ok(hirsel_core_provide_random_tape(ctx, &hedge, 0));
    assert(ok(hirsel_core_secret_sign(ctx, key, 3, rng, &msg, &out, 0)) == 3309);
    assert(!memcmp(sig, vector + 32 + 1952, 3309));
    hirsel_core_secret_drop(ctx, key);
}

static void seeded_dsa(Word ctx) {
    unsigned char vector[32 + 1952 + 3309], point[1953] = {42}, sig[3310] = {99}, zeros[32] = {0};
    FILE *f = fopen("mldsa.vector", "rb");
    assert(f && fread(vector, 1, sizeof vector, f) == sizeof vector && fgetc(f) == EOF);
    fclose(f);
    generated_dsa(ctx, vector);
    Buffer policy = TEXT("seed(mldsa65)"), uses = TEXT("sign(mldsa65)"), msg = TEXT("Hello world");
    Buffer input = {vector, 32, 0}, pub = {point, 1, 1952}, out = {sig, 1, 3309}, tape = {zeros, 32, 0};
    Word rng = ok(hirsel_core_provide_random_tape(ctx, &tape, 0));
    Word seed = ok(hirsel_core_secret_seal(ctx, &input, &policy, 0));
    capacity(from_seed(ctx, 3, seed, &uses, &pub), 1952, 1951);
    pub.cap++;
    assert(hirsel_core_limit_enter(ctx, 87).ptr);
    capacity(from_seed(ctx, 3, seed, &uses, &pub), 88, 87);
    hirsel_core_limit_exit(ctx);
    assert(pub.len == 1 && !memcmp(point, (unsigned char[1953]){42}, 1953));
    Word key = ok(from_seed(ctx, 3, seed, &uses, &pub));
    assert(key && pub.len == 1953 && point[0] == 42 && !memcmp(point + 1, vector + 32, 1952));
    check_public(ctx, key, 3, vector + 32);
    capacity(hirsel_core_secret_sign(ctx, key, 3, rng, &msg, &out, 0), 3309, 3308);
    assert(out.len == 1 && sig[0] == 99);
    out.cap++;
    assert(ok(hirsel_core_secret_sign(ctx, key, 3, rng, &msg, &out, 0)) == 3309);
    assert(out.len == 3310 && sig[0] == 99 && !memcmp(sig + 1, vector + 32 + 1952, 3309));
    hirsel_core_secret_drop(ctx, key);
    check_dsa_verify(ctx, point + 1, sig + 1);
    assert(!memcmp(point + 1, vector + 32, 1952) && !memcmp(sig + 1, vector + 32 + 1952, 3309));

    // Direct seal creates visible seeds. Model a host-supplied opaque seed in this single-task fixture.
    Word *cfg = (Word *)((Word *)ctx)[20];
    Word *record = (Word *)cfg[11];
    assert(record[1] == seed && !record[5]);
    record[5] = 1;
    pub.len = 1;
    Word opaque = ok(from_seed(ctx, 3, seed, &uses, &pub));
    hirsel_core_secret_drop(ctx, seed);
    rng = ok(hirsel_core_provide_random_tape(ctx, &tape, 0));
    out.len = 1;
    memset(sig + 1, 0, 3309);
    refused(hirsel_core_secret_sign(ctx, opaque, 3, rng, &msg, &out, 0), 1);
    assert(out.len == 1 && !memcmp(sig, (unsigned char[3310]){99}, 3310));
    hirsel_core_secret_drop(ctx, opaque);
}

static void vector(Word ctx, Word alg, Buffer *uses, Buffer *msg, const char *seed,
                   const char *public_hex, const char *signature_hex) {
    unsigned char entropy[96] = {0}, point[66] = {42}, sig[65] = {99}, expected[65];
    if (!alg) seeded_ed(ctx, ok(hirsel_core_provide_random(ctx, 9, 0)), msg, seed, public_hex, signature_hex);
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
    check_public(ctx, key, alg, expected);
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
    assert(public_key(ctx, key, alg, &pub).error == 1);
}

static void generated(Word ctx, Word rng, Word alg) {
    unsigned char pk[65], sig[64], again[64], content[130] = {0};
    Buffer pub = {pk, 0, 65}, out = {sig, 0, 64}, second = {again, 0, 64};
    Buffer reversed = TEXT("sign(p256) tls_serve");
    Buffer *uses = alg ? (rng == 4 ? &reversed : &tls) : &ed;
    Word key = ok(hirsel_core_secret_sign_key(ctx, alg, rng, uses, &pub, 0));
    assert(key && pub.len == (alg ? 65 : 32));
    check_public(ctx, key, alg, pk);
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
        assert(public_key(ctx, confined, alg, &pub).error == 1);
        check_public(ctx, generic, alg, pk);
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

// Imported PKCS#8 keys must agree with their embedded public points.
static void imported(Word ctx, Word alg, const char *prefix, const char *private_hex,
                     const char *field, const char *public_hex) {
    unsigned char doc[150], point[65], bytes[65] = {42};
    Word at = strlen(prefix) / 2;
    hex(doc, prefix);
    hex(doc + at, private_hex);
    at += 32;
    hex(doc + at, field);
    at += strlen(field) / 2;
    hex(point, public_hex);
    Word n = alg ? 65 : 32;
    memcpy(doc + at, point, n);
    Buffer input = {doc, at + n, 0}, out = {bytes, 1, 1};
    if (alg) {
        Word dual = ok(hirsel_core_secret_seal(ctx, &input, &tls, 0));
        wrapped_identity(ctx, alg, dual, input.len, point);
        hirsel_core_secret_drop(ctx, dual);
    }
    Buffer *uses = alg ? &p256 : &ed;
    Word key = ok(hirsel_core_secret_seal(ctx, &input, uses, 0));
    check_public(ctx, key, alg, point);
    hirsel_core_secret_drop(ctx, key);
    doc[at + n - 1] ^= 1;
    key = ok(hirsel_core_secret_seal(ctx, &input, uses, 0));
    Outcome bad = public_key(ctx, key, alg, &out);
    assert(!bad.status && bad.error == 2 && !bad.value && !bad.written);
    assert(out.len == 1 && bytes[0] == 42 && !bytes[1]);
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
    assert(public_key(ctx, sealed, 1, &pub).error == 2 && !pub.len);
    hirsel_core_secret_drop(ctx, sealed);
    imported(ctx, 0, "3051020101300506032b657004220420",
             "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
             "812100", "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    imported(ctx, 1, "308193020100301306072a8648ce3d020106082a8648ce3d030107047930770201010420",
             "c9afa9d845ba75166b5c215767b1d6934e50c3db36e89b127b8a622b120f6721",
             "a00a06082a8648ce3d030107a144034200",
             "0460fed4ba255a9d31c961eb74c6356d68c049b8923b61fa6ce669622e60f29fb6"
             "7903fe1008b8bc99a41ae9e95628bc64f2f1b20c2d7e9f5177a3c294d4462299");
    generated(ctx, rng, 1);
    generated(ctx, rng, 0);
    seeded_dsa(ctx);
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

static void server_identity(Word ctx) {
    unsigned char doc[48], point[32], signature[64], content[130] = {0};
    hex(doc, "302e020100300506032b657004220420"
             "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60");
    hex(point, "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a");
    Buffer input = {doc, sizeof doc, sizeof doc}, policy = TEXT("tls_serve sign(ed25519)");
    Word key = ok(hirsel_core_secret_seal(ctx, &input, &policy, 0));
    assert(key && !memcmp(doc, (unsigned char[48]){0}, sizeof doc));
    wrapped_identity(ctx, 0, key, sizeof doc, point);
    check_public(ctx, key, 0, point);
    memset(content, ' ', 64);
    memcpy(content + 64, "TLS 1.3, server CertificateVerify", 34);
    Buffer hash = {content + 98, 32, 0}, out = {signature, 0, sizeof signature};
    assert(ok(hirsel_core_secret_sign_tls_server_verify(ctx, key, 0, 4, &hash, &out, 0)) == 64);
    assert(out.len == 64 && hirsel_core_ed_verify(point, content, sizeof content, signature));
    hirsel_core_secret_drop(ctx, key);
}

static uint8_t live(Word ctx, Word cfg, Word result) {
    (void)cfg;
    (void)result;
    server_identity(ctx);
    wrapped_permissions(ctx);
    generated(ctx, 4, 1);
    Buffer uses = TEXT("sign(mldsa65)"), msg = TEXT("Hello world");
    unsigned char point[1952], sig[3309];
    Buffer pub = {point, 0, sizeof point}, out = {sig, 0, sizeof sig};
    Word key = ok(hirsel_core_secret_sign_key(ctx, 3, 4, &uses, &pub, 0));
    assert(ok(hirsel_core_secret_sign(ctx, key, 3, 4, &msg, &out, 0)) == 3309);
    check_dsa_verify(ctx, point, sig);
    hirsel_core_secret_drop(ctx, key);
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
    puts("P-256, Ed25519 and ML-DSA-65 signing, verification, public key extraction, seed vectors, TLS, wrapped policy subsets, opacity and refusals passed");
}

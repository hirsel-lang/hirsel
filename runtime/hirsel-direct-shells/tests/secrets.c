// What the compiled runtime lets slip about its secrets. Under Valgrind each secret is
// undefined, so a branch, address or system call that depends on one is an error unless
// secrets.supp says why it may. Natively each call's dead frames, each freed block and the
// mappings a run leaves to process exit are searched for bytes of a secret, and the frames
// are compared between runs that differ only in their secrets, which finds values computed
// from one.
#include "protected.h"
#include "rsa.h"
#include <stdlib.h>
#include <sys/wait.h>
#include <unistd.h>
#include <valgrind/memcheck.h>

typedef struct { Word ptr, requested, available; } Allocation;
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_key(Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_sign_tls_server_verify(Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_key_share(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_offer_client(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_answer_server(Word, Word, Buffer *, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_finish_client(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_schedule_tls13(Word, Word, Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_schedule_tls13_pq(Word, Word, Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_schedule_finished(Word, Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_schedule_application(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_schedule_sealer(Word, Word, Word, Word, Word, Word);
extern Outcome hirsel_core_schedule_key_update(Word, Word, uint8_t, Word);
extern Outcome hirsel_core_tls_resumption_master(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_wrap(Word, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_unwrap(Word, Word, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_hmac_sha256(Word, Word, Buffer *, void *, Word);
extern Outcome hirsel_core_secret_hmac_sha512(Word, Word, Buffer *, void *, Word);
extern Outcome hirsel_core_secret_derive_hkdf_sha256(Word, Word, Buffer *, Buffer *, Word, Buffer *, Word);
extern Outcome hirsel_core_secret_aead_seal(Word, Word, Word, uint8_t, Buffer *, Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern Outcome hirsel_core_secret_aead_open(Word, Word, Word, uint8_t, Buffer *, Word, Word, Buffer *, Buffer *, Buffer *, Word);
extern void hirsel_core_media_drop(Word, Word);
extern Outcome hirsel_core_schedule_import_srtp(Word, Word, Word, Word);
extern Outcome hirsel_core_schedule_opener(Word, Word, Word, Word);
extern Outcome hirsel_core_packet_seal(Word, Word, Word, Buffer *, Word, Word, Buffer *, Word);
extern Outcome hirsel_core_packet_open_into(Word, Word, Word, Word, Buffer *, Word, Word, Buffer *, Buffer *, Word);
extern Word __real_hirsel_core_aes_mode(void);
extern Word __real_hirsel_core_field_mode(void);
extern Allocation __real_hirsel_core_alloc(Word, Word, Word, Word, Word, uint8_t, uint8_t);
extern Word __real_hirsel_core_alloc_admitted(Word, Word, Word, Word, uint8_t);
extern void __real_hirsel_core_free(Word, Word);
extern void *__real_calloc(size_t, size_t);
extern void __real_free(void *);

#define TEXT(s) {(void *)(s), sizeof(s) - 1, 0}
enum { ED25519, P256, RS256, MLDSA65, LIVE = 4 };
enum { DEPTH = 12288, SLOTS = 1 << 18, BLOCKS = 4096, CALLS = 80 };
enum { FIRST, REPEAT, CHANGED, RUNS };

typedef struct { Word used, words[SLOTS]; } Set;
static Set secrets, published;
static Word dead[RUNS][CALLS][DEPTH], calls, frees, seed, config;
static const char *names[CALLS], *operation;
static struct { Word ptr, size; } blocks[BLOCKS];
static int portable, run;
static unsigned residues;

static int holds(const Set *s, Word w) {
    Word i = w * 0x9e3779b97f4a7c15u >> 46;
    while (s->words[i] && s->words[i] != w) i = (i + 1) % SLOTS;
    return s->words[i] == w;
}

// Every 8 consecutive bytes, in both byte orders.
static void include(Set *s, const uint8_t *p, Word n) {
    for (Word at = 0; at + 8 <= n; at++) {
        Word w;
        memcpy(&w, p + at, 8);
        for (int k = 0; k < 2; k++, w = __builtin_bswap64(w)) {
            if (!(w >> 32) || !(w << 32) || holds(s, w)) continue;
            assert(++s->used < SLOTS / 2);
            Word i = w * 0x9e3779b97f4a7c15u >> 46;
            while (s->words[i]) i = (i + 1) % SLOTS;
            s->words[i] = w;
        }
    }
}

static void secret(void *p, Word n) {
    VALGRIND_MAKE_MEM_DEFINED(p, n);
    include(&secrets, p, n);
    VALGRIND_MAKE_MEM_UNDEFINED(p, n);
}

// The runtime computed these bytes from a secret and gives them to anyone.
static void publish(void *p, Word n) {
    if (RUNNING_ON_VALGRIND) {
        uint8_t bits[4096];
        Word found = 0;
        assert(n <= sizeof bits && VALGRIND_GET_VBITS(p, bits, n) == 1);
        for (Word i = 0; i < n; i++) found += bits[i] != 0;
        assert(found > n / 2);
        VALGRIND_MAKE_MEM_DEFINED(p, n);
    }
    include(&published, p, n);
}

static Word lingering(const uint8_t *p, Word n) {
    for (Word i = 0; i + 8 <= n; i++) {
        Word w;
        memcpy(&w, p + i, 8);
        if (w && holds(&secrets, w)) return i + 1;
    }
    return 0;
}

static __attribute__((always_inline)) inline Word *stack(void) {
    Word sp;
#ifdef __x86_64__
    __asm__ volatile("mov %%rsp, %0" : "=r"(sp));
#else
    __asm__ volatile("mov %0, sp" : "=r"(sp));
#endif
    return (Word *)sp;
}

// The call's frames are dead when it returns. Nothing may run before they are copied.
#define CALL(expression) ({ \
    volatile Word *base_ = stack() - DEPTH; \
    int native_ = !RUNNING_ON_VALGRIND; \
    assert(calls < CALLS); \
    if (native_) for (Word i_ = 0; i_ < DEPTH; i_++) base_[i_] = 0; \
    Outcome result_ = (expression); \
    if (native_) for (Word i_ = 0; i_ < DEPTH; i_++) dead[run][calls][i_] = base_[i_]; \
    VALGRIND_MAKE_MEM_DEFINED(&result_, sizeof result_); \
    names[calls++] = #expression; \
    result_; })

static unsigned inspect(void) {
    unsigned found = 0;
    for (Word k = 0; k < calls; k++) {
        const Word *a = dead[FIRST][k], *b = dead[REPEAT][k], *c = dead[CHANGED][k];
        Word hit = lingering((const uint8_t *)dead[run][k], sizeof dead[run][k]), at = 0, n = 0;
        if (hit) fprintf(stderr, "%s, portable %d: a secret %lu bytes below %s\n", operation, portable, sizeof dead[run][k] - hit + 1, names[k]);
        found += hit != 0;
        if (run == CHANGED) for (Word i = 0; i < DEPTH; i++)
            if (a[i] == b[i] && a[i] != c[i] && !holds(&published, c[i])) n++, at = i;
        if (n) fprintf(stderr, "%s, portable %d: %lu words from a secret, the last %lu bytes below %s\n", operation, portable, n, (DEPTH - at) * 8, names[k]);
        found += n != 0;
    }
    return found;
}

static void draw(uint8_t *p, Word n) {
    for (Word i = 0; i < n; i++) {
        seed = seed * 6364136223846793005u + 1442695040888963407u;
        p[i] = seed >> 56;
    }
    secret(p, n);
}

Word __wrap_hirsel_core_host_getrandom(uint8_t *p, Word n, Word flags) {
    (void)flags;
    draw(p, n);
    return n;
}

// The compared runs see one time.
Word __wrap_hirsel_core_host_clock_gettime(Word which, Word *ts) {
    (void)which;
    ts[0] = 1800000000;
    ts[1] = 0;
    return 0;
}

Word __wrap_hirsel_core_aes_mode(void) { return portable ? 0 : __real_hirsel_core_aes_mode(); }

// Valgrind runs MULX, ADCX and ADOX, but its CPUID does not offer them.
Word __wrap_hirsel_core_field_mode(void) {
    static Word mode = 2;
    if (mode == 2) {
        mode = __real_hirsel_core_field_mode();
        FILE *f = RUNNING_ON_VALGRIND ? fopen("/proc/cpuinfo", "r") : NULL;
        char line[8192];
        while (f && !mode && fgets(line, sizeof line, f))
            mode = !strncmp(line, "flags", 5) && strstr(line, " adx") && strstr(line, " bmi2") && strstr(line, " avx2");
        if (f) fclose(f);
    }
    return portable ? 0 : mode;
}

static void live(Word p, Word n) {
    if (!p) return;
    Word i = 0;
    while (blocks[i].ptr) assert(++i < BLOCKS);
    blocks[i].ptr = p;
    blocks[i].size = n;
}

Allocation __wrap_hirsel_core_alloc(Word ctx, Word reserved, Word n, Word align, Word charge, uint8_t over, uint8_t kind) {
    Allocation r = __real_hirsel_core_alloc(ctx, reserved, n, align, charge, over, kind);
    live(r.ptr, n);
    return r;
}

Word __wrap_hirsel_core_alloc_admitted(Word ctx, Word payer, Word n, Word align, uint8_t kind) {
    Word p = __real_hirsel_core_alloc_admitted(ctx, payer, n, align, kind);
    live(p, n);
    return p;
}

void *__wrap_calloc(size_t n, size_t size) {
    void *p = __real_calloc(n, size);
    live((Word)p, n * size);
    return p;
}

static void released(Word p) {
    for (Word i = 0; p && i < BLOCKS; i++) if (blocks[i].ptr == p) {
        Word n = blocks[i].size, bad = 0;
        if (RUNNING_ON_VALGRIND) for (Word k = 0; k < n && !bad; k++) {
            uint8_t bits = 0;
            if (VALGRIND_GET_VBITS(p + k, &bits, 1) == 1 && bits) bad = k + 1;
        }
        else bad = lingering((void *)p, n);
        if (bad) fprintf(stderr, "%s, portable %d: byte %lu of %lu is secret in a freed block\n", operation, portable, bad - 1, n), residues++;
        blocks[i].ptr = 0;
        frees++;
        break;
    }
}

void __wrap_hirsel_core_free(Word p, Word charge) {
    released(p);
    __real_hirsel_core_free(p, charge);
}

void __wrap_free(void *p) {
    released((Word)p);
    __real_free(p);
}

static Word ok(Outcome r) {
    if (r.status || r.error) fprintf(stderr, "%s: status=%u error=%lx from %s\n", operation, r.status, r.error, names[calls - 1]);
    assert(!r.status && !r.error);
    return r.value;
}

static void refused(Outcome r, Word error) {
    if (r.error != error) fprintf(stderr, "%s: error=%lx, expected %lx from %s\n", operation, r.error, error, names[calls - 1]);
    assert(!r.status && r.error == error);
}

static Word seal(Word ctx, void *p, Word n, const char *uses) {
    Buffer key = {p, n, 0}, policy = {(char *)uses, strlen(uses), 0};
    return ok(CALL(hirsel_core_secret_seal(ctx, &key, &policy, 0)));
}

// Keep only a narrowed designation, so that the last drop is not the sealed one.
static Word narrowed(Word ctx, Word key, const char *uses) {
    Buffer policy = {(void *)uses, strlen(uses), 0};
    Word next = ok(CALL(hirsel_core_secret_narrow(ctx, key, &policy, 0)));
    hirsel_core_secret_drop(ctx, key);
    return next;
}

static Outcome public_key(Word ctx, Word key, Word alg, Buffer *out) {
    Word args[] = {alg, (Word)out};
    return CALL(hirsel_core_host_io(ctx, 227, key, args, 0, 0));
}

static void sign(Word ctx, Word key, Word alg, Word n) {
    static uint8_t bytes[3309];
    Buffer msg = TEXT("sample"), out = {bytes, 0, n - 1};
    refused(CALL(hirsel_core_secret_sign(ctx, key, alg, LIVE, &msg, &out, 0)), 4);
    out.cap = n;
    assert(ok(CALL(hirsel_core_secret_sign(ctx, key, alg, LIVE, &msg, &out, 0))) == n);
    publish(bytes, n);
}

// A key imported as PKCS#8, which signs again after an envelope. A tampered envelope is
// refused after its key is derived.
static void imported(Word ctx, Word alg, const char *name, const uint8_t *scalar, const uint8_t *point) {
    static const uint8_t ed[] = "\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20";
    static const uint8_t ec[] = "\x30\x81\x93\x02\x01\x00\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08"
        "\x2a\x86\x48\xce\x3d\x03\x01\x07\x04\x79\x30\x77\x02\x01\x01\x04\x20";
    static const uint8_t ec_public[] = "\xa0\x0a\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07\xa1\x44\x03\x42";
    static uint8_t doc[150], raw[32], blob[256];
    char uses[32];
    snprintf(uses, sizeof uses, "tls_serve sign(%s)", name);
    Buffer policy = {uses, strlen(uses), 0}, out = {blob, 0, sizeof blob};
    Word n = alg == P256 ? sizeof ec - 1 : sizeof ed - 1;
    memcpy(doc, alg == P256 ? ec : ed, n);
    memcpy(doc + n, scalar, 32);
    secret(doc + n, 32);
    n += 32;
    if (alg == P256) memcpy(doc + n, ec_public, 17), memcpy(doc + n + 17, point, 65), n += 82;
    Word key = seal(ctx, doc, n, uses);
    draw(raw, 32);
    Word kek = seal(ctx, raw, 32, "wrap");
    ok(CALL(hirsel_core_secret_wrap(ctx, kek, key, &out, 0)));
    VALGRIND_MAKE_MEM_DEFINED(blob, sizeof blob);
    include(&published, blob, out.len);
    Word copy = ok(CALL(hirsel_core_secret_unwrap(ctx, kek, &out, &policy, 0)));
    sign(ctx, copy, alg, 64);
    blob[out.len - 1] ^= 1;
    refused(CALL(hirsel_core_secret_unwrap(ctx, kek, &out, &policy, 0)), 3);
    hirsel_core_secret_drop(ctx, copy);
    hirsel_core_secret_drop(ctx, kek);
    hirsel_core_secret_drop(ctx, key);
}

static void signer(Word ctx, Word alg, const char *name, Word size, Word n) {
    static uint8_t point[1952], raw[32];
    char uses[32], from[32];
    snprintf(uses, sizeof uses, "sign(%s)", name);
    snprintf(from, sizeof from, "seed(%s)", name);
    Buffer pub = {point, 0, size}, policy = {uses, strlen(uses), 0};
    Word key = ok(CALL(hirsel_core_secret_sign_key(ctx, alg, LIVE, &policy, &pub, 0)));
    publish(point, size);
    sign(ctx, key, alg, n);
    pub.len = 0;
    ok(public_key(ctx, key, alg, &pub));
    publish(point, size);
    hirsel_core_secret_drop(ctx, key);
    if (alg == P256) return;
    draw(raw, 32);
    Word parent = seal(ctx, raw, 32, from), args[] = {alg, (Word)&policy, (Word)&pub};
    pub.len = 0;
    key = ok(CALL(hirsel_core_host_io(ctx, 225, parent, args, 0, 0)));
    publish(point, size);
    hirsel_core_secret_drop(ctx, parent);
    hirsel_core_secret_drop(ctx, key);
}

static void ed25519(Word ctx) {
    // RFC 8032 section 7.1, test 1.
    static const uint8_t d[] = "\x9d\x61\xb1\x9d\xef\xfd\x5a\x60\xba\x84\x4a\xf4\x92\xec\x2c\xc4"
        "\x44\x49\xc5\x69\x7b\x32\x69\x19\x70\x3b\xac\x03\x1c\xae\x7f\x60";
    signer(ctx, ED25519, "ed25519", 32, 64);
    imported(ctx, ED25519, "ed25519", d, 0);
}

static void mldsa65(Word ctx) { signer(ctx, MLDSA65, "mldsa65", 1952, 3309); }

static void p256(Word ctx) {
    // RFC 6979 A.2.5.
    static const uint8_t d[] = "\xc9\xaf\xa9\xd8\x45\xba\x75\x16\x6b\x5c\x21\x57\x67\xb1\xd6\x93"
        "\x4e\x50\xc3\xdb\x36\xe8\x9b\x12\x7b\x8a\x62\x2b\x12\x0f\x67\x21";
    static const uint8_t q[] = "\x04\x60\xfe\xd4\xba\x25\x5a\x9d\x31\xc9\x61\xeb\x74\xc6\x35\x6d\x68"
        "\xc0\x49\xb8\x92\x3b\x61\xfa\x6c\xe6\x69\x62\x2e\x60\xf2\x9f\xb6"
        "\x79\x03\xfe\x10\x08\xb8\xbc\x99\xa4\x1a\xe9\xe9\x56\x28\xbc\x64"
        "\xf2\xf1\xb2\x0c\x2d\x7e\x9f\x51\x77\xa3\xc2\x94\xd4\x46\x22\x99";
    static uint8_t point[65], bytes[64];
    uint8_t digest[32] = {1};
    Buffer uses = TEXT("tls_serve sign(p256)"), pub = {point, 0, 65}, hash = {digest, 32, 0}, out = {bytes, 0, 64};
    signer(ctx, P256, "p256", 65, 64);
    imported(ctx, P256, "p256", d, q);
    Word key = ok(CALL(hirsel_core_secret_sign_key(ctx, P256, LIVE, &uses, &pub, 0)));
    publish(point + 1, 64);
    ok(CALL(hirsel_core_secret_sign_tls_server_verify(ctx, key, P256, LIVE, &hash, &out, 0)));
    publish(bytes, 64);
    hirsel_core_secret_drop(ctx, key);
}

// The integers of an RFC 8017 private key after its version, n and e are secret.
static Word load(const char *path, uint8_t *doc, Word cap) {
    FILE *f = fopen(path, "rb");
    assert(f);
    Word size = fread(doc, 1, cap, f), at = 0, integers = 0;
    assert(size < cap && !fclose(f));
    while (at < size) {
        Word tag = doc[at++], n = doc[at++];
        if (n >= 128) {
            Word k = n - 128;
            for (n = 0; k > 0; k--) n = n << 8 | doc[at++];
        }
        // The version of the outer document is an integer too.
        if (tag == 2 && ++integers > 4) secret(doc + at, n);
        if (tag != 48 && tag != 4) at += n;
        else if (tag == 48 && !integers) continue;
        else if (n == 13) at += n;
    }
    assert(at == size && integers == 10);
    return size;
}

static void rsa(Word ctx) {
    static uint8_t doc[4096], bytes[512];
    Buffer msg = TEXT("sample"), out = {bytes, 0, sizeof bytes};
    Word n = load(run == CHANGED ? "server/other-rsa2048.p8" : "server/alpha-rsa2048.p8", doc, sizeof doc);
    Word key = seal(ctx, doc, n, "sign(rs256)");
    sign(ctx, key, RS256, 256);
    ok(public_key(ctx, key, RS256, &out));
    include(&published, bytes, out.len);
    // The modulus follows a header of 9 bytes. Reducing by it needs -1/n mod 2^64.
    Word low = 0, inverse = 1;
    for (int i = 0; i < 8; i++) low = low << 8 | bytes[9 + 256 - 8 + i];
    for (int i = 0; i < 6; i++) inverse *= 2 - low * inverse;
    inverse = -inverse;
    include(&published, (uint8_t *)&inverse, 8);
    hirsel_core_secret_drop(ctx, key);

    // A changed last byte of qInv is refused when the key loads, and a composite q when the
    // public operation does not undo the private one.
    n = load(run == CHANGED ? "server/other-rsa2048.p8" : "server/alpha-rsa2048.p8", doc, sizeof doc);
    doc[n - 1] ^= 1;
    for (int composite = 0; composite < 2; composite++) {
        if (composite) n = load("server/composite-rsa2048.p8", doc, sizeof doc);
        key = seal(ctx, doc, n, "sign(rs256)");
        out.len = 0;
        refused(CALL(hirsel_core_secret_sign(ctx, key, RS256, LIVE, &msg, &out, 0)), 2);
        if (!composite) refused(public_key(ctx, key, RS256, &out), 2);
        hirsel_core_secret_drop(ctx, key);
    }
}

// The key schedule from the handshake's end on.
static void application(Word ctx, Word key, Buffer *transcript) {
    ok(CALL(hirsel_core_schedule_application(ctx, key, transcript, 0)));
    hirsel_core_media_drop(ctx, ok(CALL(hirsel_core_schedule_sealer(ctx, key, 2, 0, 0, 0))));
    ok(CALL(hirsel_core_schedule_key_update(ctx, key, 1, 0)));
    hirsel_core_secret_drop(ctx, ok(CALL(hirsel_core_tls_resumption_master(ctx, key, transcript, 0))));
}

// A run refuses to spend one shared secret twice, so each use has its own shares.
static void agreement(Word ctx, Word group, Word n) {
    static uint8_t points[2][97], tag[32];
    uint8_t hash[32] = {0};
    Buffer a = {points[0], 0, n}, b = {points[1], 0, n}, uses = TEXT("mac"), transcript = {hash, 32, 0};
    Buffer finished = {tag, 0, 32};
    for (int use = 0; use < 3; use++) {
        a.len = b.len = 0;
        Word left = ok(CALL(hirsel_core_secret_key_share(ctx, LIVE, group, &a, 0)));
        Word right = ok(CALL(hirsel_core_secret_key_share(ctx, LIVE, group, &b, 0)));
        publish(points[0], n);
        publish(points[1], n);
        // Encoding a point tells whether it is zero from the union of its 51-bit limbs.
        for (int i = 0; n == 32 && i < 2; i++) {
            Word limbs = 0;
            for (int bit = 0; bit < 255; bit++) limbs |= (Word)(points[i][bit / 8] >> bit % 8 & 1) << bit % 51;
            include(&published, (uint8_t *)&limbs, 8);
        }
        Buffer *args[] = {&b, &uses};
        if (use == 0) {
            Word key = ok(CALL(hirsel_core_schedule_tls13(ctx, 2, 0, 0, left, &b, &transcript, 0)));
            ok(CALL(hirsel_core_schedule_finished(ctx, key, 0, &transcript, &finished, 0)));
            publish(tag, 32);
            application(ctx, key, &transcript);
            hirsel_core_media_drop(ctx, key);
        } else if (use == 1) {
            hirsel_core_secret_drop(ctx, ok(CALL(hirsel_core_host_io(ctx, 237, left, args, 0, 0))));
        } else {
            memset(points[1], 0, n);
            refused(CALL(hirsel_core_host_io(ctx, 237, left, args, 0, 0)), 2);
        }
        hirsel_core_media_drop(ctx, right);
    }
}

static void x25519(Word ctx) { agreement(ctx, 0, 32); }
static void ecdh256(Word ctx) { agreement(ctx, 1, 65); }
static void ecdh384(Word ctx) { agreement(ctx, 2, 97); }

// The matrix seed ends the public key, and the private key holds a copy of the public one.
static void mlkem(Word ctx, uint8_t mode, Word k) {
    static uint8_t random[64], m[32], ek[1568], dk[3168], ct[1568], sent[32], got[32];
    Word open = 384 * k + 32, cipher = k == 3 ? 1088 : 1568;
    draw(random, 64);
    draw(m, 32);
    memset(ek, 0, sizeof ek);
    memset(dk, 0, sizeof dk);
    memset(ct, 0, sizeof ct);
    Buffer s = {random, 64, 64}, e = {ek, open, open}, d = {dk, 768 * k + 96, 768 * k + 96};
    Buffer msg = {m, 32, 32}, c = {ct, cipher, cipher}, tx = {sent, 32, 32}, rx = {got, 32, 32};
    Buffer *gen[] = {&s, &e, &d}, *enc[] = {&e, &msg, &c, &tx}, *dec[] = {&d, &c, &rx};
    assert(ok(CALL(hirsel_core_host_io(ctx, 234, 0, gen, mode, 0))) == 1);
    publish(ek, open);
    publish(dk + 384 * k, open + 32);
    assert(ok(CALL(hirsel_core_host_io(ctx, 234, 0, enc, mode + 1, 0))) == 1);
    publish(ct, cipher);
    // The second ciphertext is rejected, which only the holder of the key may learn.
    for (int i = 0; i < 2; i++) {
        assert(ok(CALL(hirsel_core_host_io(ctx, 234, 0, dec, mode + 2, 0))) == 1);
        VALGRIND_MAKE_MEM_DEFINED(got, 32);
        VALGRIND_MAKE_MEM_DEFINED(sent, 32);
        assert(!memcmp(got, sent, 32) == !i);
        ct[7] ^= 1;
    }
}

static void mlkem768(Word ctx) { mlkem(ctx, 0, 3); }

static void mlkem1024(Word ctx) {
    static uint8_t ek[1568], ct[1568], tag[48];
    uint8_t hash[48] = {0};
    Buffer a = {ek, 0, sizeof ek}, b = {ct, 0, sizeof ct}, transcript = {hash, 48, 0}, finished = {tag, 0, 48};
    mlkem(ctx, 3, 4);
    Word offer = ok(CALL(hirsel_core_secret_offer_client(ctx, 1, 4, &a, 0)));
    publish(ek, sizeof ek);
    Word reply = ok(CALL(hirsel_core_secret_answer_server(ctx, 1, &a, 4, &b, 0)));
    publish(ct, sizeof ct);
    Word input = ok(CALL(hirsel_core_secret_finish_client(ctx, offer, &b, 0)));
    Word client = ok(CALL(hirsel_core_schedule_tls13_pq(ctx, 2, 1, 0, input, &transcript, 0)));
    Word server = ok(CALL(hirsel_core_schedule_tls13_pq(ctx, 2, 1, 1, reply, &transcript, 0)));
    ok(CALL(hirsel_core_schedule_finished(ctx, client, 0, &transcript, &finished, 0)));
    publish(tag, 48);
    application(ctx, client, &transcript);
    hirsel_core_media_drop(ctx, client);
    hirsel_core_media_drop(ctx, server);
}

static void aead(Word ctx) {
    static const char *const uses[] = {"aead(chacha20-poly1305)", "aead(aes128-gcm)", "aead(aes256-gcm)"};
    static uint8_t raw[32], text[1000], sealed[1016], opened[1000], iv[12] = {1};
    static const Word sizes[] = {0, 16, 64, 127, 200};
    for (Word alg = 0; alg < 3; alg++) for (Word i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        Word n = sizes[i];
        draw(raw, 32);
        draw(text, sizeof text);
        Word key = seal(ctx, raw, alg == 1 ? 16 : 32, uses[alg]);
        Buffer nonce = {iv, 12, 0}, aad = TEXT("additional data"), src = {text, n, 0};
        Buffer out = {sealed, 0, sizeof sealed}, back = {opened, 0, sizeof opened};
        assert(ok(CALL(hirsel_core_secret_aead_seal(ctx, key, alg, 0, &nonce, 0, 0, &aad, &src, &out, 0))) == n + 16);
        publish(sealed, n + 16);
        key = narrowed(ctx, key, uses[alg]);
        assert(ok(CALL(hirsel_core_secret_aead_open(ctx, key, alg, 0, &nonce, 0, 0, &aad, &out, &back, 0))) == n);
        back.len = 0;
        sealed[n + (i & 1 ? 15 : 0)] ^= 1;
        refused(CALL(hirsel_core_secret_aead_open(ctx, key, alg, 0, &nonce, 0, 0, &aad, &out, &back, 0)), 3);
        assert(back.len == 0);
        for (Word j = 0; j < n; j++) assert(opened[j] == 0);
        hirsel_core_secret_drop(ctx, key);
    }
}

static void mac(Word ctx) {
    static uint8_t raw[200], tag[64];
    Buffer data = TEXT("message"), salt = TEXT("salt"), child = TEXT("mac");
    for (Word n = 32; n <= 200; n += 168) {
        draw(raw, n);
        Word key = seal(ctx, raw, n, "mac kdf");
        ok(CALL(hirsel_core_secret_hmac_sha256(ctx, key, &data, tag, 0)));
        publish(tag, 32);
        key = narrowed(ctx, key, "mac kdf");
        ok(CALL(hirsel_core_secret_hmac_sha512(ctx, key, &data, tag, 0)));
        publish(tag, 64);
        Word sha1[] = {(Word)&data, (Word)tag};
        ok(CALL(hirsel_core_host_io(ctx, 236, key, sha1, 1, 0)));
        publish(tag, 20);
        Word next = ok(CALL(hirsel_core_secret_derive_hkdf_sha256(ctx, key, &salt, &data, 100, &child, 0)));
        hirsel_core_secret_drop(ctx, next);
        hirsel_core_secret_drop(ctx, key);
    }
}

// AES-CM with HMAC-SHA1-80 over every payload length up to 200. The expected value is the
// FNV-1a of those packets from OpenSSL's AES-128-CTR and HMAC-SHA1 with the RFC 3711 key
// derivation. Under Valgrind SHA-1 runs without the CPU's instructions.
static void srtp(Word ctx) {
    static uint8_t raw[30], wire[222], back[200];
    uint8_t roc[4] = {0};
    Word hash = 0xcbf29ce484222325u, handles[2], ends[2];
    Buffer extra = {roc, 4, 0};
    for (Word i = 0; i < 2; i++) {
        for (Word k = 0; k < 30; k++) raw[k] = k * 7 + 1;
        secret(raw, 30);
        Word key = seal(ctx, raw, 30, i ? "srtp_import(receive)" : "srtp_import(send)");
        handles[i] = ok(CALL(hirsel_core_schedule_import_srtp(ctx, 0, key, 0)));
    }
    ends[0] = ok(CALL(hirsel_core_schedule_sealer(ctx, handles[0], 3, 0xcafebabe, 0, 0)));
    ends[1] = ok(CALL(hirsel_core_schedule_opener(ctx, handles[1], 3, 0)));
    for (Word n = 0; n <= 200; n++) {
        for (Word i = 0; i < 12 + n; i++) wire[i] = i * 167 + n;
        Buffer packet = {wire, 12 + n, sizeof wire}, out = {back, 0, sizeof back};
        if (n % 25) ok(hirsel_core_packet_seal(ctx, ends[0], n, &packet, 0, 12, &extra, 0));
        else ok(CALL(hirsel_core_packet_seal(ctx, ends[0], n, &packet, 0, 12, &extra, 0)));
        assert(packet.len == n + 22);
        publish(wire + 12, n + 10);
        for (Word i = 0; i < n + 22; i++) hash = (hash ^ wire[i]) * 0x100000001b3;
        if (n % 25) continue;
        ok(CALL(hirsel_core_packet_open_into(ctx, ends[1], 0xcafebabe, n, &packet, 0, 12, &extra, &out, 0)));
        VALGRIND_MAKE_MEM_DEFINED(back, sizeof back);
        for (Word i = 0; i < n; i++) assert(back[i] == (uint8_t)((i + 12) * 167 + n));
        wire[n + 21] ^= 1;
        out.len = 0;
        refused(CALL(hirsel_core_packet_open_into(ctx, ends[1], 0xcafebabe, n, &packet, 0, 12, &extra, &out, 0)), 4);
    }
    if (hash != 0xa6eb88a9cb48bda6) fprintf(stderr, "srtp: packets hash to %lx\n", hash);
    assert(hash == 0xa6eb88a9cb48bda6);
    for (Word i = 0; i < 2; i++) hirsel_core_media_drop(ctx, ends[i]), hirsel_core_media_drop(ctx, handles[i]);
}

// Mix the key with public bytes through scratch into one child and 32 disclosed bytes.
static uint8_t blend(const View *v) {
    for (Word i = 0; i < 32; i++) {
        v[4].data[i] = v[0].data[i] ^ v[0].data[31 - i] ^ v[2].data[i];
        v[5].data[i] = v[4].data[i] + v[0].data[i];
        v[5].data[i + 32] = v[4].data[i] * 3 + v[0].data[31 - i];
    }
    return v[3].len != 0;
}

#define BLEND "kernel(a@1/m.blend)"
static const char *same_right;
static const Input keys[] = {{.len = 32}, {.len = 32}};
static const Input open_keys[] = {{.len = ANY}, {.len = ANY}};
static const Output child[] = {{.len = 32, .parents = 1}};
static Row rows[] = {
    {.version = 3, .inputs = 1, .outputs = 1, .updated = NONE, .depth = ROOMY, .scratch = 32, .disclosed = 32, .stage = 64,
     .steps = 1, .name = BLEND, .name_len = sizeof BLEND - 1, .entry = blend, .input = keys, .output = child},
    {.version = 3, .inputs = 2, .updated = NONE, .disclosed = 1, .stage = 1, .steps = 1, .name = "",
     .name_len = 1, .input = open_keys}
};
static const Table table = {2, rows};

static void protected(Word ctx) {
    static uint8_t raw[32];
    struct { Word id; uint8_t mixed[32]; } out;
    draw(raw, 32);
    Word key = seal(ctx, raw, 32, "mac " BLEND);
    Operands o = {.a = "thirty-two bytes that are public", .a_len = 32, .uses = "mac", .uses_len = 3};
    Word call[] = {(Word)&rows[0], (Word)&key, (Word)&o, (Word)&out};
    ok(CALL(hirsel_core_host_io(ctx, 254, 0, call, 0, 0)));
    publish(out.mixed, 32);
    hirsel_core_secret_drop(ctx, out.id);
    o.b = "fail";
    o.b_len = 4;
    assert(CALL(hirsel_core_host_io(ctx, 254, 0, call, 0, 0)).status == 1);
    hirsel_core_secret_drop(ctx, key);
}

// The secret fn of a compiled program, on a value and itself, then on another.
static void compare(Word ctx) {
    static uint8_t raw[2][32];
    draw(raw[0], 32);
    draw(raw[1], 32);
    Word value = seal(ctx, raw[0], 32, same_right);
    for (int other = 0; other < 2; other++) {
        uint8_t same = 7;
        Word reference = seal(ctx, raw[other], 32, same_right), pair[] = {value, reference};
        Operands none = {0};
        Word call[] = {(Word)&rows[1], (Word)pair, (Word)&none, (Word)&same};
        ok(CALL(hirsel_core_host_io(ctx, 254, 0, call, 0, 0)));
        publish(&same, 1);
        assert(same == !other);
        hirsel_core_secret_drop(ctx, reference);
    }
    hirsel_core_secret_drop(ctx, value);
}

// One line, then one field of a frame, from standard input.
static void capture(Word ctx) {
    static const char frame[5][32] = {"password=", "user=", "\n", "\n", "\n"};
    static uint8_t raw[32], facts[1048];
    int ends[2];
    assert(!pipe(ends) && dup2(ends[0], 0) == 0 && !close(ends[0]));
    for (int framed = 0; framed < 2; framed++) {
        draw(raw, 32);
        VALGRIND_MAKE_MEM_DEFINED(raw, 32);
        for (int i = 0; i < 32; i++) raw[i] |= 128;
        include(&secrets, raw, 32);
        if (framed) assert(write(ends[1], "user=u\npassword=", 16) == 16);
        assert(write(ends[1], raw, 32) == 32 && write(ends[1], "\n\n", 1 + framed) == 1 + framed);
        Word words[] = {framed ? (Word)frame : 0, framed ? sizeof frame : 0, (Word)"mac", 3, (Word)facts, 0, 0, 0};
        ok(CALL(hirsel_core_host_io(ctx, 254, 7, words, 9, 0)));
        Word id;
        memcpy(&id, facts, 8);
        assert(facts[8] == 1);
        hirsel_core_secret_drop(ctx, id);
    }
    close(ends[1]);
}

static const struct { const char *name; void (*run)(Word); } operations[] = {
    {"rsa", rsa}, {"ed25519", ed25519}, {"p256", p256}, {"mldsa65", mldsa65}, {"x25519", x25519},
    {"ecdh p256", ecdh256}, {"ecdh p384", ecdh384}, {"mlkem768", mlkem768}, {"mlkem1024", mlkem1024},
    {"aead", aead}, {"mac", mac}, {"srtp", srtp}, {"protected", protected}, {"compare", compare}, {"capture", capture}
};

static size_t chosen;
static Word leaving;

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)out;
    config = cfg;
    operations[chosen].run(ctx);
    // The generator's keys, which only the run itself knows.
    if (leaving) include(&secrets, (void *)((leaving = ctx) + 240), 80);
    return 0;
}

static void start(void) {
    memset(&secrets, 0, sizeof secrets);
    memset(&published, 0, sizeof published);
    calls = 0;
    seed = run == CHANGED ? 77 : 5;
}

static __attribute__((noinline)) Outcome spill(const uint8_t *p, Word mask) {
    volatile Word frame[4];
    for (int i = 0; i < 4; i++) frame[i] = ((const Word *)p)[i] ^ mask;
    (void)frame;
    return (Outcome){0};
}

// The search must find a secret left on the stack, and the comparison one that was masked.
static void control(void) {
    static uint8_t raw[32];
    operation = "control";
    for (Word mask = 0; mask < 2; mask++) for (run = 0; run < RUNS; run++) {
        start();
        draw(raw, 32);
        CALL(spill(raw, mask * 0x5a5a5a5a5a5a5a5a));
        assert(!!inspect() == (!mask || run == CHANGED));
    }
}

// Mask bit 58 marks a process that exits after the run, so the run leaves mappings behind.
// None may hold a secret. The child's own copies are in its image, not in those mappings.
static void departure(Word *input, Word names) {
    fflush(NULL);
    pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        extern char __bss_start, _end;
        input[5] |= (Word)1 << 58;
        leaving = 1;
        start();
        assert(!hirsel_core_os_run(input, names, exercise));
        FILE *maps = fopen("/proc/self/maps", "r");
        assert(maps);
        char line[512];
        Word low, high, inode, searched = 0;
        while (fgets(line, sizeof line, maps)) {
            int named = 0;
            if (sscanf(line, "%lx-%lx rw-p %*x %*s %lu %n", &low, &high, &inode, &named) != 3 || inode || line[named]) continue;
            if (low < (Word)&_end && high > (Word)&__bss_start) continue;
            searched |= low <= leaving && leaving < high;
            Word hit = lingering((void *)low, high - low);
            if (hit) fprintf(stderr, "%s, portable %d: a secret %lu bytes into a mapping left at exit\n", operation, portable, hit - 1);
            residues += hit != 0;
        }
        _exit(!searched || residues);
    }
    int status;
    assert(waitpid(child, &status, 0) == child);
    residues += status != 0;
}

int main(int argc, char **argv) {
    assert(argc == 3);
    same_right = argv[2];
    rows[1].name = same_right, rows[1].name_len = strlen(same_right);
    rows[1].entry = shipped(argv[1], same_right, &rows[1].depth);
    int runs = RUNNING_ON_VALGRIND ? 1 : RUNS;
    if (runs == RUNS) control();
    for (portable = 0; portable < 2; portable++) for (chosen = 0; chosen < sizeof operations / sizeof *operations; chosen++)
        for (run = 0; run < runs; run++) {
            Word params[][2] = {{3, 0}, {6, 0}}, names[] = {(Word)"random", 6, (Word)"stdin", 5};
            Word input[40] = {4194304, [5] = 8 | 1 << 6 | (Word)1 << 59, [7] = (Word)params, [8] = 2,
                              [31] = (Word)&table};
            operation = operations[chosen].name;
            VALGRIND_PRINTF("%s, AES mode %lu, field mode %lu\n", operation, __wrap_hirsel_core_aes_mode(), __wrap_hirsel_core_field_mode());
            start();
            assert(!hirsel_core_os_run(input, (Word)names, exercise));
            if (runs == RUNS) residues += inspect();
            if (runs == RUNS && run == FIRST) departure(input, (Word)names);
        }
    assert(frees && !residues);
    puts("Secrets stay out of branches, addresses, dead frames, freed blocks and mappings left at exit");
}

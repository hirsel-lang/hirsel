// Differential fuzzing of the RSA signer against OpenSSL 3.5.5 and, when given, ring.
//   rsa_fuzz SEED ROUNDS [RING]    ROUNDS of CASES cases, from SEED, SEED + 1, ...
//   rsa_fuzz SEED =CASE [RING]     one case again
// A case draws every key, mutation, salt and blinding value from its seed and number. The
// signer must accept exactly the documents that OpenSSL accepts and no rule in `strict`
// refuses. `loose` names what it accepts and OpenSSL does not.
#define _GNU_SOURCE
#define OPENSSL_SUPPRESS_DEPRECATED
#include "tls_api.h"
#include <openssl/evp.h>
#include <openssl/rand.h>
#include <openssl/rsa.h>
#include <openssl/x509.h>
#include <sched.h>
#include <stdbool.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/wait.h>
#include <unistd.h>

#if OPENSSL_VERSION_NUMBER != 0x30500050L
#error "this check compares with OpenSSL 3.5.5"
#endif

enum { CASES = 6000, DOC = 8192, KEY = 1824, SIGN = 2, LIVE = 4 };

extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
// Local functions of the runtime object, which the build makes visible in a test copy.
extern bool rsa_load(const uint8_t *, Word, uint8_t *);
extern bool rsa_sign(const uint8_t *, Word, const uint8_t *, Word, uint8_t *);
extern bool rsa_private(const uint8_t *, const uint8_t *, uint8_t *);
extern bool rsa_verify(const uint8_t *, Word, bool, const uint8_t *, Word, const uint8_t *, Word);

enum { VALID, RAW, TAMPER, EXPONENT, SIZE, UNBALANCED, STRUCTURED, COMPOSITE, MULTIPRIME, HEADER, DEFECT, MUTATION, CATEGORIES };
static const char *const category[] = {
    "valid key", "raw private operation", "inconsistent component", "public exponent", "modulus size",
    "unbalanced primes", "structured primes", "composite factor", "three primes", "PKCS#8 header",
    "DER defect", "byte mutation"
};
static const uint8_t schedule[] = {
    VALID, TAMPER, EXPONENT, MUTATION, VALID, SIZE, HEADER, TAMPER, DEFECT, VALID, STRUCTURED, MUTATION,
    RAW, UNBALANCED, TAMPER, EXPONENT, VALID, COMPOSITE, DEFECT, MUTATION, VALID, HEADER, TAMPER, MULTIPRIME
};

enum { NONE, MODULUS, PUBLIC, PRIVATE, WIDTH, POWER, LENGTH, VERSION, ALGORITHM, ENCODING, RULES };
static const char *const strict[] = {
    "", "modulus outside 2048 to 4096 bits", "e below 3 or above 2^33", "d not below n",
    "prime wider than half the modulus", "prime = 1 modulo 2^64", "document above 2560 bytes",
    "PKCS#8 or RSA version above 0", "algorithm other than rsaEncryption with NULL", "not the DER of the key"
};
enum { PRIMALITY, ATTRIBUTES, LOOSE };
static const char *const loose[] = {"composite factor whose signature verifies", "contents of PKCS#8 attributes"};

typedef struct {
    Word cases[CATEGORIES], accepted[CATEGORIES], refused[CATEGORIES], rule[CATEGORIES][RULES], loose[CATEGORIES][LOOSE];
    Word order[2], portable, pss[3], ring_same, ring_only, ring_refused, current;
} Counts;

enum { PLAIN, LOW, TWOS, FAKE };
// Primes for each round: width in bits, shape, trailing zero bits of p - 1 for TWOS, count.
static const struct { int bits, kind, arg, count; } wanted[] = {
    {2052, PLAIN, 0, 2}, {2049, PLAIN, 0, 2}, {2048, PLAIN, 0, 8}, {2047, PLAIN, 0, 2}, {2016, PLAIN, 0, 2},
    {1537, PLAIN, 0, 2}, {1536, PLAIN, 0, 10}, {1535, PLAIN, 0, 2}, {1280, PLAIN, 0, 2}, {1152, PLAIN, 0, 2},
    {1028, PLAIN, 0, 3}, {1025, PLAIN, 0, 3}, {1024, PLAIN, 0, 16}, {1023, PLAIN, 0, 3}, {1020, PLAIN, 0, 2},
    {768, PLAIN, 0, 3}, {512, PLAIN, 0, 6}, {1024, LOW, 0, 3}, {1025, LOW, 0, 3},
    {1024, TWOS, 31, 1}, {1024, TWOS, 32, 1}, {1024, TWOS, 62, 1}, {1024, TWOS, 63, 1},
    {1024, TWOS, 64, 1}, {1024, TWOS, 65, 1}, {1024, TWOS, 200, 1}, {1024, FAKE, 0, 4}
};
enum { SHAPES = sizeof wanted / sizeof *wanted, POOL = 128 };
typedef struct { int bits, kind; Word e; uint8_t byte[264]; } Prime;

typedef struct { Prime pool[POOL]; Counts counts[]; } Shared;

static Shared *shared;
static BIGNUM *prime[POOL];
static int primes;
static BN_CTX *bn;
static uint64_t state, seed;
static Word number_of;
static int kind_of, ring_in = -1, ring_out = -1;
static bool portable, trust_primes;

static uint64_t next(void) {
    uint64_t z = state += 0x9e3779b97f4a7c15;
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9;
    z = (z ^ (z >> 27)) * 0x94d049bb133111eb;
    return z ^ (z >> 31);
}

static Word below(Word n) { return next() % n; }

static void fill(uint8_t *p, Word n) { for (Word i = 0; i < n; i++) p[i] = next(); }

static int bytes(unsigned char *p, int n) {
    fill(p, n);
    return 1;
}

static int status(void) { return 1; }
static const RAND_METHOD seeded = {.bytes = bytes, .pseudorand = bytes, .status = status};

// These replace the weakened runtime definitions, so that a seed also fixes the signer's
// salts and blinding and the two field interpreters both run.
Word hirsel_core_host_getrandom(uint8_t *p, Word n, Word flags) {
    (void)flags;
    fill(p, n);
    return n;
}

#ifdef __x86_64__
Word hirsel_core_field_mode(void) {
    return !portable && __builtin_cpu_supports("bmi2") && __builtin_cpu_supports("adx");
}
#endif

static const char *program, *ring_path;

static void repro(const char *one, Word n) {
    fprintf(stderr, "  repro: %s %lu %s%lu%s%s\n", program, seed, one, n, ring_path ? " " : "", ring_path ? ring_path : "");
}

static _Noreturn void fail(const char *why) {
    fprintf(stderr, "RSA fuzz failure: seed=%lu case=%lu (%s): %s\n", seed, number_of, category[kind_of], why);
    repro("=", number_of);
    _exit(1);
}

#define must(x) do { if (!(x)) fail(#x); } while (0)

extern int __real_BN_check_prime(const BIGNUM *, BN_CTX *, BN_GENCB *);
int __wrap_BN_check_prime(const BIGNUM *n, BN_CTX *ctx, BN_GENCB *cb) {
    if (trust_primes) return 1;
    for (int i = 0; i < primes; i++)
        if (shared->pool[i].kind != FAKE && !BN_cmp(n, prime[i])) return 1;
    return __real_BN_check_prime(n, ctx, cb);
}

static BIGNUM *big(void) {
    BIGNUM *n = BN_new();
    must(n);
    return n;
}

static void random_bits(BIGNUM *to, int bits) { must(BN_rand(to, bits, BN_RAND_TOP_ONE, BN_RAND_BOTTOM_ANY)); }

static void less_one(BIGNUM *to, const BIGNUM *from) { must(BN_sub(to, from, BN_value_one())); }

// The zero bits that end p - 1.
static int trailing(const BIGNUM *p) {
    int n = 1;
    while (!BN_is_bit_set(p, n)) n++;
    return n;
}

static Word gcd(Word a, Word b) {
    while (b) {
        Word r = a % b;
        a = b;
        b = r;
    }
    return a;
}

// A composite p = ab for which a^(e dP) = a modulo p all the same: a = 2gx + 1 and
// b = 2gy + 1 leave lcm(a - 1, b - 1) dividing a small multiple of p - 1.
static bool fake(Prime *out, BIGNUM *p) {
    BIGNUM *g = big(), *a[2] = {big(), big()}, *t = big(), *m = big();
    Word x[2] = {0};
    int found = 0;
    must(BN_rand(g, 505, BN_RAND_TOP_TWO, BN_RAND_BOTTOM_ANY));
    for (Word i = 60; i < 128 && found < 2; i++) {
        must(BN_copy(a[found], g) && BN_mul_word(a[found], 2 * i) && BN_add_word(a[found], 1));
        if (__real_BN_check_prime(a[found], bn, NULL) == 1) x[found++] = i;
    }
    bool ok = found == 2 && BN_mul(p, a[0], a[1], bn) && BN_num_bits(p) == 1024 && BN_is_bit_set(p, 1022);
    Word both = ok ? x[0] / gcd(x[0], x[1]) * x[1] : 0;
    Word rest = ok ? both / gcd(both, (2 * BN_mod_word(g, both) * x[0] % both * x[1] + x[0] + x[1]) % both) : 0;
    ok = ok && rest < 2000;
    for (Word i = 0; ok && !out->e; i++) {
        Word e = (next() >> 31) | 1;
        less_one(t, p);
        must(BN_set_word(m, e));
        if (e < 3 || !BN_mod_inverse(t, t, m, bn)) continue;
        if ((e - BN_get_word(t)) % rest == 0) out->e = e;
    }
    BN_free(g);
    BN_free(a[0]);
    BN_free(a[1]);
    BN_free(t);
    BN_free(m);
    return ok;
}

static void make_prime(int at, int shape) {
    Prime *out = &shared->pool[at];
    int bits = wanted[shape].bits, twos = wanted[shape].arg;
    BIGNUM *p = big();
    state = seed * 0x10001 + at + 0x5000000000;
    *out = (Prime){.bits = bits, .kind = wanted[shape].kind};
    if (out->kind == PLAIN) must(BN_generate_prime_ex(p, bits, 0, NULL, NULL, NULL));
    if (out->kind == FAKE) while (!fake(out, p));
    if (out->kind == LOW || out->kind == TWOS) do {
        if (out->kind == LOW) {
            must(BN_rand(p, bits - 4, BN_RAND_TOP_ANY, BN_RAND_BOTTOM_ODD) && BN_set_bit(p, bits - 1));
        } else {
            must(BN_rand(p, bits - twos, BN_RAND_TOP_TWO, BN_RAND_BOTTOM_ODD) && BN_lshift(p, p, twos) && BN_add_word(p, 1));
        }
    } while (__real_BN_check_prime(p, bn, NULL) != 1);
    must(BN_num_bits(p) == bits && BN_bn2binpad(p, out->byte, sizeof out->byte) > 0);
    BN_free(p);
}

static int choose(int bits, int kind) {
    int hit = -1, seen = 0;
    for (int i = 0; i < primes; i++)
        if (shared->pool[i].bits == bits && shared->pool[i].kind == kind && below(++seen) == 0) hit = i;
    must(hit >= 0);
    return hit;
}

enum { N, E, D, P, Q, DP, DQ, QI, FIELDS };
typedef struct { BIGNUM *v[FIELDS]; } Key;

static Key blank(void) {
    Key k;
    for (int i = 0; i < FIELDS; i++) k.v[i] = big();
    return k;
}

static void drop(Key *k) { for (int i = 0; i < FIELDS; i++) BN_free(k->v[i]); }

// Everything else from p, q and e. False when e has no inverse.
static bool derive(Key *k) {
    BIGNUM *a = big(), *b = big(), *m = big(), *g = big();
    less_one(a, k->v[P]);
    less_one(b, k->v[Q]);
    must(BN_mul(k->v[N], k->v[P], k->v[Q], bn) && BN_mul(m, a, b, bn));
    // The exponent modulo (p - 1)(q - 1), modulo their least common multiple, or above it.
    int style = below(3);
    if (style) must(BN_gcd(g, a, b, bn) && BN_div(m, NULL, m, g, bn));
    bool ok = BN_mod_inverse(k->v[D], k->v[E], m, bn) != NULL;
    if (ok && style == 2 && BN_add(g, k->v[D], m) && BN_cmp(g, k->v[N]) < 0) must(BN_copy(k->v[D], g));
    ok = ok && BN_mod(k->v[DP], k->v[D], a, bn) && BN_mod(k->v[DQ], k->v[D], b, bn);
    if (ok && !BN_mod_inverse(k->v[QI], k->v[Q], k->v[P], bn)) must(BN_set_word(k->v[QI], 1));
    BN_free(a);
    BN_free(b);
    BN_free(m);
    BN_free(g);
    return ok;
}

static Word exponent(void) {
    static const Word common[] = {3, 5, 17, 257, 65537, 65537, 65537, 0xffffffff, 0x100000001, 0x1ffffffff};
    return below(4) ? common[below(sizeof common / sizeof *common)] : (next() >> (31 + below(30))) | 3;
}

static void build(Key *k, int p, int q) {
    if (below(2)) {
        int t = p;
        p = q;
        q = t;
    }
    must(BN_copy(k->v[P], prime[p]) && BN_copy(k->v[Q], prime[q]));
    do must(BN_set_word(k->v[E], shared->pool[p].e + shared->pool[q].e ? shared->pool[p].e + shared->pool[q].e : exponent()));
    while (!derive(k) && !(shared->pool[p].e + shared->pool[q].e && below(2)));
}

static void pair(Key *k, int a, int b, int kind) {
    int p = choose(a, kind), q;
    do q = choose(b, kind); while (q == p);
    build(k, p, q);
}

static void valid(Key *k) {
    static const int odd[][2] = {{1025, 1024}, {1025, 1025}, {1028, 1028}, {1152, 1152}, {1280, 1280},
                                 {1536, 1535}, {1537, 1536}, {2016, 2016}, {2048, 2047}};
    int pick = below(20);
    if (pick < 9) pair(k, 1024, 1024, PLAIN);
    else if (pick < 14) pair(k, 1536, 1536, PLAIN);
    else if (pick < 17) pair(k, 2048, 2048, PLAIN);
    else if (pick == 17) pair(k, 1025, 1025, LOW);
    else {
        int i = below(sizeof odd / sizeof *odd);
        pair(k, odd[i][0], odd[i][1], PLAIN);
    }
}

// A DER writer that can spoil one of the values it writes.
enum { LONG = 1, INDEFINITE, PAD, STRIP, INSIDE, AFTER, TAG, EMPTY, SHORT, OVER, WIDE, DEFECTS };
typedef struct {
    int slot, at, defect, version, rsa_version, algorithm, tail;
    Word pad;
    BIGNUM *third[3];
} Shape;

static Word tlv(Shape *s, uint8_t *out, int tag, const uint8_t *body, Word n) {
    static uint8_t copy[DOC];
    int defect = s->slot++ == s->at ? s->defect : 0;
    uint8_t *o = out;
    must(n + 8 < DOC);
    memcpy(copy, body, n);
    if (defect == PAD) {
        memmove(copy + 1, copy, n++);
        copy[0] = 0;
    }
    if (defect == STRIP && n > 1 && !copy[0]) memmove(copy, copy + 1, --n);
    if (defect == INSIDE) copy[n++] = next();
    if (defect == EMPTY) n = 0;
    Word len = n - (defect == SHORT && n) + (defect == OVER);
    int wide = len < 128 ? 0 : len < 256 ? 1 : 2;
    if (defect == LONG) wide++;
    if (defect == WIDE) wide = 4 + below(4);
    *o++ = tag ^ (defect == TAG ? 1 << below(8) : 0) ^ (defect == INDEFINITE && tag == 4 ? 0x20 : 0);
    if (defect == INDEFINITE) *o++ = 0x80;
    else if (!wide) *o++ = len;
    else {
        *o++ = 0x80 | wide;
        for (int i = wide - 1; i >= 0; i--) *o++ = i < 8 ? len >> (8 * i) : 0;
    }
    memcpy(o, copy, n);
    o += n;
    if (defect == INDEFINITE) {
        *o++ = 0;
        *o++ = 0;
    }
    if (defect == AFTER) *o++ = next();
    return o - out;
}

static Word integer(Shape *s, uint8_t *out, const BIGNUM *v) {
    uint8_t body[2100] = {0};
    Word n = BN_num_bytes(v);
    must(n < sizeof body - 1);
    BN_bn2bin(v, body + 1);
    bool lead = !n || body[1] >> 7;
    return tlv(s, out, 2, body + !lead, n + lead);
}

static Word small(Shape *s, uint8_t *out, int value) {
    uint8_t byte = value;
    return tlv(s, out, 2, &byte, 1);
}

enum { RSA_NULL, RSA_BARE, RSA_SEQUENCE, PSS_BARE, PSS_NULL, OAEP_NULL, EC_NULL, ALGORITHMS };
enum { NO_TAIL, EMPTY_TAIL, ONE_ATTRIBUTE, GARBAGE_TAIL, PUBLIC_TAIL, WRONG_TAIL, TAILS };

static Word algorithm(Shape *s, uint8_t *out) {
    static const uint8_t oids[][11] = {
        {9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 1}, {9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 10},
        {9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 7}, {7, 0x2a, 0x86, 0x48, 0xce, 0x3d, 2, 1}
    };
    int a = s->algorithm, oid = a <= RSA_SEQUENCE ? 0 : a <= PSS_NULL ? 1 : a == OAEP_NULL ? 2 : 3;
    uint8_t body[64];
    Word n = tlv(s, body, 6, oids[oid] + 1, oids[oid][0]);
    if (a != RSA_BARE && a != PSS_BARE) n += tlv(s, body + n, a == RSA_SEQUENCE ? 0x30 : 5, body, 0);
    return tlv(s, out, 0x30, body, n);
}

static Word tail(Shape *s, uint8_t *out) {
    static const uint8_t oid[] = {6, 3, 0x55, 4, 3};
    uint8_t body[DOC], next_body[DOC];
    Word n = s->pad;
    Shape plain = {.at = -1};
    fill(body, n);
    if (s->tail == EMPTY_TAIL) n = 0;
    if (s->tail == ONE_ATTRIBUTE) {
        n = tlv(&plain, next_body, 4, body, n);
        n = tlv(&plain, body, 0x31, next_body, n);
        memcpy(next_body, oid, sizeof oid);
        memcpy(next_body + sizeof oid, body, n);
        n = tlv(&plain, body, 0x30, next_body, n + sizeof oid);
    }
    return s->tail == NO_TAIL ? 0 : tlv(s, out, s->tail == PUBLIC_TAIL ? 0x81 : s->tail == WRONG_TAIL ? 0xa2 : 0xa0, body, n);
}

static Word pkcs1(Shape *s, const Key *k, uint8_t *out) {
    uint8_t body[DOC], other[DOC];
    Word n = small(s, body, s->rsa_version);
    for (int i = 0; i < FIELDS; i++) n += integer(s, body + n, k->v[i]);
    if (s->third[0]) {
        Word m = 0;
        for (int i = 0; i < 3; i++) m += integer(s, other + m, s->third[i]);
        uint8_t info[DOC];
        m = tlv(s, info, 0x30, other, m);
        n += tlv(s, body + n, 0x30, info, m);
    }
    return tlv(s, out, 0x30, body, n);
}

static Word pkcs8(Shape *s, const Key *k, uint8_t *out) {
    uint8_t body[DOC], inner[DOC];
    Word m = pkcs1(s, k, inner), n = small(s, body, s->version);
    n += algorithm(s, body + n);
    n += tlv(s, body + n, 4, inner, m);
    n += tail(s, body + n);
    return tlv(s, out, 0x30, body, n);
}

typedef struct { int rule; EVP_PKEY *key; uint8_t public[1100]; Word size; } Reference;

// Whether a document is the DER encoding of the values OpenSSL read, with at most a [0] after.
static bool exact(const uint8_t *doc, Word n, const RSA *rsa) {
    const Key k = {{(void *)RSA_get0_n(rsa), (void *)RSA_get0_e(rsa), (void *)RSA_get0_d(rsa), (void *)RSA_get0_p(rsa),
                    (void *)RSA_get0_q(rsa), (void *)RSA_get0_dmp1(rsa), (void *)RSA_get0_dmq1(rsa), (void *)RSA_get0_iqmp(rsa)}};
    Shape s = {.at = -1};
    uint8_t out[DOC];
    Word m = pkcs8(&s, &k, out);
    // Both start with 30 82 and a two-byte length: an accepted key is far above 256 bytes.
    if (n < m || n > 0xffff || doc[0] != 0x30 || doc[1] != 0x82 || (Word)doc[2] << 8 != ((n - 4) & 0xff00)
        || doc[3] != ((n - 4) & 0xff) || memcmp(doc + 4, out + 4, m - 4)) return false;
    if (n == m) return true;
    s = (Shape){.at = -1};
    Word left = n - m, head = left < 130 ? 2 : left < 259 ? 3 : 4;
    uint8_t want[DOC];
    if (left < head) return false;
    return tlv(&s, want, 0xa0, doc + m + head, left - head) == left && !memcmp(want, doc + m, left);
}

static int first_rule(const uint8_t *doc, Word n, PKCS8_PRIV_KEY_INFO *info, EVP_PKEY *key) {
    const RSA *rsa = EVP_PKEY_get0_RSA(key);
    const uint8_t *at = doc;
    const ASN1_OBJECT *oid;
    const X509_ALGOR *alg;
    int type;
    must(rsa);
    ASN1_SEQUENCE_ANY *top = d2i_ASN1_SEQUENCE_ANY(NULL, &at, n);
    must(top && sk_ASN1_TYPE_value(top, 0)->type == V_ASN1_INTEGER);
    long version = ASN1_INTEGER_get(sk_ASN1_TYPE_value(top, 0)->value.integer);
    sk_ASN1_TYPE_pop_free(top, ASN1_TYPE_free);
    must(PKCS8_pkey_get0(&oid, NULL, NULL, &alg, info));
    X509_ALGOR_get0(NULL, &type, NULL, alg);
    if (version || RSA_get_version((RSA *)rsa)) return VERSION;
    if (OBJ_obj2nid(oid) != NID_rsaEncryption || type != V_ASN1_NULL) return ALGORITHM;
    int bits = BN_num_bits(RSA_get0_n(rsa)), half = (bits + 1) / 2;
    if (bits < 2048 || bits > 4096) return MODULUS;
    if (BN_num_bits(RSA_get0_e(rsa)) > 33 || BN_get_word(RSA_get0_e(rsa)) < 3) return PUBLIC;
    if (BN_cmp(RSA_get0_d(rsa), RSA_get0_n(rsa)) >= 0) return PRIVATE;
    if (BN_num_bits(RSA_get0_p(rsa)) > half || BN_num_bits(RSA_get0_q(rsa)) > half) return WIDTH;
    const BIGNUM *both[] = {RSA_get0_p(rsa), RSA_get0_q(rsa)};
    for (int i = 0; i < 2; i++) {
        if (trailing(both[i]) >= 64) return POWER;
    }
    if (!exact(doc, n, rsa)) return ENCODING;
    return n > 2560 ? LENGTH : NONE;
}

// OpenSSL's decision and, when it accepts, the first strict rule that refuses.
static bool reference(const uint8_t *doc, Word n, Reference *r) {
    const uint8_t *at = doc;
    PKCS8_PRIV_KEY_INFO *info = d2i_PKCS8_PRIV_KEY_INFO(NULL, &at, n);
    EVP_PKEY *key = info ? EVP_PKCS82PKEY(info) : NULL;
    EVP_PKEY_CTX *ctx = NULL;
    *r = (Reference){0};
    if (key && (EVP_PKEY_get_base_id(key) == EVP_PKEY_RSA || EVP_PKEY_get_base_id(key) == EVP_PKEY_RSA_PSS))
        must(ctx = EVP_PKEY_CTX_new(key, NULL));
    bool ok = ctx && EVP_PKEY_check(ctx) == 1;
    EVP_PKEY_CTX_free(ctx);
    if (ok) {
        r->rule = first_rule(doc, n, info, key);
        r->key = key;
    } else EVP_PKEY_free(key);
    PKCS8_PRIV_KEY_INFO_free(info);
    return ok;
}

static const EVP_MD *digest(int bits) { return bits == 256 ? EVP_sha256() : bits == 384 ? EVP_sha384() : EVP_sha512(); }

static void padding(EVP_PKEY_CTX *ctx, bool pss) {
    if (pss) must(EVP_PKEY_CTX_set_rsa_padding(ctx, RSA_PKCS1_PSS_PADDING) == 1
                  && EVP_PKEY_CTX_set_rsa_pss_saltlen(ctx, RSA_PSS_SALTLEN_DIGEST) == 1);
}

static bool peer_verifies(EVP_PKEY *key, bool pss, int hash, const uint8_t *msg, Word n, const uint8_t *sig, Word k) {
    EVP_MD_CTX *md = EVP_MD_CTX_new();
    EVP_PKEY_CTX *ctx;
    must(md && EVP_DigestVerifyInit(md, &ctx, digest(hash), NULL, key) == 1);
    padding(ctx, pss);
    bool ok = EVP_DigestVerify(md, sig, k, msg, n) == 1;
    EVP_MD_CTX_free(md);
    return ok;
}

static Word peer_signs(EVP_PKEY *key, bool pss, int hash, const uint8_t *msg, Word n, uint8_t *sig) {
    EVP_MD_CTX *md = EVP_MD_CTX_new();
    EVP_PKEY_CTX *ctx;
    size_t k = 1024;
    must(md && EVP_DigestSignInit(md, &ctx, digest(hash), NULL, key) == 1);
    padding(ctx, pss);
    must(EVP_DigestSign(md, sig, &k, msg, n) == 1);
    EVP_MD_CTX_free(md);
    return k;
}

static void whole(int fd, void *p, Word n, bool out) {
    for (Word i = 0; i < n;) {
        ssize_t got = out ? write(fd, (uint8_t *)p + i, n - i) : read(fd, (uint8_t *)p + i, n - i);
        must(got > 0);
        i += got;
    }
}

// The RS256 signature ring makes, or zero when it refuses the key.
static Word ring_signs(const uint8_t *doc, Word n, const uint8_t *msg, Word len, uint8_t *sig) {
    uint32_t head[] = {n, len}, k;
    whole(ring_out, head, sizeof head, true);
    whole(ring_out, (void *)doc, n, true);
    whole(ring_out, (void *)msg, len, true);
    whole(ring_in, &k, sizeof k, false);
    must(k <= 1024);
    whole(ring_in, sig, k, false);
    return k;
}

static void both_ways(const uint8_t *doc, Word n, EVP_PKEY *key, EVP_PKEY *public, const Buffer *der,
                      const uint8_t *msg, Word len, const uint8_t *signature, Word k, Counts *c) {
    uint8_t loaded[KEY], sig[1024], theirs[1024], hash[64];
    int size = 256 + 128 * below(3), at = below(8 * k);
    Word pub = der->len;
    must(rsa_load(doc, n, loaded) && rsa_sign(loaded, 0x802 + size / 128, msg, len, sig));
    must(peer_verifies(public, true, size, msg, len, sig, k));
    must(EVP_Digest(msg, len, hash, NULL, digest(size), NULL) == 1);
    must(rsa_verify(der->data, pub, true, hash, size / 8, sig, k));
    sig[at / 8] ^= 1 << at % 8;
    must(!rsa_verify(der->data, pub, true, hash, size / 8, sig, k) && !peer_verifies(public, true, size, msg, len, sig, k));
    c->pss[size / 128 - 2]++;
    if (key) {
        must(peer_signs(key, true, size, msg, len, theirs) == k && rsa_verify(der->data, pub, true, hash, size / 8, theirs, k));
        hash[below(size / 8)] ^= 1 << below(8);
        must(!rsa_verify(der->data, pub, true, hash, size / 8, theirs, k));
    }
    must(EVP_Digest(msg, len, hash, NULL, EVP_sha256(), NULL) == 1);
    must(rsa_verify(der->data, pub, false, hash, 32, signature, k));
    memcpy(sig, signature, k);
    sig[at / 8] ^= 1 << at % 8;
    must(!rsa_verify(der->data, pub, false, hash, 32, sig, k));
}

static void compare(Word ctx, const uint8_t *doc, Word n, Counts *c) {
    static const uint8_t use[] = "sign(rs256)";
    uint8_t msg[700], out[1024], public[1100], theirs[1024];
    Word len = below(8) ? below(200) : below(sizeof msg);
    fill(msg, len);
    Reference r;
    bool theirs_ok = reference(doc, n, &r);
    Buffer sealed = {(void *)doc, n, 0}, policy = {(void *)use, sizeof use - 1, 0}, text = {msg, len, 0};
    Buffer sig = {out, 0, sizeof out}, der = {public, 0, sizeof public};
    memset(out, 0x5a, sizeof out);
    memset(public, 0x5a, sizeof public);
    Outcome key = hirsel_core_secret_seal(ctx, &sealed, &policy, 0);
    must(!key.status && !key.error);
    Outcome signs = hirsel_core_secret_sign(ctx, key.value, SIGN, LIVE, &text, &sig, 0);
    Word args[] = {SIGN, (Word)&der};
    Outcome opens = hirsel_core_host_io(ctx, 227, key.value, args, 0, 0);
    hirsel_core_secret_drop(ctx, key.value);
    bool ok = !signs.status && !signs.error;
    if (!ok) {
        must(!signs.status && signs.error == 2 && !signs.value && !signs.written && !sig.len);
        for (Word i = 0; i < sizeof out; i++) must(out[i] == 0x5a);
    }
    Word k = sig.len, ring = ring_out < 0 ? 0 : ring_signs(doc, n, msg, len, theirs);
    if (ok) {
        must(!opens.status && !opens.error && opens.value == der.len && signs.value == k);
        const uint8_t *at = public;
        EVP_PKEY *pub = d2i_PublicKey(EVP_PKEY_RSA, NULL, &at, der.len);
        must(pub && at == public + der.len && k == (Word)EVP_PKEY_get_size(pub));
        for (Word i = k; i < sizeof out; i++) must(out[i] == 0x5a);
        must(peer_verifies(pub, false, 256, msg, len, out, k));
        if (theirs_ok) {
            uint8_t want[1100], *end = want;
            if (r.rule) fail(strict[r.rule]);
            must((Word)i2d_PublicKey(r.key, &end) == der.len && !memcmp(want, public, der.len));
            must(peer_signs(r.key, false, 256, msg, len, want) == k && !memcmp(want, out, k));
            c->accepted[kind_of]++;
        } else {
            Reference again;
            trust_primes = true;
            bool primality = reference(doc, n, &again) && !again.rule;
            trust_primes = false;
            EVP_PKEY_free(again.key);
            if (!primality) {
                uint8_t cut[DOC];
                Word stop = 26 + (doc[24] << 8 | doc[25]);
                must(stop < n && doc[stop] == 0xa0);
                memcpy(cut, doc, stop);
                cut[2] = (stop - 4) >> 8;
                cut[3] = stop - 4;
                must(reference(cut, stop, &again) && !again.rule);
                EVP_PKEY_free(again.key);
            }
            c->loose[kind_of][primality ? PRIMALITY : ATTRIBUTES]++;
        }
        both_ways(doc, n, theirs_ok ? r.key : NULL, pub, &der, msg, len, out, k, c);
        if (ring) must(ring == k && !memcmp(theirs, out, k));
        *(ring ? &c->ring_same : &c->ring_refused) += ring_out >= 0;
        EVP_PKEY_free(pub);
    } else {
        if (theirs_ok && !r.rule) fail("OpenSSL accepts this key and no strict rule refuses it");
        // A composite factor passes the checks of the components, so the key has a public half.
        if (opens.error) must(opens.error == 2 && !der.len && !rsa_load(doc, n, (uint8_t[KEY]){0}));
        else must(!theirs_ok);
        ++*(theirs_ok ? &c->rule[kind_of][r.rule] : &c->refused[kind_of]);
        c->ring_only += ring != 0;
        if (theirs_ok && ring) {
            uint8_t want[1100];
            if (EVP_PKEY_get_base_id(r.key) == EVP_PKEY_RSA)
                must(peer_signs(r.key, false, 256, msg, len, want) == ring && !memcmp(want, theirs, ring));
        }
    }
    if (theirs_ok) EVP_PKEY_free(r.key);
}

// The private operation on values that no padding produces, against m^d modulo n.
static void raw(const uint8_t *doc, Word n, const Key *k) {
    uint8_t key[KEY], in[512], out[512], want[512];
    BIGNUM *m = big(), *t = big();
    must(rsa_load(doc, n, key));
    int pick = below(7);
    must(BN_rand_range(m, k->v[N]));
    if (pick < 2) must(BN_set_word(m, pick));
    if (pick == 2) less_one(m, k->v[N]);
    if (pick == 3 || pick == 4) must(BN_rand_range(t, k->v[pick == 3 ? Q : P]) && BN_mul(m, t, k->v[pick == 3 ? P : Q], bn));
    if (pick == 5) must(BN_copy(m, k->v[P + below(2)]));
    must(BN_bn2lebinpad(m, in, 512) == 512 && rsa_private(key, in, out));
    must(BN_mod_exp(t, m, k->v[D], k->v[N], bn) && BN_bn2lebinpad(t, want, 512) == 512 && !memcmp(want, out, 512));
    BN_free(m);
    BN_free(t);
}

static void tamper(Key *k) {
    int i = below(FIELDS), order = below(4);
    BIGNUM *v = k->v[i], *t = big(), *of = big();
    switch (below(10)) {
    case 0: must(BN_add_word(v, 1 + below(2))); break;
    case 1: must(BN_sub_word(v, 1 + below(2))); break;
    case 2: case 3: {
        int bit = below(BN_num_bits(v));
        must(BN_is_bit_set(v, bit) ? BN_clear_bit(v, bit) : BN_set_bit(v, bit));
        break;
    }
    case 4: random_bits(v, BN_num_bits(v)); break;
    case 5: must(BN_set_word(v, below(3))); break;
    case 6: must(BN_copy(v, k->v[below(FIELDS)])); break;
    case 7:
        // The same residue, but no longer reduced.
        i = DP + below(3);
        less_one(of, k->v[i == DQ ? Q : P]);
        must(BN_add(k->v[i], k->v[i], i == QI ? k->v[P] : of));
        break;
    case 8:
        // d plus multiples of the order, below and above n.
        less_one(t, k->v[P]);
        less_one(of, k->v[Q]);
        must(BN_mul(of, of, t, bn));
        must(order == 3 ? BN_lshift(of, of, 64) && BN_add(k->v[D], k->v[D], of) : BN_mul_word(of, 1 + order) && BN_add(k->v[D], k->v[D], of));
        break;
    case 9:
        // The factors change places, with some of what depends on their order.
        BN_swap(k->v[P], k->v[Q]);
        if (order & 1) BN_swap(k->v[DP], k->v[DQ]);
        if (order & 2) must(BN_mod_inverse(k->v[QI], k->v[Q], k->v[P], bn));
        break;
    }
    BN_free(t);
    BN_free(of);
}

static void other_exponent(Key *k) {
    static const Word edges[] = {0, 1, 2, 4, 65536, 0xfffffffe, 0x1fffffffe, 0x1ffffffff, 0x200000000, 0x200000001, 0x20000000b, 0x400000001};
    int pick = below(16);
    for (;;) {
        if (pick < 12) must(BN_set_word(k->v[E], edges[pick]));
        else random_bits(k->v[E], pick == 12 ? 33 : pick == 13 ? 34 : pick == 14 ? 64 : BN_num_bits(k->v[N]) - 1);
        if (derive(k)) return;
        if (pick < 12) break;
    }
    // No private exponent exists: use one that fits.
    must(BN_rand_range(k->v[D], k->v[N]) && BN_set_bit(k->v[D], 0));
    for (int i = 0; i < 2; i++) {
        BIGNUM *t = big();
        less_one(t, k->v[P + i]);
        must(BN_mod(k->v[DP + i], k->v[D], t, bn));
        BN_free(t);
    }
}

static void composite(Key *k) {
    int half = below(2) ? 512 : 768, a = choose(half, PLAIN), b, q = choose(2 * half, PLAIN), swap = below(2);
    do b = choose(half, PLAIN); while (b == a);
    must(BN_mul(k->v[P + swap], prime[a], prime[b], bn) && BN_copy(k->v[Q - swap], prime[q]));
    do must(BN_set_word(k->v[E], exponent())); while (!derive(k));
}

// Three primes and the extra values of RFC 8017 A.1.2.
static void multiprime(Key *k, Shape *s) {
    static const int sizes[][3] = {{768, 768, 512}, {1024, 512, 512}, {1024, 1024, 1024}, {1536, 1536, 1024}};
    int pick = below(4), r;
    BIGNUM *pq = big(), *m = big(), *t = big(), *u = big();
    for (int i = 0; i < 3; i++) s->third[i] = big();
    do {
        pair(k, sizes[pick][0], sizes[pick][1], PLAIN);
        r = choose(sizes[pick][2], PLAIN);
        must(BN_copy(s->third[0], prime[r]) && BN_copy(pq, k->v[N]) && BN_mul(k->v[N], pq, prime[r], bn));
        less_one(m, k->v[P]);
        less_one(t, k->v[Q]);
        must(BN_mul(m, m, t, bn));
        less_one(t, prime[r]);
        must(BN_mul(m, m, t, bn));
    } while (!BN_cmp(prime[r], k->v[P]) || !BN_cmp(prime[r], k->v[Q]) || !BN_mod_inverse(k->v[D], k->v[E], m, bn));
    must(BN_mod(s->third[1], k->v[D], t, bn) && BN_mod_inverse(s->third[2], pq, prime[r], bn));
    for (int i = 0; i < 2; i++) {
        less_one(u, k->v[P + i]);
        must(BN_mod(k->v[DP + i], k->v[D], u, bn));
    }
    s->rsa_version = below(4) != 0;
    BN_free(pq);
    BN_free(m);
    BN_free(t);
    BN_free(u);
}

static void header(Key *k, Shape *s) {
    int pick = below(8);
    if (pick == 0) s->version = below(2) ? 1 : 1 + below(255);
    if (pick == 1) s->rsa_version = below(2) ? 1 : 1 + below(255);
    if (pick == 2) s->algorithm = 1 + below(ALGORITHMS - 1);
    if (pick >= 3) {
        s->tail = pick == 3 ? 1 + below(TAILS - 1) : ONE_ATTRIBUTE;
        s->pad = below(300);
        s->version = s->tail == PUBLIC_TAIL && below(2);
    }
    if (pick >= 6) {
        // The largest document that fits, and the first ones that do not.
        uint8_t out[DOC];
        Word want = 2558 + below(6), n = 0;
        for (s->pad = 100; n < want; s->pad += n < want ? (want - n + 1) / 2 : 0) {
            s->slot = 0;
            n = pkcs8(s, k, out);
        }
        s->slot = 0;
    }
}

static Word mutate(uint8_t *doc, Word n) {
    // Where the first values start: the two sequences, the versions, n and the lengths.
    static const uint8_t heads[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 18, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37};
    for (int left = 1 + below(3); left > 0 && n; left--) {
        Word at = below(3) ? below(n) : heads[below(sizeof heads)] % n;
        switch (below(9)) {
        case 0: case 1: case 2: doc[at] ^= 1 << below(8); break;
        case 3: doc[at] = next(); break;
        case 4: doc[at] = (uint8_t[]){0, 1, 0x7f, 0x80, 0xff}[below(5)]; break;
        case 5:
            n = below(2) ? n - 1 : 1 + at;
            break;
        case 6:
            fill(doc + n, 1 + (at = below(8)));
            n += 1 + at;
            break;
        case 7:
            if (n > 1) memmove(doc + at, doc + at + 1, --n - at);
            break;
        case 8:
            memmove(doc + at + 1, doc + at, n++ - at);
            break;
        }
    }
    return n;
}

static void once(Word ctx, Word index, Counts *c) {
    static const int sizes[][2] = {{512, 512}, {768, 768}, {1020, 1020}, {1023, 1023}, {1024, 1023}, {2049, 2048}, {2049, 2049}, {2052, 2052}};
    static const int uneven[][2] = {{1025, 1023}, {1028, 1020}, {1536, 512}, {2048, 1024}, {2049, 2047}, {1536, 1024}};
    static const int twos[] = {31, 32, 62, 63, 64, 65, 200};
    Key k = blank();
    Shape s = {.at = -1};
    uint8_t doc[DOC];
    int pick;
    number_of = c->current = index;
    state = seed * 0x100000001b3 ^ index;
    next();
    kind_of = schedule[index % sizeof schedule];
    portable = next() & 1;
    c->portable += portable;
    c->cases[kind_of]++;
    switch (kind_of) {
    case SIZE:
        pick = below(9);
        if (pick < 8) pair(&k, sizes[pick][0], sizes[pick][1], PLAIN);
        else pair(&k, 1024, 1024, LOW);
        break;
    case UNBALANCED:
        pick = below(7);
        if (pick < 6) pair(&k, uneven[pick][0], uneven[pick][1], PLAIN);
        else pair(&k, 1025, 1024, LOW);
        break;
    case STRUCTURED:
        pick = below(9);
        if (pick < 7) {
            int p;
            do p = choose(1024, TWOS); while (trailing(prime[p]) != twos[pick]);
            build(&k, p, choose(1024, PLAIN));
        } else if (pick == 7) {
            int p = choose(1024, PLAIN);
            must(BN_copy(k.v[P], prime[p]) && BN_copy(k.v[Q], prime[p]));
            do must(BN_set_word(k.v[E], exponent())); while (!derive(&k));
        } else build(&k, choose(1024, FAKE), choose(1024, PLAIN));
        break;
    case COMPOSITE: composite(&k); break;
    case MULTIPRIME: multiprime(&k, &s); break;
    case HEADER:
        if (below(2)) pair(&k, 2048, 2048, PLAIN);
        else valid(&k);
        header(&k, &s);
        break;
    default: valid(&k);
    }
    if (kind_of == TAMPER) tamper(&k);
    if (kind_of == EXPONENT) other_exponent(&k);
    if (kind_of == DEFECT) {
        // Nine integers and a sequence, then the version, algorithm, octet string and outer sequence.
        s.at = below(16);
        s.defect = 1 + below(DEFECTS - 1);
    }
    Word n = pkcs8(&s, &k, doc);
    if (kind_of == HEADER && below(24) == 0) {
        s = (Shape){.at = -1};
        n = pkcs1(&s, &k, doc);
    }
    if (kind_of == MUTATION) n = mutate(doc, n);
    if (kind_of == RAW) {
        raw(doc, n, &k);
        c->accepted[RAW]++;
    } else {
        Word before = c->accepted[kind_of];
        compare(ctx, doc, n, c);
        if (kind_of == VALID) must(c->accepted[VALID] == before + 1);
        if (c->accepted[kind_of] > before) c->order[BN_cmp(k.v[P], k.v[Q]) > 0]++;
    }
    drop(&k);
    for (int i = 0; i < 3; i++) BN_free(s.third[i]);
}

static Word first, step, rounds, only = -1;
static Counts *mine;

static uint8_t exercise(Word ctx, Word cfg, Word out) {
    (void)cfg;
    (void)out;
    if (only != (Word)-1) once(ctx, only, mine);
    else for (Word i = first; i < CASES; i += step) once(ctx, i, mine);
    return 0;
}

static void start_ring(const char *path) {
    int in[2], out[2];
    assert(!pipe(in) && !pipe(out));
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        dup2(out[0], 0);
        dup2(in[1], 1);
        close(in[0]);
        close(out[1]);
        execl(path, path, "oracle", (char *)NULL);
        _exit(127);
    }
    close(in[1]);
    close(out[0]);
    ring_in = in[0];
    ring_out = out[1];
}

static void setup(void) {
    must((bn = BN_CTX_new()) && RAND_set_rand_method(&seeded) == 1);
}

// Runs `job` in one process for each worker.
static void team(Word workers, void (*job)(Word)) {
    bool ok = true;
    int code;
    pid_t pids[64], pid;
    for (Word i = 0; i < workers; i++) {
        pid = pids[i] = fork();
        assert(pid >= 0);
        if (!pid) {
            setup();
            job(i);
            _exit(0);
        }
    }
    while ((pid = wait(&code)) > 0) {
        ok = ok && code == 0;
        if (WIFSIGNALED(code)) for (Word i = 0; i < workers; i++) if (pids[i] == pid) {
            fprintf(stderr, "RSA fuzz failure: signal %d at seed=%lu case=%lu\n", WTERMSIG(code), seed, shared->counts[i].current);
            repro("=", shared->counts[i].current);
        }
    }
    if (!ok) exit(1);
}

static void find_primes(Word worker) {
    int at = 0;
    for (int i = 0; i < SHAPES; i++)
        for (int j = 0; j < wanted[i].count; j++, at++)
            if ((Word)at % step == worker) make_prime(at, i);
}

static void run_cases(Word worker) {
    first = worker;
    mine = &shared->counts[worker];
    for (int i = 0; i < primes; i++) must(prime[i] = BN_bin2bn(shared->pool[i].byte, sizeof shared->pool[i].byte, NULL));
    if (ring_path) start_ring(ring_path);
    Word grants[] = {3, 0}, input[40] = {4194304, [5] = 10, [7] = (Word)grants, [8] = 1};
    must(!hirsel_core_os_run(input, 0, exercise));
}

static void report(Word workers) {
    Counts all = {0};
    for (Word i = 0; i < workers; i++)
        for (Word j = 0; j < sizeof all / sizeof(Word); j++) ((Word *)&all)[j] += ((Word *)&shared->counts[i])[j];
    printf("%-24s %8s %8s %8s %8s %8s\n", "", "cases", "both", "neither", "stricter", "looser");
    for (int i = 0; i < CATEGORIES; i++) {
        Word stricter = 0, looser = 0;
        for (int j = 0; j < RULES; j++) stricter += all.rule[i][j];
        for (int j = 0; j < LOOSE; j++) looser += all.loose[i][j];
        printf("%-24s %8lu %8lu %8lu %8lu %8lu\n", category[i], all.cases[i], all.accepted[i], all.refused[i], stricter, looser);
        assert(all.cases[i] == all.accepted[i] + all.refused[i] + stricter + looser);
    }
    for (int i = 1; i < RULES + LOOSE; i++) {
        Word n = 0;
        for (int j = 0; j < CATEGORIES; j++) n += i < RULES ? all.rule[j][i] : all.loose[j][i - RULES];
        if (i != RULES) printf("%s: %s: %lu\n", i < RULES ? "stricter" : "looser", i < RULES ? strict[i] : loose[i - RULES], n);
        else printf("looser: %s: %lu\n", loose[0], n);
        if (only == (Word)-1 && !n) {
            fprintf(stderr, "RSA fuzz failure: no case of seeds %lu to %lu reached a rule\n", seed, seed + rounds - 1);
            repro("", rounds);
            exit(1);
        }
    }
    printf("accepted keys: %lu with p > q, %lu with p < q; %lu cases used the portable field code\n", all.order[1], all.order[0], all.portable);
    printf("PSS both ways: %lu SHA-256, %lu SHA-384, %lu SHA-512\n", all.pss[0], all.pss[1], all.pss[2]);
    if (ring_path) printf("ring: %lu equal signatures, %lu keys only we accept, %lu keys only ring accepts\n",
                          all.ring_same, all.ring_refused, all.ring_only);
    else puts("ring: not compared");
}

int main(int argc, char **argv) {
    cpu_set_t cpus;
    assert(argc >= 3 && argc <= 4 && OpenSSL_version_num() == 0x30500050L);
    program = argv[0];
    seed = strtoull(argv[1], NULL, 0);
    if (argv[2][0] == '=') only = strtoull(argv[2] + 1, NULL, 0);
    rounds = only == (Word)-1 ? strtoull(argv[2], NULL, 0) : 1;
    ring_path = argc == 4 ? argv[3] : NULL;
    assert(rounds && !sched_getaffinity(0, sizeof cpus, &cpus));
    Word workers = CPU_COUNT(&cpus), start = seed;
    if (workers > 64) workers = 64;
    shared = mmap(NULL, sizeof *shared + workers * sizeof(Counts), PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    assert(shared != MAP_FAILED);
    for (int i = 0; i < SHAPES; i++) primes += wanted[i].count;
    assert(primes <= POOL);
    for (seed = start; seed < start + rounds; seed++) {
        step = workers;
        team(workers, find_primes);
        team(only == (Word)-1 ? workers : 1, run_cases);
    }
    printf("RSA signer against %s: seeds %lu to %lu passed\n", OpenSSL_version(OPENSSL_VERSION), start, seed - 1);
    seed = start;
    report(workers);
}

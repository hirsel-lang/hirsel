// Single-bit faults in the RSA private operation, before its result is checked (Boneh,
// DeMillo and Lipton). Linux x86-64 only.
//   rsa_fault SEED SAMPLES STRIDE TESTDATA
// The process debugs itself: SIGTRAP handlers patch breakpoints over instructions of its own
// copy of the signer and single-step it. The signer holds no hook.
//
// Every fault flips one bit once, after rsa_private starts and before its verification does:
//   sites:   every bit of each value that a CRT half or the recombination hands on, or
//            every STRIDE-th bit for keys above 2048 bits;
//   data:    a random bit of the arena, `out`, `part`, `input` or the key, before a random
//            instruction;
//   control: a random bit of a general register or of another live stack word, likewise.
// A site or data fault must end in the exact signature or in false with `out` wiped.
// A control fault can also move an address or a length, and so crash or hang the process,
// send a store into the caller's buffer, or spoil the copy of a result that passed the
// check. Those ends are counted. What leaves rsa_sign may still never reveal a factor or,
// when it returns false, hold a piece of the faulty signature.
#define _GNU_SOURCE
#define OPENSSL_SUPPRESS_DEPRECATED
#include "tls_api.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <openssl/pem.h>
#include <openssl/rand.h>
#include <openssl/rsa.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>
#include <sched.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdbool.h>
#include <stdlib.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/wait.h>
#include <ucontext.h>
#include <unistd.h>

enum { KEY = 1824, TAPE = 16000000, STACK = 40000, TF = 0x100, SIGN = 2, LIVE = 4 };
#define KEY_ERROR (9 | (8UL << 32))

typedef struct { Word value, error, written; uint8_t status, family; Word hi, lo; uint16_t port; } Address;
extern Address hirsel_core_host_listen(Word, Word, uint8_t, Word, Word, uint16_t, uint16_t, Word);
extern Address hirsel_core_host_accept(Word, Word, uint8_t, Word, Word, Word);
extern Outcome hirsel_core_secret_sign(Word, Word, Word, Word, Buffer *, Buffer *, Word);
// Local functions of the runtime object, which the build makes visible in a test copy.
extern bool rsa_load(const uint8_t *, Word, uint8_t *);
extern bool rsa_sign(const uint8_t *, Word, const uint8_t *, Word, uint8_t *);
extern char rsa_private[], rsa_half[], rsa_one[], rsa_mul[], rsa_sub[], rsa_product[], rsa_plus[], rsa_field[];

enum { PRIVATE, HALF, ONE, MUL, SUB, PRODUCT, PLUS, FIELD, FUNCTIONS };
static char *const entry[] = {rsa_private, rsa_half, rsa_one, rsa_mul, rsa_sub, rsa_product, rsa_plus, rsa_field};
// What rsa_private calls, in order. The verification starts at the last one.
static const uint8_t calls[] = {PRIVATE, HALF, ONE, MUL, HALF, MUL, SUB, MUL, PRODUCT, PLUS, FIELD};
enum { SECOND = 4, VERIFIES = 10 };

enum { Q_HALF, Q_HELD, P_HALF, DIFFERENCE, MULTIPLIER, CROSS, SUM, SITES };
static const struct { const char *name; int step, wide; } sites[] = {
    {"q half", 2, 1}, {"q half held in out", 4, 1}, {"p half", 5, 1}, {"p half - q half", 7, 1},
    {"that times qInv", 8, 1}, {"that times q", 9, 2}, {"signature", 10, 2}
};

typedef struct { int bits; bool descending; Word size; uint8_t doc[2560], key[KEY], p[256], q[256], n[512]; Word e; } Key;
static const struct { int bits; bool descending; } keys[] = {{2048, true}, {2048, false}, {3072, true}, {4096, false}};
enum { KEYS = 4, TAPES = 4 };

// The instructions of one private operation. The exponent loop of a half runs the same ones
// for every sixteen digits but the first, which can be fewer, and the last. So the tape holds
// its first, second and last passes. A place counts from one of the `base` instructions: the
// start and, for each half, the second and the last pass.
enum { BASES = 5 };
typedef struct {
    int32_t at[TAPE], ordinal[TAPE];
    int n, first, second, joined, head, passes, base[BASES], visit[BASES], end[BASES];
    Word part;  // How far below the frame of rsa_private it lies.
} Tape;
enum { EXACT, REFUSED, STRAY, SPOILT, REVEALING, ABNORMAL, ENDS };
typedef struct {
    Key key[KEYS];
    atomic_ulong next, site[KEYS][SITES], split[SITES], data[ENDS], control[ENDS], entry, handshakes;
    uint8_t faulty[512], sent[4096];
    Word sent_n;
    Tape tape[TAPES];
} Shared;

static Shared *shared;
static uint64_t state;
static BN_CTX *bn;
static bool portable;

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

// Replaces the weakened runtime definition, so that both field interpreters run.
Word hirsel_core_field_mode(void) {
    return !portable && __builtin_cpu_supports("bmi2") && __builtin_cpu_supports("adx");
}

// The debugger. `goal` says what to do in the next private operation.
enum { NOTHING, RECORD, SITE, DATA, CONTROL };
static struct {
    int kind, site, bit;      // SITE
    Tape *tape;               // RECORD, DATA and CONTROL
    int at, anchor;           // the instruction, by its place on the tape
    int base, visit;          // where counting starts, and how often the loop came by first
    uint64_t choice, flip;    // what to flip there
} goal;

static struct {
    Word key, input, out, arena, field, n, hidden[2], slot;
    int phase, step, depth, left;
    bool stepping, injected, result, wiped;
    uint8_t held[512], message[512];
} now;
enum { OUTSIDE, INSIDE, VERIFYING };

extern char landing[];
__asm__(".text\nlanding: int3\n");

// One more breakpoint, which counts down.
static struct { char *at; uint8_t byte; int left; bool again; } mark;
static bool based;

static _Noreturn void lost(const char *why) {
    dprintf(2, "RSA fault harness: %s (step %d, kind %d)\n", why, now.step, goal.kind);
    _exit(ABNORMAL);
}

static void flip(Word at, Word bit) {
    ((uint8_t *)at)[bit / 8] ^= 1 << bit % 8;
    now.injected = true;
}

static void inject(greg_t *g) {
    static const uint8_t registers[] = {REG_RAX, REG_RBX, REG_RCX, REG_RDX, REG_RSI, REG_RDI, REG_RBP, REG_RSP,
                                        REG_R8, REG_R9, REG_R10, REG_R11, REG_R12, REG_R13, REG_R14, REG_R15};
    Word n = now.n, part = now.slot - goal.tape->part;
    if (goal.kind == CONTROL) {
        // The live stack from here to the frame of rsa_private, without what DATA covers.
        Word words = (now.slot + 8 - g[REG_RSP]) / 8, at;
        if (goal.choice % 2) {
            g[registers[goal.flip % 16]] ^= 1L << (goal.flip >> 4) % 64;
            now.injected = true;
            return;
        }
        for (Word i = goal.choice;; i = i * 0x5851f42d4c957f2d + 1) {
            at = g[REG_RSP] + 8 * ((i >> 32) % words);
            if ((at < now.arena || at >= now.arena + 10880) && (at < part || at >= part + 256)) break;
        }
        flip(at, goal.flip % 64);
        return;
    }
    int pick = goal.choice % 16;
    if (pick < 8 || (pick > 13 && goal.at < goal.tape->first)) flip(now.arena, goal.flip % (8 * (42 * n + 128)));
    else if (pick < 10) flip(now.out, goal.flip % (16 * n));
    else if (pick == 10) flip(part, goal.flip % (8 * n));
    else if (pick < 13) flip(now.key + 32 + 512 + 256 * (goal.flip % 5), (goal.flip >> 8) % (8 * n));
    else if (pick == 13) flip(now.key + 32, goal.flip % (16 * n));
    // The first half has read `input`: from here a change to it no longer reaches both halves.
    else flip(now.input, goal.flip % (16 * n));
}

static void patch(char *at, uint8_t byte) { *(volatile uint8_t *)at = byte; }

// Breakpoints on what rsa_private calls, held only while it runs itself.
static void watch(bool on) { for (int f = HALF; f < FUNCTIONS; f++) patch(entry[f], on ? 0xcc : 0x55); }

static void set_mark(int at, int visits) {
    mark.at = rsa_private + at;
    mark.byte = *mark.at;
    mark.left = visits;
    patch(mark.at, 0xcc);
}

// At the base: go on to the anchor, or step from here.
static void from_base(greg_t *g, int extra) {
    int at = goal.tape->base[goal.base];
    based = true;
    if (goal.anchor != at) set_mark(goal.tape->at[goal.anchor], goal.tape->ordinal[goal.anchor]);
    else if (goal.at == at && !extra) inject(g);
    else {
        now.left = goal.at - at + extra;
        now.stepping = true;
        g[REG_EFL] |= TF;
    }
}

static void entered(int f, greg_t *g, Word *slot) {
    if (now.phase == OUTSIDE && f == PRIVATE) {
        now.phase = INSIDE;
        watch(true);
        now.step = now.depth = 0;
        now.injected = false;
        now.key = g[REG_RDI];
        now.input = g[REG_RSI];
        now.out = g[REG_RDX];
        now.n = ((Word *)now.key)[3];
        now.slot = (Word)slot;
        memcpy(now.message, (void *)now.input, 512);
        now.hidden[0] = *slot;
        *slot = (Word)landing;
        if (goal.kind == DATA || goal.kind == CONTROL) {
            based = false;
            // The covered push comes first.
            if (goal.visit) set_mark(goal.tape->head, goal.visit);
            else from_base(g, 1);
        }
        return;
    }
    now.step++;
    if (now.step > VERIFIES || calls[now.step] != f) lost("rsa_private no longer makes the calls this check knows");
    if (f == HALF || f == SUB || f == PRODUCT) {
        now.depth = 1;
        watch(false);
        now.hidden[1] = *slot;
        *slot = (Word)landing;
    }
    if (f == HALF) {
        now.field = g[REG_RDI];
        now.arena = g[REG_RSI];
    }
    if (goal.kind == SITE && sites[goal.site].step == now.step) {
        Word at[] = {now.arena + 8 * now.n, now.out, now.arena + 8 * now.n, now.arena + 8 * now.n, g[REG_RCX], g[REG_RDX], now.out};
        flip(at[goal.site], goal.bit);
    }
    if (goal.kind == RECORD) {
        if (now.step == SECOND) goal.tape->second = goal.tape->n;
        if (now.step == 8) goal.tape->part = now.slot - g[REG_RCX];
    }
    if (now.step == VERIFIES) {
        now.phase = VERIFYING;
        watch(false);
        memcpy(now.held, (void *)now.out, 512);
    }
}

// The next instruction, from the start of rsa_private.
static int32_t place(const greg_t *g) { return (char *)g[REG_RIP] - rsa_private; }

static void stepped(greg_t *g) {
    if (--now.left > 0) return;
    if ((char *)g[REG_RIP] != landing && place(g) != goal.tape->at[goal.at])
        lost("the instruction path changed between runs");
    now.stepping = false;
    g[REG_EFL] &= ~TF;
    inject(g);
}

static int seen[2][0x3000], head[2];

static void record(greg_t *g) {
    Tape *t = goal.tape;
    if (now.phase == VERIFYING || now.phase == OUTSIDE) {
        g[REG_EFL] &= ~TF;
        return;
    }
    if ((char *)g[REG_RIP] == landing) return;
    if (t->n == TAPE) lost("the tape is too short");
    // Back at an instruction of rsa_half after most of a pass: this is the head of its loop. The
    // second time there ends the second pass.
    int half = now.step == SECOND, i = (char *)g[REG_RIP] - rsa_half;
    if (now.depth && (now.step == 1 || half) && i >= 0 && i < 0x3000 && !t->visit[2 * half + 1]) {
        bool back = seen[half][i] && t->n - seen[half][i] > 100000;
        if (back && !head[half]) head[half] = i;
        else if (back && head[half] == i) {
            t->head = place(g);
            t->passes = ((8 * now.n + 4) / 5 + 15) / 16;
            t->base[2 * half + 1] = seen[half][i] - 1;
            t->end[2 * half + 1] = t->base[2 * half + 2] = t->n;
            t->visit[2 * half + 1] = half * (t->passes + 1) + 2;
            t->visit[2 * half + 2] = half * (t->passes + 1) + t->passes;
            set_mark(t->head, t->passes - 2);
            g[REG_EFL] &= ~TF;
            return;
        }
        seen[half][i] = t->n + 1;
    }
    t->at[t->n++] = place(g);
}

static void trap(int signal, siginfo_t *info, void *raw) {
    greg_t *g = ((ucontext_t *)raw)->uc_mcontext.gregs;
    int saved = errno;
    (void)signal;
    if (info->si_code == TRAP_TRACE) {
        if (mark.again) {
            mark.again = false;
            patch(mark.at, 0xcc);
            if (!now.stepping) g[REG_EFL] &= ~TF;
        }
        if (now.stepping) stepped(g);
        else if (goal.kind == RECORD && g[REG_EFL] & TF) record(g);
        errno = saved;
        return;
    }
    char *at = (char *)g[REG_RIP] - 1;
    if (at == landing) {
        if (now.depth) {
            now.depth = 0;
            watch(true);
            g[REG_RIP] = now.hidden[1];
            if (goal.kind == RECORD) {
                if (now.step == 1) goal.tape->first = goal.tape->n;
                if (now.step == SECOND) goal.tape->joined = goal.tape->n;
                record(g);
            }
        } else {
            now.phase = OUTSIDE;
            now.result = g[REG_RAX] & 1;
            now.wiped = true;
            for (int i = 0; i < 512; i++) now.wiped = now.wiped && !((uint8_t *)now.out)[i];
            g[REG_RIP] = now.hidden[0];
        }
        errno = saved;
        return;
    }
    if (at == mark.at) {
        g[REG_RIP]--;
        patch(at, mark.byte);
        if (--mark.left) {
            mark.again = true;
            g[REG_EFL] |= TF;
        } else {
            mark.at = NULL;
            if (goal.kind == RECORD) {
                g[REG_EFL] |= TF;
                record(g);
            } else if (!based) from_base(g, 0);
            else if ((now.left = goal.at - goal.anchor)) {
                now.stepping = true;
                g[REG_EFL] |= TF;
            } else inject(g);
        }
        errno = saved;
        return;
    }
    for (int f = 0; f < FUNCTIONS; f++) if (at == entry[f]) {
        entered(f, g, (Word *)g[REG_RSP]);
        // The `push %rbp` that the breakpoint covers.
        g[REG_RSP] -= 8;
        *(Word *)g[REG_RSP] = g[REG_RBP];
        if (now.stepping) stepped(g);
        if (goal.kind == RECORD) {
            if (f == PRIVATE && now.phase == INSIDE) g[REG_EFL] |= TF;
            record(g);
        }
        errno = saved;
        return;
    }
    lost("an unknown breakpoint");
}

// Each thread that signs needs its own handler stack.
static void handler_stack(void) {
    static uint8_t stack[65536] __attribute__((aligned(16)));
    stack_t alternate = {.ss_sp = stack, .ss_size = sizeof stack};
    assert(!sigaltstack(&alternate, NULL));
}

static void debug(void) {
    struct sigaction action = {.sa_sigaction = trap, .sa_flags = SA_SIGINFO | SA_ONSTACK};
    handler_stack();
    assert(!sigaction(SIGTRAP, &action, NULL));
    for (int f = 0; f < FUNCTIONS; f++) {
        Word page = (Word)entry[f] & ~4095UL;
        assert((uint8_t)*entry[f] == 0x55);
        // The page after too: an anchor lies anywhere in the signer.
        assert(!mprotect((void *)page, 65536, PROT_READ | PROT_WRITE | PROT_EXEC));
    }
    patch(rsa_private, 0xcc);
}

static BIGNUM *big(void) {
    BIGNUM *n = BN_new();
    assert(n);
    return n;
}

static void make_key(Key *out, int bits, bool descending) {
    BIGNUM *v[8], *a = big(), *b = big();
    for (int i = 0; i < 8; i++) v[i] = big();
    enum { N, E, D, P, Q, DP, DQ, QI };
    assert(BN_set_word(v[E], RSA_F4));
    do {
        assert(BN_generate_prime_ex(v[P], bits / 2, 0, NULL, NULL, NULL) && BN_generate_prime_ex(v[Q], bits / 2, 0, NULL, NULL, NULL));
        if ((BN_cmp(v[P], v[Q]) > 0) != descending) BN_swap(v[P], v[Q]);
        assert(BN_sub(a, v[P], BN_value_one()) && BN_sub(b, v[Q], BN_value_one()) && BN_mul(v[N], a, b, bn));
    } while (!BN_mod_inverse(v[D], v[E], v[N], bn));
    assert(BN_mod(v[DP], v[D], a, bn) && BN_mod(v[DQ], v[D], b, bn) && BN_mod_inverse(v[QI], v[Q], v[P], bn) && BN_mul(v[N], v[P], v[Q], bn));
    *out = (Key){.bits = bits, .descending = descending, .e = RSA_F4};
    assert(BN_bn2lebinpad(v[P], out->p, 256) == 256 && BN_bn2lebinpad(v[Q], out->q, 256) == 256 && BN_bn2lebinpad(v[N], out->n, 512) == 512);
    RSA *rsa = RSA_new();
    EVP_PKEY *key = EVP_PKEY_new();
    assert(rsa && key && RSA_set0_key(rsa, v[N], v[E], v[D]) && RSA_set0_factors(rsa, v[P], v[Q]));
    assert(RSA_set0_crt_params(rsa, v[DP], v[DQ], v[QI]) && EVP_PKEY_assign_RSA(key, rsa));
    PKCS8_PRIV_KEY_INFO *info = EVP_PKEY2PKCS8(key);
    uint8_t *end = out->doc;
    assert(info && (out->size = i2d_PKCS8_PRIV_KEY_INFO(info, NULL)) <= sizeof out->doc && i2d_PKCS8_PRIV_KEY_INFO(info, &end) > 0);
    PKCS8_PRIV_KEY_INFO_free(info);
    EVP_PKEY_free(key);
    BN_free(a);
    BN_free(b);
    assert(rsa_load(out->doc, out->size, out->key));
}

static BIGNUM *load(const void *p, int n) {
    BIGNUM *v = BN_lebin2bn(p, n, NULL);
    assert(v);
    return v;
}

// What anyone learns from `s`: 0 when s^e = m, 1 for no factor, 2 for p and 3 for q.
static int learns(const Key *k, const void *s) {
    BIGNUM *n = load(k->n, 512), *e = big(), *m = load(now.message, 512), *t = load(s, 512), *p = load(k->p, 256), *q = load(k->q, 256);
    assert(BN_set_word(e, k->e) && BN_nnmod(t, t, n, bn) && BN_mod_exp(t, t, e, n, bn) && BN_mod_sub(t, t, m, n, bn));
    int answer = 0;
    if (!BN_is_zero(t)) {
        assert(BN_gcd(t, t, n, bn));
        answer = !BN_cmp(t, p) ? 2 : !BN_cmp(t, q) ? 3 : 1;
    }
    BN_free(n);
    BN_free(e);
    BN_free(m);
    BN_free(t);
    BN_free(p);
    BN_free(q);
    return answer;
}

static void reversed(uint8_t *to, const uint8_t *from, Word n) { for (Word i = 0; i < n; i++) to[i] = from[n - 1 - i]; }

typedef struct { bool ok, touched, remains, given; uint8_t sig[512]; } Signed;

// Signs on a painted stack and looks for what the faulty signature left there.
static __attribute__((noinline)) Signed sign(const Key *k, Word scheme) {
    static uint8_t key[KEY], message[100];
    Signed r = {0};
    memcpy(key, k->key, KEY);
    fill(message, sizeof message);
    memset(r.sig, 0x5a, sizeof r.sig);
    uint8_t *frame = __builtin_frame_address(0), *low = frame - STACK;
    r.ok = rsa_sign(key, scheme, message, sizeof message, r.sig);
    // A stray store may have hit these.
    r.touched = r.remains = r.given = false;
    for (int i = 0; i < 512; i++) r.touched = r.touched || r.sig[i] != 0x5a;
    if (!r.ok) {
        uint8_t big_end[512];
        Word n = k->bits / 8;
        reversed(big_end, now.held, n);
        // Not zeros or paint, which a misplaced `out` reads and wipes.
        for (Word at = 0; at < n; at += 32) r.given = r.given || (memcmp(big_end + at, big_end + at + 1, 31) && memmem(r.sig, sizeof r.sig, big_end + at, 32));
        for (Word at = 32; at + 32 <= n; at += n / 4) r.remains = r.remains || memmem(low, frame - low - sizeof r - 2048, now.held + at, 32)
                                                      || memmem(low, frame - low - sizeof r - 2048, big_end + at, 32);
    }
    return r;
}

static bool exact(const Key *k, const uint8_t *sig) {
    uint8_t value[512] = {0};
    reversed(value, sig, k->bits / 8);
    return !learns(k, value);
}

static Word scheme(void) {
    Word pick = below(4);
    return pick ? 0x803 + pick : 0;
}

static void aim(int site, const Key *k) {
    goal.kind = SITE;
    goal.site = site;
    goal.bit = below(k->bits / 2 * sites[site].wide);
}

static void site_fault(int key, int site, int bit) {
    const Key *k = &shared->key[key];
    aim(site, k);
    goal.bit = bit;
    portable = (bit ^ site) & 1;
    Signed r = sign(k, scheme());
    assert(now.injected && !now.result && now.wiped && !r.ok && !r.touched && !r.remains);
    // The control: the value the check refused, had it been released.
    int learnt = learns(k, now.held);
    assert(learnt == (site <= Q_HELD ? 2 : site <= MULTIPLIER ? 3 : 1));
    shared->split[site] += learnt > 1;
    shared->site[key][site]++;
}

// The cheapest way from the base to `at`: count the visits of one instruction, then step.
static int anchor(const Tape *t, int base, int at) {
    int best = base;
    for (int i = at; i > base && at - i < 2 * (at - best) + 3 * t->ordinal[best]; i--)
        if (t->ordinal[i] && at - i + 3 * t->ordinal[i] < at - best + 3 * t->ordinal[best]) best = i;
    return best;
}

static void order(Tape *t) {
    enum { SPAN = 0x10000, BEFORE = 0xc000 };
    static int seen[SPAN];
    static bool never[SPAN];
    // Marks go over instructions of the signer that hold no breakpoint yet and do not
    // single-step in place, as `rep` does.
    for (int i = 1; i < t->n; i++) if (t->at[i] == t->at[i - 1] && (Word)(t->at[i] + BEFORE) < SPAN) never[t->at[i] + BEFORE] = true;
    for (int f = 0; f < FUNCTIONS; f++) never[entry[f] - rsa_private + BEFORE] = true;
    never[t->head + BEFORE] = true;
    for (int i = 0, b = 0; i < t->n; i++) {
        if (b < BASES && i == t->base[b]) {
            memset(seen, 0, sizeof seen);
            b++;
        }
        int at = t->at[i] + BEFORE;
        t->ordinal[i] = at < 0 || at >= SPAN || at < rsa_plus - rsa_private + BEFORE || never[at] ? 0 : ++seen[at];
    }
    for (int b = 0; b < BASES; b++) t->ordinal[t->base[b]] = 0;
}

static void make_tape(int i) {
    const Key *k = &shared->key[i / 2];
    goal.kind = RECORD;
    goal.tape = &shared->tape[i];
    memset(seen, 0, sizeof seen);
    memset(head, 0, sizeof head);
    portable = i & 1;
    Signed r = sign(k, 0);
    assert(r.ok && now.result && exact(k, r.sig) && goal.tape->visit[1] && goal.tape->visit[3]);
    goal.kind = NOTHING;
    order(goal.tape);
}

static void timed(int kind) {
    int which = below(TAPES);
    const Key *k = &shared->key[which / 2];
    Tape *t = &shared->tape[which];
    goal.tape = t;
    portable = which & 1;
    // Half anywhere, half where the two halves are joined.
    int join = t->n - t->joined + t->second - t->first, extra = 0, at;
    if (below(2)) {
        int pass[] = {t->end[1] - t->base[1], t->end[3] - t->base[3]}, more = t->passes - 3;
        at = below(t->n + (Word)more * (pass[0] + pass[1]));
        if (at >= t->n) {
            int half = at - t->n >= more * pass[0], left = at - t->n - half * more * pass[0];
            at = t->base[2 * half + 1] + left % pass[half];
            extra = 1 + left / pass[half];
        }
    } else {
        at = below(join);
        at = at < t->second - t->first ? t->first + at : t->joined + at - (t->second - t->first);
    }
    for (goal.base = BASES - 1; t->base[goal.base] > at; goal.base--);
    goal.visit = t->visit[goal.base] + extra;
    goal.at = at;
    goal.anchor = anchor(t, t->base[goal.base], at);
    goal.choice = next() >> 1;
    goal.flip = next() >> 1;
    goal.kind = kind;
    if (kind == DATA) {
        Signed r = sign(k, scheme());
        assert(now.injected && r.ok == now.result);
        if (r.ok) assert(exact(k, r.sig));
        else assert(now.wiped && !r.touched && !r.remains);
        shared->data[r.ok ? EXACT : REFUSED]++;
        return;
    }
    int code;
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        // A crash is an answer: no core dump.
        assert(!prctl(PR_SET_DUMPABLE, 0));
        alarm(2);
        dup2(open("/dev/null", 1), 2);
        Signed r = sign(k, scheme());
        if (!r.ok) _exit(r.given ? REVEALING : r.touched ? STRAY : REFUSED);
        uint8_t value[512] = {0};
        reversed(value, r.sig, k->bits / 8);
        int learnt = learns(k, value);
        _exit(!learnt ? EXACT : learnt == 1 ? SPOILT : REVEALING);
    }
    assert(waitpid(pid, &code, 0) == pid);
    int end = WIFEXITED(code) && WEXITSTATUS(code) < ENDS ? WEXITSTATUS(code) : ABNORMAL;
    if (end == REVEALING)
        fprintf(stderr, "revealing: tape %d (%d-bit) at %d of %d, code %+d, choice %lx flip %lx\n",
                which, k->bits, goal.at, t->n, t->at[goal.at], goal.choice, goal.flip);
    shared->control[end]++;
}

static X509 *issue(const char *name, EVP_PKEY *public, EVP_PKEY *signer) {
    X509 *cert = X509_new();
    X509_NAME *subject = X509_NAME_new(), *issuer = X509_NAME_new();
    assert(X509_NAME_add_entry_by_txt(subject, "CN", MBSTRING_ASC, (const void *)name, -1, -1, 0));
    assert(X509_NAME_add_entry_by_txt(issuer, "CN", MBSTRING_ASC, (const void *)"signing CA", -1, -1, 0));
    assert(X509_set_version(cert, 2) && ASN1_INTEGER_set(X509_get_serialNumber(cert), 7));
    assert(X509_gmtime_adj(X509_getm_notBefore(cert), -86400) && X509_gmtime_adj(X509_getm_notAfter(cert), 86400));
    bool root = public == signer;
    X509_EXTENSION *e = X509V3_EXT_conf_nid(NULL, NULL, root ? NID_basic_constraints : NID_subject_alt_name,
                                          root ? "critical,CA:TRUE" : "DNS:alpha.test");
    assert(e && X509_add_ext(cert, e, -1) && X509_set_subject_name(cert, subject) && X509_set_issuer_name(cert, issuer));
    assert(X509_set_pubkey(cert, public) && X509_sign(cert, signer, EVP_sha256()));
    X509_EXTENSION_free(e);
    X509_NAME_free(subject);
    X509_NAME_free(issuer);
    return cert;
}

// Every handshake message the peer decrypts.
static void heard(int sent, int version, int type, const void *p, size_t n, SSL *s, void *arg) {
    (void)version;
    (void)s;
    (void)arg;
    if (sent || type != SSL3_RT_HANDSHAKE) return;
    assert(shared->sent_n + n <= sizeof shared->sent);
    memcpy(shared->sent + shared->sent_n, p, n);
    shared->sent_n += n;
}

static bool said(int type) {
    const uint8_t *p = shared->sent, *end = p + shared->sent_n;
    for (; p + 4 <= end; p += 4 + (p[1] << 16 | p[2] << 8 | p[3])) if (*p == type) return true;
    return false;
}

static const char *testdata;
static X509 *root, *leaf;

static Buffer file(const char *name, void *p, Word cap) {
    char path[512];
    snprintf(path, sizeof path, "%s/%s", testdata, name);
    FILE *f = fopen(path, "rb");
    assert(f);
    Buffer b = {p, fread(p, 1, cap, f), 0};
    assert(b.len && feof(f) && !fclose(f));
    return b;
}

// The OpenSSL side, which exits with 1 after a complete handshake.
static _Noreturn void peer(bool serves, int fd) {
    char path[2][512];
    signal(SIGPIPE, SIG_IGN);
    SSL_CTX *ctx = SSL_CTX_new(TLS_method());
    assert(ctx && SSL_CTX_set_min_proto_version(ctx, TLS1_3_VERSION));
    assert(X509_STORE_add_cert(SSL_CTX_get_cert_store(ctx), root));
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT, NULL);
    SSL_CTX_set_msg_callback(ctx, heard);
    snprintf(path[0], sizeof path[0], "%s/server/alpha.der", testdata);
    snprintf(path[1], sizeof path[1], "%s/server/alpha.p8", testdata);
    if (serves) assert(SSL_CTX_use_certificate_file(ctx, path[0], SSL_FILETYPE_ASN1) && SSL_CTX_use_PrivateKey_file(ctx, path[1], SSL_FILETYPE_ASN1));
    SSL *s = SSL_new(ctx);
    assert(s && SSL_set_fd(s, fd) && SSL_set1_sigalgs_list(s, "rsa_pss_rsae_sha256:rsa_pss_rsae_sha384:ecdsa_secp256r1_sha256"));
    assert(SSL_set1_client_sigalgs_list(s, "rsa_pss_rsae_sha256:rsa_pss_rsae_sha384"));
    if (!serves) assert(SSL_set_tlsext_host_name(s, "alpha.test") && SSL_set1_host(s, "alpha.test"));
    int done = serves ? SSL_accept(s) : SSL_connect(s);
    if (done == 1) SSL_shutdown(s);
    _exit(done == 1);
}

static Word seal(Word ctx, const Key *k, const char *uses) {
    Buffer doc = {(void *)k->doc, k->size, 0}, policy = {(void *)uses, strlen(uses), 0};
    Outcome r = hirsel_core_secret_seal(ctx, &doc, &policy, 0);
    assert(!r.status && !r.error);
    return r.value;
}

static void handshake(Word ctx, Word listener, uint16_t port, bool serves) {
    static uint8_t pem[8192], der[4096];
    const Key *k = &shared->key[0];
    uint8_t *end = der;
    Buffer chain_leaf = {der, i2d_X509(leaf, &end), 0}, *certs[] = {&chain_leaf}, chain = {certs, 1, 0}, alpn = {0}, name = {"alpha.test", 10, 0};
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    int fd = socket(AF_INET, SOCK_STREAM, 0), ready[2], code;
    assert(fd >= 0 && !pipe(ready));
    if (!serves) assert(!bind(fd, (void *)&addr, len) && !listen(fd, 1) && !getsockname(fd, (void *)&addr, &len));
    shared->sent_n = 0;
    pid_t pid = fork();
    assert(pid >= 0);
    if (!pid) {
        alarm(20);
        if (serves) {
            addr.sin_port = htons(port);
            assert(!connect(fd, (void *)&addr, len) && !getsockname(fd, (void *)&addr, &len) && write(ready[1], &addr.sin_port, 2) == 2);
        } else assert((fd = accept(fd, NULL, NULL)) >= 0);
        peer(!serves, fd);
    }
    close(fd);
    Word key = seal(ctx, k, serves ? "tls_serve" : "mtls_client_id(alpha.test)");
    Outcome r;
    if (serves) {
        uint16_t source;
        assert(read(ready[0], &source, 2) == 2);
        Address a;
        do a = hirsel_core_host_accept(ctx, listener, 0, 0, 0, 0); while (!a.status && !a.error && a.port != ntohs(source));
        assert(!a.status && !a.error);
        Word hello[] = {a.value, 0, 0, 0};
        r = hirsel_core_host_io(ctx, 224, 0, hello, 0, 0);
        assert(!r.status && !r.error);
        Word req[] = {r.value, (Word)&chain, key, (Word)&alpn, 0, 0, 0, 0, 0};
        r = hirsel_core_host_io(ctx, 224, 0, req, 3, 0);
    } else {
        Buffer roots = file("server/ca.pem", pem, sizeof pem);
        r = hirsel_core_host_connect(ctx, 2, 0, 0, 0x7f000001, ntohs(addr.sin_port), 0, 0, 0, 0);
        assert(!r.status && !r.error);
        Word req[] = {r.value, (Word)&name, 1, (Word)&roots, (Word)&alpn, 0, 0, 0, 0x100, 0, 0, 0, 0, 0, (Word)&chain, key};
        r = hirsel_core_host_io(ctx, 220, 2, req, 1, 0);
    }
    hirsel_core_secret_drop(ctx, key);
    bool faulted = goal.kind == SITE;
    assert(!r.status && r.error == (faulted ? KEY_ERROR : 0));
    if (!faulted) {
        Outcome halves = hirsel_core_net_split(ctx, r.value, 0);
        assert(!halves.status && !halves.error);
        hirsel_core_socket_drop(ctx, halves.written);
        hirsel_core_socket_drop(ctx, halves.value);
    }
    assert(waitpid(pid, &code, 0) == pid && WIFEXITED(code) && WEXITSTATUS(code) == !faulted);
    close(ready[0]);
    close(ready[1]);
    // The peer receives the flight (Certificate and CertificateVerify) only from the unfaulted run.
    assert(said(11) == !faulted && said(15) == !faulted && now.result == !faulted && now.wiped == faulted && now.injected == faulted);
    uint8_t big_end[512];
    reversed(big_end, now.held, k->bits / 8);
    for (int at = 0; at < k->bits / 8; at += 32) assert(!memmem(shared->sent, shared->sent_n, big_end + at, 32) == faulted);
    if (faulted) assert(learns(k, now.held) == (goal.site <= Q_HELD ? 2 : goal.site <= MULTIPLIER ? 3 : 1));
    shared->handshakes += faulted;
}

static uint8_t live(Word ctx, Word cfg, Word unused) {
    (void)cfg;
    (void)unused;
    const Key *k = &shared->key[0];
    Address a = hirsel_core_host_listen(ctx, 2, 0, 0, 0x7f000001, 0, 4, 0);
    assert(!a.status && !a.error && a.port);
    handler_stack();
    Word key = seal(ctx, k, "sign(rs256)");
    for (int i = -1; i < 64 * SITES; i++) {
        uint8_t message[64], out[512];
        Buffer text = {message, sizeof message, 0}, sig = {out, 1, sizeof out};
        fill(message, sizeof message);
        memset(out, 0x5a, sizeof out);
        goal.kind = NOTHING;
        if (i >= 0) aim(i % SITES, k);
        Outcome r = hirsel_core_secret_sign(ctx, key, SIGN, LIVE, &text, &sig, 0);
        if (i < 0) {
            assert(!r.status && !r.error && r.value == 256 && sig.len == 257 && exact(k, out + 1));
            continue;
        }
        assert(now.injected && now.wiped && !r.status && r.error == 2 && !r.value && !r.written && sig.len == 1);
        for (Word j = 0; j < sizeof out; j++) assert(out[j] == 0x5a);
        shared->entry++;
    }
    hirsel_core_secret_drop(ctx, key);
    for (int serves = 0; serves < 2; serves++) for (int i = -1; i < 4 * SITES; i++) {
        goal.kind = NOTHING;
        now.injected = now.wiped = false;
        if (i >= 0) aim(i % SITES, k);
        handshake(ctx, a.value, a.port, serves);
    }
    hirsel_core_socket_drop(ctx, a.value);
    return 0;
}

static void through_the_runtime(void) {
    EVP_PKEY *signer = EVP_EC_gen("P-256");
    const uint8_t *at = shared->key[0].doc;
    PKCS8_PRIV_KEY_INFO *info = d2i_PKCS8_PRIV_KEY_INFO(NULL, &at, shared->key[0].size);
    root = issue("signing CA", signer, signer);
    leaf = issue("alpha.test", EVP_PKCS82PKEY(info), signer);
    // Loopback, TLS names below .test with the test roots, and Random.
    Word grants[] = {1, 0, 3, 0}, rules[3][11] = {
        {0, 0, 0x7f000001, 32 | (1UL << 16) | (65535UL << 32)},
        {1, 0, 0x7f000001, 32 | (1UL << 16) | (65535UL << 32)},
        {2, 0, 0, (1UL << 16) | (65535UL << 32), (Word)"*.test", 6, 1}
    };
    static const uint8_t pin[] = {0x92, 0x4e, 0xd5, 0x61, 0x7f, 0x2b, 0x56, 0x74, 0x9a, 0x7b, 0x1f, 0x21, 0x74, 0xd9, 0x51, 0x09,
                                  0xb7, 0xd9, 0xbd, 0xde, 0xa1, 0x71, 0x12, 0x05, 0x55, 0x71, 0xe7, 0x14, 0xf6, 0xdc, 0x7b, 0x4e};
    memcpy((char *)rules[2] + 49, pin, sizeof pin);
    Word input[40] = {4194304, [5] = 10, [7] = (Word)grants, [8] = 2, [9] = (Word)rules, [10] = 3};
    assert(!hirsel_core_os_run(input, 0, live));
}

static Word samples, seed, stride, workers;

static void work(Word self, int stage) {
    (void)self;
    for (;;) {
        Word i = shared->next++;
        state = (seed * 0x100000001b3 + stage) * 0x10001 + i;
        if (stage == 0) {
            if (i >= KEYS) return;
            make_key(&shared->key[i], keys[i].bits, keys[i].descending);
        } else if (stage == 1) {
            if (i >= TAPES) return;
            make_tape(i);
        } else if (stage == 2) {
            if (i == 0) {
                through_the_runtime();
                return;
            }
            i--;
            if (i < 2 * samples) timed(i & 1 ? CONTROL : DATA);
            else {
                i -= 2 * samples;
                int key = 0, site = 0;
                Word step;
                while (step = keys[key].bits > 2048 ? stride : 1, i * step >= (Word)keys[key].bits / 2 * sites[site].wide) {
                    i -= (keys[key].bits / 2 * sites[site].wide + step - 1) / step;
                    if (++site == SITES) {
                        site = 0;
                        if (++key == KEYS) return;
                    }
                }
                site_fault(key, site, i * step);
            }
        }
    }
}

int main(int argc, char **argv) {
    cpu_set_t cpus;
    assert(argc == 5 && !sched_getaffinity(0, sizeof cpus, &cpus));
    seed = strtoull(argv[1], NULL, 0);
    samples = strtoull(argv[2], NULL, 0);
    stride = strtoull(argv[3], NULL, 0);
    testdata = argv[4];
    assert(stride);
    workers = CPU_COUNT(&cpus);
    shared = mmap(NULL, sizeof *shared, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANONYMOUS | MAP_NORESERVE, -1, 0);
    assert(shared != MAP_FAILED && RAND_set_rand_method(&seeded) == 1 && (bn = BN_CTX_new()));
    for (int stage = 0; stage < 3; stage++) {
        bool ok = true;
        int code;
        shared->next = 0;
        for (Word i = 0; i < workers; i++) {
            pid_t pid = fork();
            assert(pid >= 0);
            if (!pid) {
                if (stage) debug();
                work(i, stage);
                _exit(0);
            }
        }
        while (wait(&code) > 0) {
            ok = ok && code == 0;
            if (WIFSIGNALED(code)) fprintf(stderr, "a worker died of signal %d in stage %d\n", WTERMSIG(code), stage);
        }
        if (!ok) {
            fprintf(stderr, "RSA fault injection failed: seed=%lu\n", seed);
            return 1;
        }
    }
    Word revealing = shared->control[REVEALING];
    printf("RSA fault injection, seed %lu: %s\n", seed, revealing ? "failed" : "passed");
    printf("%-22s %8s %8s %8s %8s %8s\n", "sites: bits of", "p > q", "p < q", "3072", "4096", "factor");
    for (int i = 0; i < SITES; i++) {
        printf("%-22s", sites[i].name);
        for (int j = 0; j < KEYS; j++) printf(" %8lu", shared->site[j][i]);
        printf(" %8lu\n", shared->split[i]);
    }
    printf("data: %lu refused, %lu without effect\n", shared->data[REFUSED], shared->data[EXACT]);
    printf("control: %lu refused, %lu refused after a stray store, %lu without effect, %lu crashed or hung, %lu spoilt after the check, %lu revealing\n",
           shared->control[REFUSED], shared->control[STRAY], shared->control[EXACT], shared->control[ABNORMAL], shared->control[SPOILT], revealing);
    printf("refused through the runtime: %lu signatures, %lu TLS 1.3 handshakes without CertificateVerify\n", shared->entry, shared->handshakes);
    assert(shared->entry > 0 && shared->handshakes > 0);
    return revealing != 0;
}

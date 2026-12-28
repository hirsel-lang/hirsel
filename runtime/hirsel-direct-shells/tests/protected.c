// Op 254 with C bodies for most kernels, so each call shows what a kernel receives, and an
// injected clock for the issuer. The two that compare credentials come from the program named
// on the command line. The records follow the descriptor layout in README.md.
#include "protected.h"
#include <sched.h>
#include <stdlib.h>

typedef struct { Word ptr, requested, available; } Allocation;
extern void hirsel_core_secret_forget(Word);
extern Word hirsel_core_entry_grant(Word, uint8_t, Word);
extern Word hirsel_core_secret_share(Word, Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern void hirsel_core_cancel(Word, Word);
extern Word __real_hirsel_core_host_clock_gettime(Word, Word *);

#define TEXT(s) {(void *)(s), sizeof(s) - 1, 0}
#define ROLE(s) (s), sizeof(s) - 1
#define OP(mode, handle, words) hirsel_core_host_io(ctx, 254, (handle), (words), (mode), 7)

static Word wall = 1800000000000, draws, runs, held, context;
static _Atomic Word child;
static uint8_t seen[65536];
static Word seen_len;

Word __wrap_hirsel_core_host_clock_gettime(Word which, Word *ts) {
    if (which) return __real_hirsel_core_host_clock_gettime(which, ts);
    ts[0] = wall / 1000;
    ts[1] = wall % 1000 * 1000000;
    return 0;
}

Word __wrap_hirsel_core_host_getrandom(uint8_t *p, Word n, Word flags) {
    (void)flags;
    draws++;
    memset(p, 0xd7, n);
    return n;
}

#define MARK 0x5ec7e75ec7e75ec7
#define SPILLED 8192
#define BELOW 8192
#define VECTORS 32
typedef struct { Word general[18], low[VECTORS], high[VECTORS]; } Left;
// Writes MARK in each word below its caller's stack pointer, `spilled` bytes deep, and in
// every register it may lose. Returns the first byte of `a`.
extern uint8_t spill(const View *);
// Calls spill, then hirsel_core_secret_forget, and tells what the registers hold.
extern void spill_and_forget(const View *, Word depth, Left *);
// Calls a kernel and tells the stack pointer it was called with.
extern uint8_t called(const View *, Kernel, Word *);
Word spilled, wide;
#ifdef __x86_64__
#define EACH(x) x(0) x(1) x(2) x(3) x(4) x(5) x(6) x(7) x(8) x(9) x(10) x(11) x(12) x(13) x(14) x(15)
#define FILL(n) "movq %rdx, %xmm" #n "; punpcklqdq %xmm" #n ", %xmm" #n "\n"
#define WIDEN(n) "vinsertf128 $1, %xmm" #n ", %ymm" #n ", %ymm" #n "\n"
#define KEEP(n) "movq %xmm" #n ", 144+8*" #n "(%rbx); movhps %xmm" #n ", 400+8*" #n "(%rbx)\n"
#define KEEP_WIDE(n) "vextractf128 $1, %ymm" #n ", %xmm" #n "; movq %xmm" #n ", 272+8*" #n "(%rbx)\n"
__asm__(
    ".text\n.globl spill\nspill:\n"
    "movq 48(%rdi), %rsi; movzbl (%rsi), %esi\n"
    "movabsq $0x5ec7e75ec7e75ec7, %rdx\n"
    "leaq 8(%rsp), %rax; subq spilled(%rip), %rax\n"
    "1: movq %rdx, (%rax); addq $8, %rax; cmpq %rsp, %rax; jb 1b\n"
    EACH(FILL)
    "cmpq $0, wide(%rip); je 2f\n"
    EACH(WIDEN)
    "2: movl %esi, %eax\n"
    "movq %rdx, %rcx; movq %rdx, %rsi; movq %rdx, %rdi\n"
    "movq %rdx, %r8; movq %rdx, %r9; movq %rdx, %r10; movq %rdx, %r11; ret\n"
    ".globl spill_and_forget\nspill_and_forget:\n"
    "pushq %rbx; pushq %r12; pushq %r13\n"
    "movq %rsi, %r12; movq %rdx, %rbx\n"
    "call spill; movq %r12, %rdi; call hirsel_core_secret_forget\n"
    "movq %rax, 0(%rbx); movq %rcx, 8(%rbx); movq %rdx, 16(%rbx); movq %rsi, 24(%rbx)\n"
    "movq %rdi, 32(%rbx); movq %r8, 40(%rbx); movq %r9, 48(%rbx); movq %r10, 56(%rbx); movq %r11, 64(%rbx)\n"
    EACH(KEEP)
    "cmpq $0, wide(%rip); je 1f\n"
    EACH(KEEP_WIDE)
    "vzeroupper\n"
    "1: popq %r13; popq %r12; popq %rbx; ret\n"
    ".globl called\ncalled:\n"
    "subq $8, %rsp; movq %rsp, (%rdx); call *%rsi; addq $8, %rsp; ret\n");
#else
#define EACH(x) x(0) x(1) x(2) x(3) x(4) x(5) x(6) x(7) x(16) x(17) x(18) x(19) x(20) x(21) x(22) x(23) \
    x(24) x(25) x(26) x(27) x(28) x(29) x(30) x(31)
#define UPPER(x) x(8) x(9) x(10) x(11) x(12) x(13) x(14) x(15)
#define FILL(n) "dup v" #n ".2d, x9\n"
#define FILL_UPPER(n) "mov v" #n ".d[1], x9\n"
#define KEEP(n) "str d" #n ", [x19, #144+8*" #n "]; mov x9, v" #n ".d[1]; str x9, [x19, #400+8*" #n "]\n"
#define KEEP_UPPER(n) "mov x9, v" #n ".d[1]; str x9, [x19, #400+8*" #n "]\n"
__asm__(
    ".text\n.globl spill\nspill:\n"
    "ldr x10, [x0, #48]; ldrb w0, [x10]\n"
    "adrp x11, spilled; ldr x11, [x11, #:lo12:spilled]\n"
    "ldr x9, =0x5ec7e75ec7e75ec7\n"
    "sub x12, sp, x11; mov x13, sp\n"
    "1: str x9, [x12], #8; cmp x12, x13; b.lo 1b\n"
    EACH(FILL) UPPER(FILL_UPPER)
    "mov x1, x9; mov x2, x9; mov x3, x9; mov x4, x9; mov x5, x9; mov x6, x9; mov x7, x9; mov x8, x9\n"
    "mov x10, x9; mov x11, x9; mov x12, x9; mov x13, x9; mov x14, x9; mov x15, x9; mov x16, x9; mov x17, x9; ret\n"
    ".globl spill_and_forget\nspill_and_forget:\n"
    "stp x29, x30, [sp, #-32]!; stp x19, x20, [sp, #16]\n"
    "mov x20, x1; mov x19, x2\n"
    "bl spill; mov x0, x20; bl hirsel_core_secret_forget\n"
    "stp x0, x1, [x19, #0]; stp x2, x3, [x19, #16]; stp x4, x5, [x19, #32]; stp x6, x7, [x19, #48]\n"
    "stp x8, x9, [x19, #64]; stp x10, x11, [x19, #80]; stp x12, x13, [x19, #96]; stp x14, x15, [x19, #112]\n"
    "stp x16, x17, [x19, #128]\n"
    EACH(KEEP) UPPER(KEEP_UPPER)
    "ldp x19, x20, [sp, #16]; ldp x29, x30, [sp], #32; ret\n"
    ".globl called\ncalled:\n"
    "stp x29, x30, [sp, #-16]!; mov x9, sp; str x9, [x2]; blr x1; ldp x29, x30, [sp], #16; ret\n");
#endif

static __attribute__((always_inline)) inline Word *stack(void) {
    Word sp;
#ifdef __x86_64__
    __asm__ volatile("mov %%rsp, %0" : "=r"(sp));
#else
    __asm__ volatile("mov %0, sp" : "=r"(sp));
#endif
    return (Word *)sp;
}

// Compares by the complement: a register of this program that held MARK would be found as well.
static volatile Word unmark = ~MARK;
static __attribute__((always_inline)) inline int marked(Word w) { return !~(w ^ unmark); }

// Fills the dead stack, runs a statement and counts the words of MARK that it leaves there.
#define SEARCH(marks, statement) do { \
    volatile Word *base_ = stack() - BELOW; \
    for (Word i_ = 0; i_ < BELOW; i_++) base_[i_] = 0; \
    statement; \
    marks = 0; \
    for (Word i_ = 0; i_ < BELOW; i_++) marks += marked(base_[i_]); \
} while (0)

// The helper clears just what it is told of the stack, and every register a call may lose.
static void forgets(void) {
#ifdef __x86_64__
    wide = __builtin_cpu_supports("avx") != 0;
#endif
    static const Word depths[] = {1024, 4096, 40000};
    uint8_t zero = 0;
    View v[3] = {[2] = {&zero, 1, 0}};
    for (unsigned i = 0; i < 3; i++) for (Word extra = 0; extra < 2; extra++) {
        Left left = {0};
        unsigned marks;
        spilled = depths[i] + 8 * extra;
        SEARCH(marks, spill_and_forget(v, depths[i], &left));
        const Word *held = left.general;
        for (Word k = 0; k < sizeof left / 8; k++) {
            if (marked(held[k])) fprintf(stderr, "register word %lu survives\n", k);
            assert(!marked(held[k]));
        }
        if (marks != extra) fprintf(stderr, "depth %lu leaves %u words\n", depths[i], marks);
        assert(marks == extra);
    }
}

// Runs a compiled kernel and holds the stack it touches to the depth its descriptor states.
static uint8_t measured(const char *name, Kernel kernel, const View *v, Word depth) {
    Word sp;
    volatile Word *base = stack() - BELOW;
    for (Word i = 0; i < BELOW; i++) base[i] = MARK;
    uint8_t status = called(v, kernel, &sp);
    Word at = 0;
    while (base[at] == MARK) at++;
    Word used = sp - (Word)&base[at];
    if (used > depth) fprintf(stderr, "%s takes %lu bytes of stack and states %lu\n", name, used, depth);
    assert(used <= depth);
    return status;
}

// Views: one input, witness, a, b, scratch, stage.
static uint8_t observe(const View *v) {
    runs++;
    assert(v[0].len <= sizeof seen && !v[0].cap);
    memcpy(seen, v[0].data, seen_len = v[0].len);
    return 0;
}
static uint8_t expand(const View *v) {
    runs++;
    assert(v[1].len == 0 && v[4].len == 0 && v[5].cap == v[5].len);
    for (Word i = 0; i < v[5].len; i++)
        v[5].data[i] = v[0].data[i % v[0].len] ^ v[2].data[i % v[2].len] ^ v[3].data[i % v[3].len] ^ i;
    return 0;
}
// A tag word, two 16-byte children and 3 disclosed bytes, from a 16-byte witness.
static uint8_t split(const View *v) {
    runs++;
    assert(v[1].len == 16 && !v[1].cap && v[4].len == 5 && v[4].cap == 5 && v[5].len == 43);
    for (Word i = 0; i < 5; i++) assert(!v[4].data[i]);
    for (Word i = 0; i < 43; i++) assert(!v[5].data[i]);
    memset(v[4].data, 9, 5);
    v[5].data[0] = v[2].data[0];
    memcpy(v[5].data + 8, v[0].data, 16);
    memcpy(v[5].data + 24, v[1].data, 16);
    memcpy(v[5].data + 40, "pub", 3);
    return v[2].data[0] == 9;
}
// The holder drops its designation while the kernel borrows the bytes.
static uint8_t orphan(const View *v) {
    hirsel_core_secret_drop(context, held);
    assert(!hirsel_core_secret_share(context, held));
    return observe(v);
}
static uint8_t cancelling(const View *v) {
    (void)v;
    runs++;
    hirsel_core_cancel(context, held);
    return 0;
}
static uint8_t validate(const View *v) {
    assert(v[0].len == 168 && v[2].len == 104 && v[5].len == 105);
    int valid = !memcmp(v[0].data, v[2].data, 104);
    memcpy(v[5].data, v[0].data + 104, 64);
    v[5].data[64] = valid;
    memcpy(v[5].data + 65, v[0].data + 56, 40);
    return 0;
}
static uint8_t first(const View *v) { memcpy(v[5].data, v[0].data, 32); return 0; }
static uint8_t second(const View *v) { memcpy(v[5].data, v[0].data + 32, 32); return 0; }
static Kernel same_access, same_refresh;
static uint32_t access_depth, refresh_depth;
static uint8_t compare_access(const View *v) { runs++; return same_access(v); }
static uint8_t compare_refresh(const View *v) { runs++; return same_refresh(v); }

#define TAKE_ACCESS "f2baa7d8935a98ef64ec3e985c677eb6d785ea1dc4ab862fcc3bb2db2bf29820"
#define TAKE_REFRESH "365a6437521263ad133839e84494c00fc006ebfa7c97bc1989508a29fdcfb474"
#define LAB "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff"
#define OTHER "00112233445566778899aabbccddeeff00112233445566778899aabbccddeefe"
#define PAIR "ead35a94efdaca29bbc2079d6d27131bd2ac53a288a0874fa3bbf186a4f75db8"
// The same two credentials when the record held them as Bytes.
#define BYTES_PAIR "996e23b1ade8ef1ded7dcec8271150831837bcef7488fd99b71fa56d0b6d9f19"

enum { VALIDATE, TAKE_A, TAKE_R, SAME_A, SAME_R, DERIVE, SEE, SPLIT, SEE_LAB, ORPHAN, CANCELLING, SEE_32, SEE_PAIR,
       SEE_OTHER, UNLINKED, OLD, BOTTOMLESS, SPILL, OPERATOR, UPDATE, TAPED, ROWS };
static Row rows[ROWS + 1];
static Table table = {ROWS, rows};

static Input inputs[][2] = {
    [VALIDATE] = {{.len = 168, .role = ROLE("source:validate_reply"), .issuer = 2}},
    [TAKE_A] = {{.len = 64, .role = ROLE("pair:issue_access"), .issuer = 2}},
    [TAKE_R] = {{.len = 64, .role = ROLE("pair:issue_refresh"), .issuer = 2}},
    [SAME_A] = {{.len = 32, .role = ROLE("access:use_access"), .issuer = 2},
                {.len = 32, .role = ROLE("reference:access_reference"), .issuer = 2}},
    [SAME_R] = {{.len = 32, .role = ROLE("refresh:renew"), .issuer = 2},
                {.len = 32, .role = ROLE("reference:refresh_reference"), .issuer = 2}},
    [DERIVE] = {{.len = ANY, .role = ROLE("ikm:kdf")}},
    [SEE] = {{.len = ANY, .role = ROLE("key:mac")}},
    [SPLIT] = {{.len = 16, .role = ROLE("key:kdf")}},
    [SEE_LAB] = {{.len = 16, .role = ROLE("half:open"), .issuer = 2}},
    [ORPHAN] = {{.len = ANY, .role = ROLE("key:mac")}},
    [CANCELLING] = {{.len = ANY, .role = ROLE("key:mac")}},
    [SEE_32] = {{.len = 32, .role = ROLE("key:mac")}},
    [SEE_PAIR] = {{.len = 16, .role = ROLE("half:open"), .issuer = 2}},
    [SEE_OTHER] = {{.len = 16, .role = ROLE("half:open"), .issuer = 2}},
    [UNLINKED] = {{.len = ANY, .role = ROLE("key:mac")}},
    [OLD] = {{.len = ANY, .role = ROLE("key:mac")}},
    [BOTTOMLESS] = {{.len = ANY, .role = ROLE("key:mac")}},
    [SPILL] = {{.len = ANY, .role = ROLE("key:mac")}},
    [OPERATOR] = {{.len = ANY, .role = ROLE("key:mac"), .issuer = 1}},
    [UPDATE] = {{.len = ANY, .role = ROLE("key:mac"), .mode = 1}},
    [TAPED] = {{.len = ANY, .role = ROLE("key:mac")}},
};
static Output pair = {.len = 64, .rights = ROLE(TAKE_REFRESH ":pair:issue_refresh " TAKE_ACCESS ":pair:issue_access"), .parents = 1};
static const Output access_out = {.len = 32, .rights = ROLE(ACCESS ":access:use_access"), .parents = 1};
static const Output refresh_out = {.len = 32, .rights = ROLE(REFRESH ":refresh:renew"), .parents = 1};
static const Output derived = {.len = ANY, .parents = 1};
static const Output halves[2] = {{.at = 8, .len = 16, .rights = ROLE(LAB ":half:open"), .parents = 1},
                                 {.at = 24, .len = 16, .rights = ROLE(LAB ":half:open")}};
static const Word masks[] = {1, 3};

static void row(int i, const char *contract, Kernel entry, uint32_t outputs, const Output *output, Word disclosed, Word stage) {
    rows[i] = (Row){.version = 2, .inputs = 1, .outputs = outputs, .updated = NONE, .depth = ROOMY, .disclosed = disclosed, .stage = stage,
                    .steps = 1, .entry = entry, .input = inputs[i], .output = output};
    hex(rows[i].contract, contract);
}

static void build(void) {
    hex(pair.layout, PAIR);
    hex(inputs[TAKE_A][0].layout, PAIR);
    hex(inputs[TAKE_R][0].layout, PAIR);
    hex(inputs[SEE_PAIR][0].layout, PAIR);
    row(VALIDATE, SOURCE, validate, 1, &pair, 41, 105);
    row(TAKE_A, TAKE_ACCESS, first, 1, &access_out, 0, 32);
    row(TAKE_R, TAKE_REFRESH, second, 1, &refresh_out, 0, 32);
    row(SAME_A, ACCESS, compare_access, 0, 0, 1, 1);
    row(SAME_R, REFRESH, compare_refresh, 0, 0, 1, 1);
    rows[SAME_A].inputs = rows[SAME_R].inputs = 2;
    row(DERIVE, LAB, expand, 1, &derived, 0, 0);
    rows[DERIVE].record = 1;
    rows[DERIVE].steps = 101;
    rows[DERIVE].per = 3;
    rows[DERIVE].block = 64;
    row(SPLIT, LAB, split, 2, halves, 3, 43);
    rows[SPLIT].witness = 16;
    rows[SPLIT].scratch = 5;
    rows[SPLIT].variants = masks;
    rows[SPLIT].variant_count = 2;
    for (int i = SEE; i < ROWS; i++) if (i != SPLIT) row(i, LAB, observe, 0, 0, 0, 0);
    rows[ORPHAN].entry = orphan;
    rows[CANCELLING].entry = cancelling;
    hex(rows[SEE_OTHER].contract, OTHER);
    rows[UNLINKED].version = 0;
    rows[OLD].version = 1;
    rows[BOTTOMLESS].depth = 0;
    rows[SPILL].entry = spill;
    rows[SPILL].depth = SPILLED;
    rows[TAPED].record = 1;
    rows[ROWS] = rows[SEE];
}

static Word ok(Outcome r) {
    assert(!r.status && !r.error);
    return r.value;
}

static Word seal(Word ctx, const void *p, Word n, const char *uses) {
    Buffer key = {(void *)p, n, 0}, policy = {(void *)uses, strlen(uses), 0};
    return ok(hirsel_core_secret_seal(ctx, &key, &policy, 0));
}

static Outcome invoke(Word ctx, int i, const Word *keys, Operands o, void *out) {
    Word words[] = {(Word)&rows[i], (Word)keys, (Word)&o, (Word)out};
    return OP(0, 0, words);
}

// A refusal runs no kernel, draws nothing and leaves the destination alone.
static Outcome refuse(Word ctx, int i, Word key, Operands o, Word error) {
    uint8_t out[64], before[64];
    Word ran = runs, drew = draws;
    memset(out, 0xa5, 64);
    memset(before, 0xa5, 64);
    Outcome r = invoke(ctx, i, &key, o, out);
    if (r.status || r.error != error) fprintf(stderr, "row %d: status %u error %lu, expected %lu\n", i, r.status, r.error, error);
    assert(!r.status && r.error == error && runs == ran && draws == drew && !memcmp(out, before, 64));
    return r;
}

static void see(Word ctx, int i, Word key, const void *bytes, Word n) {
    ok(invoke(ctx, i, &key, (Operands){0}, 0));
    assert(seen_len == n && !memcmp(seen, bytes, n));
}

static const char raw[] = "0123456789abcdef";

static uint8_t inside(Word ctx, Word *out, Word *input) {
    (void)out;
    context = ctx;
    Word key = seal(ctx, raw, 16, "mac");
    // The other worker may start this task before spawn returns.
    while (!(held = child)) sched_yield();
    Outcome r = invoke(ctx, CANCELLING, &key, (Operands){0}, 0);
    assert(r.status == 1 && !r.value && !r.error);
    r = invoke(ctx, SEE, &key, (Operands){0}, 0);
    assert(r.status == 1 && runs == *input + 1);
    return r.status;
}

static uint8_t calls(Word ctx, Word cfg, Word unused) {
    (void)unused;
    context = ctx;
    Word key = seal(ctx, raw, 16, "mac kdf"), mac = seal(ctx, raw, 16, "mac"), kdf = seal(ctx, raw, 16, "kdf");
    Operands none = {0}, wide = {.a = "xyz", .a_len = 3, .b = "pq", .b_len = 2, .n = 16, .uses = ROLE("mac")};
    see(ctx, SEE, key, raw, 16);

    // SECRET-2: a secret may be longer than a secret fn takes. The refusal states the limit and
    // not the length.
    static uint8_t large[1 << 20];
    static const struct { Word n, error; } sizes[] = {{65536, 0}, {65537, 4}, {sizeof large, 4}};
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        Word big = seal(ctx, large, sizes[i].n, "mac");
        if (sizes[i].error) {
            Outcome r = refuse(ctx, SEE, big, none, 4);
            assert(r.value == 65537 && r.written == 65536);
            refuse(ctx, DERIVE, big, wide, 1);
        } else {
            see(ctx, SEE, big, large, sizes[i].n);
        }
        hirsel_core_secret_drop(ctx, big);
    }

    // Every length an open output takes: a bounded nonce, then 16 to 255 SHA-256 blocks.
    static const struct { Word n; const char *uses; Word error; } lengths[] = {
        {16, "mac", 0}, {8160, "mac", 0}, {0, "mac", 2}, {15, "mac", 2}, {8161, "mac", 2}, {ANY, "mac", 2},
        {16, "", 2}, {16, "wrap", 2}, {16, LAB ":half:open", 2}};
    for (unsigned i = 0; i < sizeof lengths / sizeof *lengths; i++) {
        Operands o = wide;
        o.n = lengths[i].n;
        o.uses = lengths[i].uses;
        o.uses_len = strlen(o.uses);
        if (lengths[i].error) {
            refuse(ctx, DERIVE, key, o, lengths[i].error);
            continue;
        }
        Word words[2] = {0, ANY};
        uint8_t want[8160];
        for (Word k = 0; k < o.n; k++) want[k] = raw[k % 16] ^ "xyz"[k % 3] ^ "pq"[k % 2] ^ k;
        ok(invoke(ctx, DERIVE, &key, o, words));
        assert(words[0] && words[0] != key && words[1] == ANY);
        see(ctx, SEE, words[0], want, o.n);
        refuse(ctx, DERIVE, words[0], wide, 1);
        hirsel_core_secret_drop(ctx, words[0]);
        assert(!hirsel_core_secret_share(ctx, words[0]));
    }

    // The site paid one step. Five ordinary bytes make one block, 65 make two.
    static const char ordinary[62];
    for (Word extra = 0; extra < 2; extra++) {
        Operands o = wide;
        o.a = ordinary;
        o.a_len = extra ? 63 : 3;
        Word child, *fuel = (Word *)(ctx + 16), left = *fuel;
        assert(left > 1000);
        ok(invoke(ctx, DERIVE, &key, o, &child));
        assert(left - *fuel == 103 + 3 * extra);
        hirsel_core_secret_drop(ctx, child);
    }

    // Capability, issuer, contract, payload type, length and linkage each refuse alone.
    refuse(ctx, SEE, kdf, none, 1);
    refuse(ctx, DERIVE, mac, wide, 1);
    refuse(ctx, SEE, 0, none, 1);
    refuse(ctx, SEE, 3, none, 1);
    refuse(ctx, SEE_32, key, none, 2);
    refuse(ctx, SEE_32, kdf, none, 1);
    refuse(ctx, UNLINKED, key, none, 1);
    refuse(ctx, OLD, key, none, 1);
    refuse(ctx, BOTTOMLESS, key, none, 1);
    refuse(ctx, ROWS, key, none, 1);
    refuse(ctx, OPERATOR, key, none, 1);
    refuse(ctx, UPDATE, key, none, 1);
    refuse(ctx, SEE, key, (Operands){.n = 1}, 2);
    refuse(ctx, SEE, key, (Operands){.uses = ROLE("mac")}, 2);
    refuse(ctx, SEE, key, (Operands){.a_len = 1}, 2);
    Word words[] = {(Word)&rows[SEE], (Word)&key, (Word)&none, 0};
    assert(OP(0, 24, words).error == 1 && OP(10, 0, words).error == 1 && OP(0, 0, 0).error == 1);

    // The witness is live entropy only. Tag 0 publishes one child, 1 both, others none.
    Operands o = {.a = "\0", .a_len = 1, .random = 0};
    refuse(ctx, SPLIT, kdf, o, 1);
    o.random = 3;
    refuse(ctx, SPLIT, kdf, o, 1);
    o.random = 4;
    refuse(ctx, SPLIT, mac, o, 1);
    for (uint8_t tag = 0; tag < 3; tag++) {
        uint8_t out[20], drawn[16];
        Word ids[2];
        memset(out, 0xa5, sizeof out);
        memset(drawn, 0xd7, 16);
        o.a = &tag;
        ok(invoke(ctx, SPLIT, &kdf, o, out));
        memcpy(ids, out, 16);
        assert(!memcmp(out + 16, "pub\xa5", 4) && !!ids[0] == (tag < 2) && !!ids[1] == (tag == 1));
        if (ids[0]) see(ctx, SEE_LAB, ids[0], raw, 16);
        if (ids[1]) see(ctx, SEE_LAB, ids[1], drawn, 16);
        for (int i = 0; i < 2; i++) if (ids[i]) {
            // The same words of another contract, or on another payload type, carry nothing.
            refuse(ctx, SEE_OTHER, ids[i], none, 1);
            refuse(ctx, SEE_PAIR, ids[i], none, 1);
            refuse(ctx, SEE, ids[i], none, 1);
            Buffer all = TEXT("mac kdf");
            assert(hirsel_core_secret_narrow(ctx, ids[i], &all, 0).error == 1);
            hirsel_core_secret_drop(ctx, ids[i]);
        }
    }
    Buffer bytes = {(void *)raw, 16, 0}, forged = TEXT(LAB ":half:open");
    assert(hirsel_core_secret_seal(ctx, &bytes, &forged, 0).error);

    // A failed kernel publishes nothing and returns the whole charge: two children of
    // 16 + 32 bytes, then witness 16, scratch 5 and stage 43.
    uint8_t out[20], before[20];
    memset(before, 0xa5, sizeof before);
    memcpy(out, before, sizeof out);
    o.a = "\x09";
    assert(hirsel_core_limit_enter(ctx, 160).ptr);
    for (int i = 0; i < 2; i++) {
        Outcome r = invoke(ctx, SPLIT, &kdf, o, out);
        assert(r.status == 1 && !r.value && !r.error && !memcmp(out, before, sizeof out));
    }
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_limit_enter(ctx, 159).ptr);
    for (int i = 0; i < 2; i++) {
        Outcome r = refuse(ctx, SPLIT, kdf, o, 4);
        assert(r.value == 64 && r.written == 63);
    }
    hirsel_core_limit_exit(ctx);

    // SECRET-2: a kernel's frames go when it returns, whatever it returns. A word below its
    // depth stays, which shows that this search finds one.
    for (Word extra = 0; extra < 2; extra++) for (uint8_t verdict = 0; verdict < 2; verdict++) {
        spilled = SPILLED + 8 * extra;
        Outcome r;
        unsigned marks;
        SEARCH(marks, r = invoke(ctx, SPILL, &key, (Operands){.a = &verdict, .a_len = 1}, 0));
        assert(r.status == verdict && !r.error);
        if (marks != extra) fprintf(stderr, "a kernel that returned %u left %u words\n", verdict, marks);
        assert(marks == extra);
    }

    // Class 0 refuses while a provider records. Class 1 does not.
    Word *provider = (Word *)(cfg + 40), live = *provider;
    *provider = cfg;
    refuse(ctx, SEE, key, none, 1);
    Outcome taped = invoke(ctx, TAPED, &key, none, 0);
    *provider = live;
    assert(!taped.status && !taped.error);

    held = seal(ctx, raw, 16, "mac");
    see(ctx, ORPHAN, held, raw, 16);

    Value word = {8, 8, 8, 0};
    Word before_runs = runs, value = 0;
    Spawn s = hirsel_core_spawn(ctx, 2000, 65536, &before_runs, inside, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    child = s.task;
    Join j = hirsel_core_join(ctx, s.task, &value, 1);
    assert(!j.status && j.kind == 2 && runs == before_runs + 1);
    if (j.causes) hirsel_core_causes_drop(j.causes);
    return 0;
}

static uint8_t absent(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    refuse(ctx, SEE, seal(ctx, raw, 16, "mac"), (Operands){0}, 1);
    return 0;
}

static Word cred, at_clock, until[3];

static Outcome begin(Word ctx, Word generation, Word attempt, Buffer *expected) {
    Word words[] = {generation, attempt, (Word)expected, until[0], until[1], until[2]};
    return OP(1, cred, words);
}
static Outcome reference(Word ctx, Word key, Word generation, Word role) {
    Word words[] = {key, generation, role, until[0], until[1], until[2]};
    return OP(2, cred, words);
}
static Outcome commit(Word ctx, const Word *pair, Word generation, Word attempt) {
    Word words[] = {pair[0], pair[1], generation, attempt, until[0], until[1], until[2]};
    return OP(3, cred, words);
}
static Outcome use(Word ctx, Word key, Word generation) {
    Word words[] = {key, generation, until[0], until[1], until[2]};
    return OP(4, cred, words);
}
static void fails(Outcome r, Word error) {
    if (r.status || r.error != error) fprintf(stderr, "status %u error %lu, expected %lu\n", r.status, r.error, error);
    assert(!r.status && r.error == error && !r.value);
}

// Take a begun reply apart into its access and refresh credentials.
static void children(Word ctx, Word source, Buffer *expected, Word *keys) {
    struct { Word id; uint8_t facts[41]; } both;
    Operands o = {.a = expected->data, .a_len = expected->len};
    ok(invoke(ctx, VALIDATE, &source, o, &both));
    assert(both.id && both.facts[0] == 1);
    // The same bytes and rights under another layout are no pair.
    struct { Word id; uint8_t facts[41]; } stale;
    hex(pair.layout, BYTES_PAIR);
    ok(invoke(ctx, VALIDATE, &source, o, &stale));
    hex(pair.layout, PAIR);
    refuse(ctx, TAKE_A, stale.id, (Operands){.n = 32}, 1);
    refuse(ctx, TAKE_R, stale.id, (Operands){.n = 32}, 1);
    hirsel_core_secret_drop(ctx, stale.id);
    ok(invoke(ctx, TAKE_A, &both.id, (Operands){.n = 32}, &keys[0]));
    ok(invoke(ctx, TAKE_R, &both.id, (Operands){.n = 32}, &keys[1]));
    hirsel_core_secret_drop(ctx, both.id);
    hirsel_core_secret_drop(ctx, source);
}

static void obtain(Word ctx, Word generation, Word attempt, Word *keys) {
    Word header[14] = {0x3130455243524948, 101, 103, generation + 1, attempt, wall, generation + 1, 7, 11, 1,
                       wall + 30000, generation + 1, attempt, ANY}, got[14];
    memset(got, 0xff, sizeof got);
    Buffer expected = {got, 0, 104};
    children(ctx, ok(begin(ctx, generation, attempt, &expected)), &expected, keys);
    assert(expected.len == 104 && !memcmp(got, header, sizeof got));
}

static uint8_t matches(Word ctx, int i, Word key, Word other) {
    Word keys[] = {key, other};
    uint8_t out[2] = {7, 7};
    ok(invoke(ctx, i, keys, (Operands){0}, out));
    assert(out[1] == 7);
    return out[0];
}

// The wrong role is refused before the comparison, on either side.
static void crossed(Word ctx, int i, Word key, Word other) {
    Word keys[] = {key, other}, ran = runs;
    uint8_t out = 7;
    fails(invoke(ctx, i, keys, (Operands){0}, &out), 1);
    assert(out == 7 && runs == ran);
}

// An issuer refuses an old credential before it compares, so no program gets an unequal pair
// this far. One changed bit anywhere must do.
static int misjudged(const char *name, Kernel same, Word depth) {
    int wrong = 0;
    for (int bit = -1; bit < 256; bit++) {
        uint8_t value[32], reference[32], verdict = 7;
        for (int i = 0; i < 32; i++) value[i] = reference[i] = 37 * i + 11;
        if (bit >= 0) value[bit / 8] ^= 1 << bit % 8;
        View v[7] = {{value, 32, 0}, {reference, 32, 0}, [6] = {&verdict, 1, 1}};
        if (!measured(name, same, v, depth) && verdict == (bit < 0)) continue;
        if (!wrong++) fprintf(stderr, "%s: verdict %u for a difference in bit %d\n", name, verdict, bit);
    }
    return wrong;
}

static uint8_t issued(Word ctx, Word cfg, Word out) {
    (void)out;
    cred = hirsel_core_entry_grant(cfg, 14, 0);
    at_clock = hirsel_core_entry_grant(cfg, 2, 0);
    uint8_t space[104];
    Buffer room = {space, 0, 104}, tight = {space, 0, 103}, used = {space, 1, 104};
    Word one[2], two[2];
    assert(cred);

    // Nothing here starts an issue, so the fresh issuer still answers the first request.
    fails(begin(ctx, 0, 0, &tight), 1);
    fails(begin(ctx, 0, 0, &used), 1);
    fails(begin(ctx, 1, 0, &room), 1);
    fails(begin(ctx, 0, 1, &room), 1);
    until[0] = 1, until[1] = at_clock, until[2] = 0;
    fails(begin(ctx, 0, 0, &room), 1);
    until[1] = at_clock + 1, until[2] = ANY;
    fails(begin(ctx, 0, 0, &room), 1);
    until[0] = 2, until[1] = at_clock;
    fails(begin(ctx, 0, 0, &room), 1);
    Word right = cred;
    until[0] = 0;
    cred = at_clock;
    fails(begin(ctx, 0, 0, &room), 1);
    cred = right;
    Word *provider = (Word *)(cfg + 40), live = *provider;
    *provider = cfg;
    fails(begin(ctx, 0, 0, &room), 1);
    *provider = live;
    Word seven = 7, fetch[] = {(Word)&room, (Word)&tight, 0, 0, 0};
    assert(!room.len && hirsel_core_host_io(ctx, 223, cred, fetch, 0, 0).error == 6);
    fails(use(ctx, seven, 0), 1);

    until[0] = 1, until[2] = ANY;
    obtain(ctx, 0, 0, one);
    fails(use(ctx, one[0], 1), 2);
    fails(begin(ctx, 0, 0, &room), 2);
    ok(commit(ctx, one, 1, 0));
    ok(use(ctx, one[0], 1));
    fails(use(ctx, one[0], 2), 1);
    fails(use(ctx, one[1], 1), 1);
    fails(reference(ctx, one[0], 1, 2), 1);
    fails(reference(ctx, one[1], 1, 1), 1);
    fails(reference(ctx, one[0], 1, 0), 1);
    Word a = ok(reference(ctx, one[0], 1, 1)), r = ok(reference(ctx, one[1], 1, 2));
    assert(matches(ctx, SAME_A, one[0], a) == 1 && matches(ctx, SAME_R, one[1], r) == 1);
    crossed(ctx, SAME_A, one[1], a);
    crossed(ctx, SAME_A, one[0], r);
    crossed(ctx, SAME_R, one[0], r);
    crossed(ctx, SAME_R, one[1], a);
    fails(use(ctx, a, 1), 1);

    // The access credential ends at 30 s and the refresh credential does not.
    wall += 29999;
    ok(use(ctx, one[0], 1));
    wall++;
    fails(use(ctx, one[0], 1), 3);
    fails(reference(ctx, one[0], 1, 1), 3);
    hirsel_core_secret_drop(ctx, ok(reference(ctx, one[1], 1, 2)));
    wall -= 30001;
    fails(use(ctx, one[0], 1), 1);
    wall += 30001;

    // A renewal needs a later attempt and retires the generation it follows.
    fails(begin(ctx, 1, 0, &room), 1);
    fails(begin(ctx, 2, 1, &room), 1);
    obtain(ctx, 1, 1, two);
    ok(commit(ctx, two, 2, 1));
    ok(use(ctx, two[0], 2));
    fails(use(ctx, one[0], 1), 1);
    fails(use(ctx, one[0], 2), 1);
    fails(reference(ctx, one[1], 2, 2), 1);
    assert(!matches(ctx, SAME_A, two[0], a) && !matches(ctx, SAME_R, two[1], r));

    // The binding names the bytes without holding them.
    Word copy = hirsel_core_secret_share(ctx, two[0]);
    hirsel_core_secret_drop(ctx, two[0]);
    ok(use(ctx, copy, 2));
    hirsel_core_secret_drop(ctx, copy);
    assert(!hirsel_core_secret_share(ctx, copy));
    fails(use(ctx, copy, 2), 1);
    return 0;
}

// Each rejected commit closes the issuer for good.
static int fault;
static uint8_t rejected(Word ctx, Word cfg, Word out) {
    (void)out;
    cred = hirsel_core_entry_grant(cfg, 14, 0);
    Word keys[2], space[13], generation = 1, attempt = 0;
    Buffer room = {space, 0, 104};
    until[0] = 0;
    if (fault == 5) {
        // The reply charges 168 + 32 bytes.
        assert(hirsel_core_limit_enter(ctx, 199).ptr);
        fails(begin(ctx, 0, 0, &room), 2);
        hirsel_core_limit_exit(ctx);
        assert(!room.len);
        keys[0] = keys[1] = 0;
    } else {
        obtain(ctx, 0, 0, keys);
        Word swapped[] = {keys[1], keys[0]}, twice[] = {keys[0], keys[0]};
        Word *given = fault == 0 ? swapped : fault == 1 ? twice : keys;
        if (fault == 2) attempt = 1;
        if (fault == 3) generation = 2;
        if (fault == 4) wall += 30000;
        fails(commit(ctx, given, generation, attempt), 2);
    }
    fails(commit(ctx, keys, 1, 0), 2);
    fails(use(ctx, keys[0], 1), 2);
    fails(begin(ctx, 0, 0, &room), 2);
    return 0;
}

// An issuer never starts what its missing kernels could not finish.
static uint8_t incomplete(Word ctx, Word cfg, Word out) {
    (void)out;
    cred = hirsel_core_entry_grant(cfg, 14, 0);
    Word space[13];
    Buffer room = {space, 0, 104};
    until[0] = 0;
    fails(begin(ctx, 0, 0, &room), 1);
    assert(!room.len);
    return 0;
}

static uint8_t launch(Entry body, const Table *t, Word mask) {
    Word params[][2] = {{2, 0}, {3, 0}, {14, 0}};
    Word names[] = {(Word)"clock", 5, (Word)"random", 6, (Word)"issuer", 6};
    Word source[] = {(Word)"issuer", 6, (Word)"synthetic-v1", 12, 0, 0};
    Word input[40] = {4194304, [5] = 12 | mask, [7] = (Word)params, [8] = 3, [25] = (Word)source, [26] = 1, [31] = (Word)t};
    return hirsel_core_os_run(input, (Word)names, body);
}

int main(int argc, char **argv) {
    const Word mark = (Word)1 << 59;
    assert(argc == 2);
    same_access = shipped(argv[1], ACCESS, &access_depth);
    same_refresh = shipped(argv[1], REFRESH, &refresh_depth);
    forgets();
    int wrong = misjudged("compare_access", same_access, access_depth);
    wrong += misjudged("compare_refresh", same_refresh, refresh_depth);
    assert(!wrong);
    build();
    assert(!launch(calls, &table, mark));
    Table none = {0, rows}, null = {ROWS, 0};
    assert(!launch(absent, &table, 0) && !launch(absent, 0, mark));
    assert(!launch(absent, &none, mark) && !launch(absent, &null, mark));
    assert(!launch(issued, &table, mark));
    for (fault = 0; fault < 6; fault++) assert(!launch(rejected, &table, mark));
    static const int needed[] = {VALIDATE, SAME_A, SAME_R};
    for (int i = 0; i < 3; i++) {
        rows[needed[i]].version = 0;
        assert(!launch(incomplete, &table, mark));
        rows[needed[i]].version = 2;
    }
    puts("Protected calls and their issuer check every right before any private byte");
}

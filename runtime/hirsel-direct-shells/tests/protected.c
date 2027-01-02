// Op 254 with C bodies for the kernels, so each call shows what a kernel receives. With a program
// and the name of a secret fn, it also checks the comparison that the program carries. The records
// follow the descriptor layout in PROTECTED.md.
#include "protected.h"
#include <sched.h>
#include <stdlib.h>

typedef struct { Word ptr, requested, available; } Allocation;
extern void hirsel_core_secret_forget(Word);
extern Word hirsel_core_secret_share(Word, Word);
extern Outcome hirsel_core_secret_narrow(Word, Word, Buffer *, Word);
extern Allocation hirsel_core_limit_enter(Word, Word);
extern void hirsel_core_limit_exit(Word);
extern Word hirsel_core_causes_take(Word);
extern void hirsel_core_causes_drop(Word);
extern void hirsel_core_cancel(Word, Word);
extern Word __real_hirsel_core_host_clock_gettime(Word, Word *);

#define TEXT(s) {(void *)(s), sizeof(s) - 1, 0}
#define SPAN(s) (s), sizeof(s) - 1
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

// Views: the inputs, an empty one, a, b, scratch, stage.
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
// Seals each input again and discloses 3 bytes.
static uint8_t split(const View *v) {
    runs++;
    assert(v[0].len == 16 && v[1].len == 16 && !v[2].len && v[5].len == 5 && v[5].cap == 5 && v[6].len == 35);
    for (Word i = 0; i < 5; i++) assert(!v[5].data[i]);
    for (Word i = 0; i < 35; i++) assert(!v[6].data[i]);
    memset(v[5].data, 9, 5);
    memcpy(v[6].data, v[0].data, 16);
    memcpy(v[6].data + 16, v[1].data, 16);
    memcpy(v[6].data + 32, "pub", 3);
    return v[3].data[0] == 9;
}
// The holder drops its designation while the kernel borrows the bytes.
static uint8_t orphan(const View *v) {
    hirsel_core_secret_drop(context, held);
    assert(!hirsel_core_secret_share(context, held));
    return observe(v);
}
// Says in the empty view that its body took 77 steps.
static uint8_t toll(const View *v) {
    ((View *)v)[1].len = 77;
    return 0;
}
static uint8_t cancelling(const View *v) {
    (void)v;
    runs++;
    hirsel_core_cancel(context, held);
    return 0;
}

#define F "kernel(a@1/m.f)"
#define G "kernel(b@1/m.g)"

// Every row but the last two malformed groups belongs to F, except SEE_G and SEE_FF.
enum { DERIVE, SEE, SPLIT, SEE_G, SEE_FF, SEE_32, SEE_PAIR, ORPHAN, CANCELLING, TOLL, SPILL,
       UNLINKED, OLD, BOTTOMLESS, NAMELESS, UNNAMED, PADDED, PADDED_2, ROLE, ISSUER, UPDATED, RECORDED, WITNESS,
       CHARGED, VARIANTS, RIGHTS, LENGTHS, ORPHANED, EARLY, ROWS };
static Row rows[ROWS + 1];
static Table table = {ROWS, rows};
static Input inputs[ROWS][2];
static Output outputs[ROWS][2];
static const Word masks[] = {1, 3};

static void row(int i, const char *name, Kernel entry) {
    inputs[i][0] = (Input){.len = ANY};
    rows[i] = (Row){.version = 3, .inputs = 1, .updated = NONE, .depth = ROOMY, .steps = 1, .name = name,
                    .name_len = strlen(name), .entry = entry, .input = inputs[i], .output = outputs[i]};
}

static void build(void) {
    for (int i = 0; i < ROWS; i++) row(i, F, observe);
    row(SEE_G, G, observe);
    row(SEE_FF, "kernel(a@1/m.ff)", observe);
    inputs[SEE_32][0].len = 32;
    memset(inputs[SEE_PAIR][0].layout, 7, 32);
    rows[ORPHAN].entry = orphan;
    rows[CANCELLING].entry = cancelling;
    rows[TOLL].entry = toll;
    rows[SPILL].entry = spill;
    rows[SPILL].depth = SPILLED;
    rows[DERIVE].entry = expand;
    rows[DERIVE].steps = 101;
    rows[DERIVE].outputs = 1;
    outputs[DERIVE][0] = (Output){.len = ANY, .parents = 1};
    rows[SPLIT].entry = split;
    rows[SPLIT].inputs = rows[SPLIT].outputs = 2;
    rows[SPLIT].scratch = 5;
    rows[SPLIT].stage = 35;
    rows[SPLIT].disclosed = 3;
    for (int i = 0; i < 2; i++) {
        inputs[SPLIT][i].len = 16;
        outputs[SPLIT][i] = (Output){.at = 16 * i, .len = 16, .parents = 1 << i};
    }
    rows[UNLINKED].version = 0;
    rows[OLD].version = 2;
    rows[BOTTOMLESS].depth = 0;
    rows[NAMELESS].name = 0;
    rows[UNNAMED].name_len = 0;
    rows[PADDED].zero[0] = 1;
    rows[PADDED_2].zero[1] = 1;
    inputs[ROLE][0].zero[0] = 1;
    inputs[ISSUER][0].zero[1] = 1;
    inputs[UPDATED][0].zero[2] = 1;
    rows[RECORDED].record = 1;
    rows[WITNESS].witness = 16;
    rows[CHARGED].per = rows[CHARGED].block = 1;
    rows[VARIANTS].variants = masks;
    rows[VARIANTS].variant_count = 2;
    for (int i = RIGHTS; i <= EARLY; i++) {
        rows[i].outputs = 1;
        rows[i].stage = 16;
        outputs[i][0] = (Output){.len = 16, .parents = 1};
    }
    outputs[RIGHTS][0].zero[0] = 1;
    outputs[LENGTHS][0].zero[1] = 1;
    outputs[ORPHANED][0].parents = 0;
    rows[EARLY].outputs = 2;
    outputs[EARLY][0].len = ANY;
    outputs[EARLY][1] = (Output){.len = 16, .parents = 1};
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

static const char raw[] = "0123456789abcdef", other[] = "fedcba9876543210";

static uint8_t inside(Word ctx, Word *out, Word *input) {
    (void)out;
    context = ctx;
    Word key = seal(ctx, raw, 16, F);
    // The other worker may start this task before spawn returns.
    while (!(held = child)) sched_yield();
    Outcome r = invoke(ctx, CANCELLING, &key, (Operands){0}, 0);
    assert(r.status == 1 && !r.value && !r.error);
    r = invoke(ctx, SEE, &key, (Operands){0}, 0);
    assert(r.status == 1 && runs == *input + 1);
    return r.status;
}

// Only the whole name of a secret fn gives it a secret, and no secret fn makes a child that
// another one may read unless its own input could go there.
static void crossed(Word ctx) {
    static const struct { const char *uses; int f, g, ff; } keys[] = {
        {F, 1, 0, 0}, {G, 0, 1, 0}, {F " " G, 1, 1, 0}, {"mac " G, 0, 1, 0}, {"mac kdf", 0, 0, 0},
        {G " mac " F, 1, 1, 0}, {"kernel(a@1/m.ff)", 0, 0, 1}, {"kernel(a@1/m.f.f)", 0, 0, 0}};
    Operands none = {0};
    for (unsigned i = 0; i < sizeof keys / sizeof *keys; i++) {
        Word key = seal(ctx, raw, 16, keys[i].uses);
        int may[] = {keys[i].f, keys[i].g, keys[i].ff}, by[] = {SEE, SEE_G, SEE_FF};
        for (int k = 0; k < 3; k++) {
            if (may[k]) see(ctx, by[k], key, raw, 16);
            else refuse(ctx, by[k], key, none, 1);
        }
        hirsel_core_secret_drop(ctx, key);
    }
    static const char *const bad[] = {F " " F, "kernel()", "kernel(a@1)", "kernel(a@1/m)", "kernel(a@1/.f)", "kernel(/m.f)",
                                      "kernel(a@1/m.)", "kernel(a@1/m.f", "kernel(a@1/m(.f)", "kernel(a@1/m.f)x", "kernel"};
    Buffer bytes = {(void *)raw, 16, 0};
    for (unsigned i = 0; i < sizeof bad / sizeof *bad; i++) {
        Buffer uses = {(void *)bad[i], strlen(bad[i]), 0};
        assert(hirsel_core_secret_seal(ctx, &bytes, &uses, 0).error);
    }

    Word key = seal(ctx, raw, 16, "mac " F), both = seal(ctx, other, 16, "mac kdf " F " " G);
    Operands o = {.a = "xyz", .a_len = 3, .b = "pq", .b_len = 2, .n = 16};
    static const struct { const char *uses; Word error; } children[] = {
        {F, 0}, {"mac", 0}, {F " mac", 0}, {G, 1}, {F " " G, 1}, {"mac " G, 1}, {"kdf", 1}, {"kernel(a@1/m.ff)", 1}};
    for (unsigned i = 0; i < sizeof children / sizeof *children; i++) {
        o.uses = children[i].uses;
        o.uses_len = strlen(o.uses);
        Word made;
        if (children[i].error) {
            refuse(ctx, DERIVE, key, o, children[i].error);
            continue;
        }
        ok(invoke(ctx, DERIVE, &key, o, &made));
        refuse(ctx, SEE_G, made, none, 1);
        hirsel_core_secret_drop(ctx, made);
    }

    // Each child comes from one input here, and still gets only what both of them allow.
    uint8_t zero = 0;
    Operands p = {.a = &zero, .a_len = 1, .uses = SPAN(G)};
    Word pairs[][2] = {{key, both}, {both, key}}, ran = runs;
    uint8_t out[24];
    for (int i = 0; i < 2; i++) assert(invoke(ctx, SPLIT, pairs[i], p, out).error == 1 && runs == ran);
    Word same[] = {both, both};
    ok(invoke(ctx, SPLIT, same, p, out));
    Word made[2];
    memcpy(made, out, 16);
    for (int i = 0; i < 2; i++) {
        see(ctx, SEE_G, made[i], other, 16);
        refuse(ctx, SEE, made[i], none, 1);
        hirsel_core_secret_drop(ctx, made[i]);
    }

    // Narrowing keeps the names that both sides hold.
    Buffer wanted = TEXT("kernel(c@1/m.h) " G " kdf"), alien = TEXT("kernel(c@1/m.h)");
    Word less = ok(hirsel_core_secret_narrow(ctx, both, &wanted, 0));
    see(ctx, SEE_G, less, other, 16);
    refuse(ctx, SEE, less, none, 1);
    assert(hirsel_core_secret_narrow(ctx, both, &alien, 0).error == 1);
    for (int i = 0; i < 2; i++) hirsel_core_secret_drop(ctx, i ? key : both);
    hirsel_core_secret_drop(ctx, less);
}

static uint8_t calls(Word ctx, Word cfg, Word unused) {
    (void)unused;
    context = ctx;
    Word key = seal(ctx, raw, 16, "mac kdf " F), mac = seal(ctx, raw, 16, "mac");
    Operands none = {0}, wide = {.a = "xyz", .a_len = 3, .b = "pq", .b_len = 2, .n = 16, .uses = SPAN("mac")};
    see(ctx, SEE, key, raw, 16);

    // SECRET-2: a secret may be longer than a secret fn takes. The refusal states the limit and
    // not the length.
    static uint8_t large[1 << 20];
    static const struct { Word n, error; } sizes[] = {{65536, 0}, {65537, 4}, {sizeof large, 4}};
    for (unsigned i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        Word big = seal(ctx, large, sizes[i].n, F), bare = seal(ctx, large, sizes[i].n, "mac");
        if (sizes[i].error) {
            Outcome r = refuse(ctx, SEE, big, none, 4);
            assert(r.value == 65537 && r.written == 65536);
        } else {
            see(ctx, SEE, big, large, sizes[i].n);
        }
        refuse(ctx, SEE, bare, none, 1);
        hirsel_core_secret_drop(ctx, big);
        hirsel_core_secret_drop(ctx, bare);
    }

    static const struct { Word n; const char *uses; Word error; } lengths[] = {
        {1, "mac", 0}, {65536, "mac", 0}, {0, "mac", 2}, {65537, "mac", 2}, {ANY, "mac", 2},
        {16, "", 2}, {16, "wrap", 1}, {16, "nonsense", 2}};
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
        ok(invoke(ctx, DERIVE, &key, o, words));
        assert(words[0] && words[0] != key && words[1] == ANY);
        refuse(ctx, DERIVE, words[0], wide, 1);
        hirsel_core_secret_drop(ctx, words[0]);
        assert(!hirsel_core_secret_share(ctx, words[0]));
    }
    Operands kept = wide;
    kept.uses = F;
    kept.uses_len = sizeof F - 1;
    uint8_t want[16];
    for (Word k = 0; k < 16; k++) want[k] = raw[k] ^ "xyz"[k % 3] ^ "pq"[k % 2] ^ k;
    Word grown, *fuel = (Word *)(ctx + 16), left = *fuel;
    assert(left > 1000);
    ok(invoke(ctx, DERIVE, &key, kept, &grown));
    // The site paid the first step.
    assert(left - *fuel == 100);
    see(ctx, SEE, grown, want, 16);
    hirsel_core_secret_drop(ctx, grown);

    // The name, the payload type, the length and the linkage each refuse alone.
    refuse(ctx, SEE, mac, none, 1);
    refuse(ctx, SEE, 0, none, 1);
    refuse(ctx, SEE, 3, none, 1);
    refuse(ctx, SEE_32, key, none, 2);
    refuse(ctx, SEE_32, mac, none, 1);
    refuse(ctx, SEE_PAIR, key, none, 1);
    for (int i = UNLINKED; i <= ROWS; i++) refuse(ctx, i, key, none, 1);
    refuse(ctx, SEE, key, (Operands){.n = 1}, 2);
    refuse(ctx, SEE, key, (Operands){.uses = SPAN("mac")}, 2);
    refuse(ctx, SEE, key, (Operands){.a_len = 1}, 2);
    refuse(ctx, SEE, key, (Operands){.random = 4}, 2);
    Word words[] = {(Word)&rows[SEE], (Word)&key, (Word)&none, 0};
    assert(OP(0, 24, words).error == 1 && OP(10, 0, words).error == 1 && OP(0, 0, 0).error == 1);

    crossed(ctx);

    // A failed kernel publishes nothing and returns the whole charge: two children of
    // 16 + 32 bytes, then scratch 5 and stage 35.
    Word two[] = {key, key};
    uint8_t out[19], before[19], verdict = 9;
    Operands o = {.a = &verdict, .a_len = 1, .uses = SPAN("mac")};
    memset(before, 0xa5, sizeof before);
    memcpy(out, before, sizeof out);
    assert(hirsel_core_limit_enter(ctx, 136).ptr);
    for (int i = 0; i < 2; i++) {
        Outcome r = invoke(ctx, SPLIT, two, o, out);
        assert(r.status == 1 && !r.value && !r.error && !memcmp(out, before, sizeof out));
    }
    hirsel_core_limit_exit(ctx);
    assert(hirsel_core_limit_enter(ctx, 135).ptr);
    for (int i = 0; i < 2; i++) {
        Outcome r = invoke(ctx, SPLIT, two, o, out);
        assert(r.error == 4 && r.value == 40 && r.written == 39 && !memcmp(out, before, sizeof out));
    }
    hirsel_core_limit_exit(ctx);
    verdict = 0;
    ok(invoke(ctx, SPLIT, two, o, out));
    assert(!memcmp(out + 16, "pub", 3));

    // The task pays for the steps of the body. One without room for its frames never enters it.
    Word *task = (Word *)ctx, window = task[2], limit = task[3], ran = runs;
    ok(invoke(ctx, SEE, &key, (Operands){0}, 0));
    Word unpaid = window - task[2];
    window = task[2];
    ok(invoke(ctx, TOLL, &key, (Operands){0}, 0));
    assert(window - task[2] == unpaid + 77 && runs == ran + 1);
    task[3] = (Word)&window & ~(Word)15;
    Outcome full = invoke(ctx, SEE, &key, (Operands){0}, 0);
    assert(full.status == 1 && runs == ran + 1);
    task[3] = limit;
    hirsel_core_causes_drop(hirsel_core_causes_take(ctx));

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

    // A run that records refuses.
    Word *provider = (Word *)(cfg + 40), live = *provider;
    *provider = cfg;
    refuse(ctx, SEE, key, none, 1);
    *provider = live;

    held = seal(ctx, raw, 16, F);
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
    refuse(ctx, SEE, seal(ctx, raw, 16, F), (Operands){0}, 1);
    return 0;
}

typedef struct {
    char *uses_buf;
    Operands *ops;
    int mutated;
} ProtectedRace;

static uint8_t protected_toctou_mutator(Word ctx, Word *out, Word *input) {
    (void)ctx;
    ProtectedRace *r = (ProtectedRace *)(*input);
    // Overwrite live `uses` in-place (F -> G, both 15B) and mutate `ops.n` across the yield.
    memcpy(r->uses_buf, G, 15);
    r->ops->uses = G;
    r->ops->uses_len = strlen(G);
    r->ops->n = 32;
    r->mutated = 1;
    *out = 1;
    return 0;
}

static uint8_t protected_toctou_entry(Word ctx, Word cfg, Word out) {
    (void)cfg; (void)out;
    Word key = seal(ctx, raw, 16, "mac " F);
    char uses_buf[16];
    memcpy(uses_buf, F, 15);
    uses_buf[15] = 0;
    Operands o = {.a = "xyz", .a_len = 3, .b = "pq", .b_len = 2, .n = 16, .uses = uses_buf, .uses_len = 15};
    ProtectedRace race = {uses_buf, &o, 0};
    Word race_ptr = (Word)&race;
    Value word = {8, 8, 8, 0};
    Spawn s = hirsel_core_spawn(ctx, 2000, 65536, &race_ptr, protected_toctou_mutator, (Layout){word, word}, 1);
    assert(s.task && !s.status);
    // Exhaust fuel so `hirsel_core_work_steps` in `protected_invoke` yields deterministically
    // between `protected_pin` and `protected_reserve` on the single worker core.
    Word *task = (Word *)ctx;
    task[2] = 1;
    Word made = 0;
    Word words[] = {(Word)&rows[DERIVE], (Word)&key, (Word)&o, (Word)&made};
    ok(OP(0, 0, words));
    Word joined_val = 0;
    Join j = hirsel_core_join(ctx, s.task, &joined_val, 1);
    assert(!j.status && !j.kind && joined_val == 1 && race.mutated == 1);
    assert(made != 0);
    // Regression law (P1-9): the derived child retains only snapshotted `F` and length 16, never `G` or 32.
    refuse(ctx, SEE_G, made, (Operands){0}, 1);
    ok(invoke(ctx, SEE, &made, (Operands){0}, 0));
    assert(seen_len == 16);
    hirsel_core_secret_drop(ctx, made);
    hirsel_core_secret_drop(ctx, key);
    return 0;
}

// The compiled comparison sees one changed bit anywhere.
static int misjudged(Kernel same, Word depth) {
    int wrong = 0;
    for (int bit = -1; bit < 256; bit++) {
        uint8_t value[32], reference[32], verdict = 7;
        for (int i = 0; i < 32; i++) value[i] = reference[i] = 37 * i + 11;
        if (bit >= 0) value[bit / 8] ^= 1 << bit % 8;
        View v[7] = {{value, 32, 0}, {reference, 32, 0}, [6] = {&verdict, 1, 1}};
        if (!measured("same", same, v, depth) && verdict == (bit < 0)) continue;
        if (!wrong++) fprintf(stderr, "verdict %u for a difference in bit %d\n", verdict, bit);
    }
    return wrong;
}

static uint8_t launch_cores(Entry body, const Table *t, Word mask, Word cores) {
    Word params[][2] = {{2, 0}, {3, 0}, {14, 0}};
    Word names[] = {(Word)"clock", 5, (Word)"random", 6, (Word)"issuer", 6};
    Word source[] = {(Word)"issuer", 6, (Word)"synthetic-v1", 12, 0, 0};
    Word input[40] = {4194304, [5] = 12 | mask, [7] = (Word)params, [8] = 3, [25] = (Word)source, [26] = 1, [31] = (Word)t, [38] = cores};
    return hirsel_core_os_run(input, (Word)names, body);
}

static uint8_t launch(Entry body, const Table *t, Word mask) {
    return launch_cores(body, t, mask, 0);
}

int main(int argc, char **argv) {
    const Word mark = (Word)1 << 59;
    forgets();
    if (argc == 3) {
        uint32_t depth;
        Kernel same = shipped(argv[1], argv[2], &depth);
        assert(!misjudged(same, depth));
    }
    build();
    assert(!launch(calls, &table, mark));
    assert(!launch_cores(protected_toctou_entry, &table, mark, 1));
    Table none = {0, rows}, null = {ROWS, 0};
    assert(!launch(absent, &table, 0) && !launch(absent, 0, mark));
    assert(!launch(absent, &none, mark) && !launch(absent, &null, mark));
    puts("Protected calls check every right before any private byte");
}

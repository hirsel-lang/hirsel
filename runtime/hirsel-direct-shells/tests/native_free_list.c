#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <pthread.h>
#include <signal.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/resource.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/* Exercises the shipped allocation routines in compiler/hirsel-compiler/native_heap.s. First
 * `free_list` alone:
 * 1. Fast path for uncharged class-2 headers (with epoch reset and HEADER_FREE push).
 * 2. Null list pointer and null data buffer (both uncharged and charged headers).
 * 3. Accounting for charged class-2 headers (root and open bound frame) and non-class-2 headers.
 * 4. Multi-threaded fallback (boot-owned block skipped, worker-owned block freed to worker heap).
 * 5. Tracing enabled (both buffer and header trace records emitted on fd 198).
 *
 * Then the mappings the boot thread keeps and the pages it returns, that the
 * compiler's parallel dispatch keeps only what its workers hand back, how a worker's page is found,
 * 4 and 8 workers at once on a boot heap they cannot write, lists whose storage starts in their
 * header's block, and each misuse that must trap. Assembled with HIRSEL_DEBUG_HEAP the heap also traps
 * on a double free and on a write to a free block. */
__asm__(".section .text.observer,\"ax\"\n"
        "observer:\n"
        ".section .text.free_list,\"ax\"\n"
        "free_list:\n"
        ".section .text.list_new,\"ax\"\n"
        "list_new:\n"
        ".section .text.list_reserve,\"ax\"\n"
        "list_reserve:\n"
        ".section .text.list_one_block,\"ax\"\n"
        "list_one_block:\n"
        ".section .text.list_detach,\"ax\"\n"
        "list_detach:\n"
        ".section .text.map_alloc,\"ax\"\n"
        "map_alloc:\n"
        ".section .text.free,\"ax\"\n"
        "heap_free:\n"
        ".include \"compiler/hirsel-compiler/native_heap.s\"\n"
        ".section .text.dispatch,\"ax\"\n"
        "dispatch:\n"
        ".incbin \"parallel_dispatch.bin\"\n"
        "dispatch_end:\n"
        ".section .text.observer,\"ax\"\n"
        "ret\n"
        ".att_syntax\n.text\n");

typedef uint64_t Word;

static Word *const state = (Word *)0x3ff000;

enum {
    LIMIT_W = 24 / 8,
    BOUND_W = 32 / 8,
    FREE_W = 64 / 8,
    HEADER_CLASS = 2,
    HEADER_FREE_W = FREE_W + HEADER_CLASS,
    CAUSE_REQ_W = 2224 / 8,
    ROOT_LIMIT_W = 2248 / 8,
    OBSERVE_W = 2304 / 8,
    MT_FLAG_W = 2312 / 8,
    BOOT_TID_W = 2320 / 8,
    PAR_CPUS_W = 2328 / 8,
    PAR_HOOK_W = 2336 / 8,
    WORKERS_W = 2344 / 8,
    WORKER_TIDS_W = 2368 / 8,
    WORKER_STATES_W = 2624 / 8,
};

/* The rest of the page that the heap of more than one thread uses. */
enum {
    EPOCH_W = 40 / 8,
    OVERSIZE_W = 48 / 8,
    CHUNKS_W = 56 / 8,
    CACHE_W = 1552 / 8,
    FREED_W = 2080 / 8,
    WHEN_W = 2096 / 8,
    AWAY_W = 2104 / 8,
    MAPS_W = 2120 / 8,
    RUNS_W = 2904 / 8,
    RUN_AT_W = 2912 / 8,
    HINTS_W = 3072 / 8,
    HINTS = 128,
};

#ifdef HIRSEL_DEBUG_HEAP
static const Word DEAD = 1ULL << 55;
#else
static const Word DEAD = 0;
#endif

struct TraceRecord {
    Word ns;
    Word ptr;
    Word size;
    Word cls;
    Word caller;
};

static void call_free_list(void *hdr) {
    Word rax_out = 1;
    Word rdx_out = 1;
    void *arg = hdr;
    __asm__ volatile("call free_list"
                     : "=a"(rax_out), "=d"(rdx_out), "+D"(arg)
                     :
                     : "rcx", "rsi", "r8", "r9", "r10", "r11", "xmm0", "cc", "memory");
    assert(rax_out == 0);
    assert(rdx_out == 0);
}

static void reset_state(Word *s) {
    memset(s, 0, 4096);
}

struct WorkerArgs {
    Word *worker_state;
    Word *buf_block;
    Word *hdr_block;
};

static void *worker_free_thread(void *raw) {
    struct WorkerArgs *a = raw;
    Word tid = 0;
    __asm__("movq %%fs:0, %0" : "=r"(tid));
    state[WORKER_TIDS_W] = tid;
    state[WORKER_STATES_W] = (Word)a->worker_state;
    state[WORKERS_W] = 1;
    call_free_list(a->hdr_block + 2);
    return 0;
}

static ssize_t read_full(int fd, void *buf, size_t n) {
    size_t got = 0;
    while (got < n) {
        ssize_t r = read(fd, (char *)buf + got, n - got);
        if (r < 0 && errno == EINTR) continue;
        if (r <= 0) return (ssize_t)got;
        got += (size_t)r;
    }
    return (ssize_t)got;
}

struct Out {
    Word value, status;
};
extern struct Out list_new(void);
extern struct Out list_reserve(Word *header, Word stride, Word more, Word width, Word least);
extern struct Out list_one_block(Word stride, Word count, Word width, Word alignment);
extern struct Out list_detach(Word *header, Word stride, Word width);
extern struct Out map_alloc(Word size, Word charge);
extern struct Out heap_free(void *payload);
extern struct Out free_list(void *header);
extern void observer(Word text, const char *rate);

static long double trace_draw(Word *seed) {
    Word z = (*seed += 0x9e3779b97f4a7c15ULL);
    z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9ULL;
    z = (z ^ (z >> 27)) * 0x94d049bb133111ebULL;
    return ((z ^ (z >> 31)) >> 2) / (long double)(1ULL << 62);
}

/* Compare the actual stream to the probability of missing every byte since the last
 * selection. Hold enough blocks to collide and refill, then reuse their addresses. */
static void sampled_lifetimes(Word rate) {
    enum { N = 2048 };
    Word ptr[N], kept[N], seed = 0x12345678, cursor = 16, previous = 0;
    int fd = memfd_create("lifetimes", MFD_CLOEXEC);
    assert(fd >= 0 && dup2(fd, 198) == 198);
    assert(write(fd, &seed, 8) == 8 && lseek(fd, 16, SEEK_SET) == 16);
    reset_state(state);
    state[EPOCH_W] = 0x100;
    char setting[32];
    snprintf(setting, sizeof setting, "%llu", (unsigned long long)rate);
    observer(0x10000000, setting);
    struct TraceRecord rec;
    if (rate > 1) {
        assert(pread(fd, &rec, sizeof rec, cursor) == sizeof rec);
        assert(rec.cls == 272 && rec.ptr == 1 && rec.size == rate && rec.caller == 0);
        previous = rec.ns;
        cursor += sizeof rec;
    }
    long double chance = 1, draw = trace_draw(&seed);
    for (int round = 0; round < 2; round++) {
        for (int i = 0; i < N; i++) {
            Word size = i == 0 ? 0 : i == 1 ? 262160 : 16U << (i % 9);
            struct Out block = map_alloc(size, 0);
            assert(block.status == 0 && block.value);
            ptr[i] = block.value;
            long double miss = 1 - 1.0L / rate;
            for (Word n = size; n; n >>= 1, miss *= miss)
                if (n & 1) chance *= miss;
            kept[i] = !size || chance <= draw;
            if (!kept[i]) continue;
            if (size) {
                chance = 1;
                draw = trace_draw(&seed);
            }
            assert(pread(fd, &rec, sizeof rec, cursor) == sizeof rec);
            assert(rec.ns >= previous && rec.ptr == ptr[i] && rec.size == size);
            assert(rec.cls == (*(Word *)(ptr[i] - 16) & 255) && (rec.caller >> 63));
            previous = rec.ns;
            cursor += sizeof rec;
        }
        for (int j = 0; j < N; j++) {
            int i = j * 7919 % N;
            heap_free((void *)ptr[i]);
            if (!kept[i]) continue;
            assert(pread(fd, &rec, sizeof rec, cursor) == sizeof rec);
            assert(rec.ns >= previous && rec.ptr == ptr[i] && rec.cls == 256);
            previous = rec.ns;
            cursor += sizeof rec;
        }
    }
    /* A list in one block is seen like any other, also where it takes and leaves a free block. */
    state[CACHE_W] = state[CACHE_W + 1] = 0;
    for (int turn = 0; rate == 1 && turn < 2; turn++) {
        Word *at = (Word *)list_one_block(8, 13, 8, 8).value;
        assert(pread(fd, &rec, sizeof rec, cursor) == sizeof rec);
        assert(rec.ptr == (Word)at && rec.size == 144 && rec.cls == 9);
        free_list(at);
        assert(pread(fd, &rec, sizeof rec, cursor + sizeof rec) == sizeof rec);
        assert(rec.ptr == (Word)at && rec.cls == 256);
        cursor += 2 * sizeof rec;
    }
    assert(lseek(fd, 0, SEEK_CUR) == (off_t)cursor);
    close(fd);
    close(198);
}

enum {
    MOST = 8,
    SLOTS = 128,
    STEPS = 16000,
    LAST_CLASS = 184,
    RETURN_CLASS = 144,
    SLAB_LIMIT = 262144,
    ARENA = 64 << 20,
    RUN_AFTER = 256 << 10,
    RUN_BYTES = 64 << 10,
    RUN_BIAS = 184,
    RUN_CLASSES = 64,
    KEPT = 96 << 20,
};

/* The pages of workers 1 to 8, whose numbers end in the worker's number. A trapped child's
 * writes to them stay visible. */
static uint8_t *pages;

static Word *worker_page(Word id) {
    return (Word *)(pages + 4096 * id);
}

/* Heap 0 is the boot thread's. */
static Word *heap_page(Word id) {
    return id ? worker_page(id) : state;
}

static Word self(void) {
    Word tid;
    __asm__("movq %%fs:0, %0" : "=r"(tid));
    return tid;
}

static void open_workers(void) {
    uint8_t *at = mmap(0, 128 * 4096, 3, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    assert(at != MAP_FAILED);
    pages = at + (-((Word)at >> 12) & 63) * 4096;
}

static void open_worker(Word id) {
    reset_state(worker_page(id));
    worker_page(id)[EPOCH_W] = (192 | id) << 56;
}

/* One allocation, or a list with `items` of `stride` bytes. Its words count up from `first`. */
struct Object {
    Word *at;
    Word words, charge, first;
    Word stride, width, items;
};

static Word rounded(Word size, Word unit) {
    return (size + unit - 1) / unit * unit;
}

static void stamp(Word *at, Word words, Word first) {
    for (Word i = 0; i < words; i++) at[i] = first + i;
}

static void intact(const Word *at, Word words, Word first) {
    for (Word i = 0; i < words; i++) assert(at[i] == first + i);
}

static struct Object take(Word size, Word charge, Word first) {
    struct Out got = map_alloc(size, charge);
    assert(got.status == 0 && got.value % 16 == 0);
    struct Object o = {(Word *)got.value, rounded(size, 16) / 8, charge, first, 0, 0, 0};
    for (Word i = 0; i < o.words; i++) assert(o.at[i] == 0);
    stamp(o.at, o.words, first);
    return o;
}

static void push(struct Object *o, Word more) {
    const Word words = o->stride / 8;
    Word capacity = o->at[2];
    if (o->items + more > capacity) {
        capacity *= 2;
        if (capacity < o->items + more) capacity = o->items + more;
        if (capacity < 4) capacity = 4;
    }
    struct Out got = list_reserve(o->at, o->stride, more, o->width, 4);
    assert(got.status == 0);
    assert(got.value == o->at[0] + o->items * o->stride);
    stamp((Word *)got.value, more * words, o->first + o->items * words);
    o->items += more;
    assert(o->at[1] == o->items && o->at[2] == capacity && !(o->at[0] % 16));
    o->charge = rounded(o->at[2] * o->width, 8);
}

static struct Object take_list(Word stride, Word width, Word first) {
    struct Out got = list_new();
    assert(got.status == 0);
    struct Object o = {(Word *)got.value, 0, 0, first, stride, width, 0};
    assert(!o.at[0] && !o.at[1] && !o.at[2]);
    return o;
}

static int inside(const struct Object *o) {
    return o->at[0] == (Word)(o->at + 4);
}

/* Growth leaves the first storage behind until the list is dropped, so it may start in the header's
 * block only while its bytes are within the charge at the least next capacity (MEM-28). */
static int starts_inside(Word stride, Word count, Word width) {
    const Word next = count < 2 ? 4 : 2 * count;
    return count && stride * count <= 480 && stride * count <= rounded(next * width, 8);
}

/* A full list of `items` made in one call. */
static struct Object take_full(Word stride, Word width, Word items, Word alignment, Word first) {
    struct Out got = list_one_block(stride, items, width, alignment);
    assert(got.status == 0);
    struct Object o = {(Word *)got.value, 0, rounded(items * width, 8), first, stride, width, items};
    assert(o.at[1] == items && o.at[2] == items);
    assert(o.at[0] % alignment == 0);
    assert(inside(&o) == (alignment <= 16 && starts_inside(stride, items, width)));
    stamp((Word *)o.at[0], items * (stride / 8), first);
    return o;
}

static void detach(struct Object *o) {
    const Word capacity = o->at[2];
    struct Out got = list_detach(o->at, o->stride, o->width);
    assert(got.status == 0 && !inside(o));
    assert(o->at[1] == o->items && o->at[2] == capacity && !o->at[0] == !capacity);
}

static void check(const struct Object *o) {
    if (o->stride)
        intact((Word *)o->at[0], o->items * o->stride / 8, o->first);
    else
        intact(o->at, o->words, o->first);
}

static void drop(struct Object *o) {
    check(o);
    struct Out got = o->stride ? free_list(o->at) : heap_free(o->at);
    assert(got.value == 0 && got.status == 0);
    o->at = 0;
}

/* A class for each 16 bytes through 2048, then eight for each doubling. */
static Word class_bytes(Word c) {
    if (c > RUN_BIAS) c -= RUN_BIAS;
    return c <= 128 ? 16 * c : (256ULL << (c - 129) / 8) * (9 + (c - 129) % 8);
}

struct Block {
    Word at, class;
    enum { FREED, LIVE, EITHER } live;
    int seen;
};

static int by_address(const void *a, const void *b) {
    const Word x = *(const Word *)a, y = *(const Word *)b;
    return (x > y) - (x < y);
}

static struct Block *block_at(struct Block *blocks, Word n, Word at) {
    struct Block *b = bsearch(&at, blocks, n, sizeof *blocks, by_address);
    assert(b && !b->seen);
    b->seen = 1;
    return b;
}

/* The boot heap's one arena, which has RUNS at its end. */
static Word boot_arena(void) {
    return state[RUN_AT_W] - RUN_AFTER;
}

struct Blocks {
    struct Block *at;
    Word n, room;
};

static void add_block(struct Blocks *b, Word at, Word class, Word id) {
    const Word head = *(Word *)at;
    /* Only the hardened heap marks which of the boot thread's blocks are free. */
    const struct Block one = {at, class, id ? head >> 63 : DEAD ? !(head & DEAD) : EITHER, 0};
    assert((head & 255) == class);
    if (!id) assert(head >> 56 == 0);
    else if (one.live || class < RETURN_CLASS || class > RUN_BIAS)
        assert((head >> 56 & 127) == (64 | id));
    if (DEAD) assert(one.live == ((head & DEAD) == 0));
    if (b->n == b->room) {
        b->room = b->room ? 2 * b->room : 1024;
        b->at = realloc(b->at, b->room * sizeof *b->at);
        assert(b->at);
    }
    b->at[b->n++] = one;
}

struct Run {
    Word *free, cursor, live;
    struct Run *next, *prev;
    enum { FULL, READY, CURRENT, IDLE } state;
    Word class;
    struct Run *older;
};

struct Runs {
    struct Run *idle, *current[RUN_CLASSES], *newest, *ready[RUN_CLASSES];
};

static Word listed(const struct Run *r, int state, Word class, int linked_back) {
    Word n = 0;
    for (const struct Run *prev = 0; r; prev = r, r = r->next, n++) {
        assert(r->state == state && (!class || r->class == class));
        if (linked_back) assert(r->prev == prev);
    }
    return n;
}

/* Every run is on the one list its state names, and counts its live blocks. */
static void add_runs(struct Blocks *b, const struct Runs *runs, Word id) {
    Word reached = listed(runs->idle, IDLE, 0, 0), all = 0;
    for (Word c = 1; c <= RUN_CLASSES; c++) {
        const struct Run *current = runs->current[c - 1];
        reached += listed(runs->ready[c - 1], READY, c, 1);
        if (!current) continue;
        assert(current->state == CURRENT && current->class == c);
        reached++;
    }
    for (const struct Run *r = runs->newest; r; r = r->older, all++) {
        const Word stride = 16 + 16 * r->class, start = (Word)r + sizeof *r;
        Word blocks = 0, freed = 0;
        assert((Word)r % RUN_BYTES == 0 && r->cursor <= (Word)r + RUN_BYTES);
        for (Word at = start; at < r->cursor; at += stride, blocks++)
            add_block(b, at, RUN_BIAS + r->class, id);
        for (const Word *p = r->free; p; p = (Word *)p[1], freed++)
            assert((Word)p < r->cursor && ((Word)p - start) % stride == 0);
        assert(r->cursor == start + blocks * stride && blocks == r->live + freed);
        if (r->state == FULL) reached++, assert(!freed && r->cursor + stride > (Word)r + RUN_BYTES);
        else if (r->state == READY) assert(r->live);
        else if (!r->live) assert(!blocks);
    }
    assert(reached == all);
}

/* Reads a worker's chunks, or the one arena of the boot heap, from end to end. Every block there
 * is the heap's, and either one of `held` or on the list of its class, once. The charge is what
 * `held` was charged. */
static void audit(Word id, const struct Object *held, Word count) {
    const Word *s = heap_page(id);
    const Word arena[2] = {0, ARENA};
    const struct Runs *runs = (struct Runs *)s[RUNS_W];
    struct Blocks found = {0};
    for (const Word *chunk = id ? (Word *)s[CHUNKS_W] : arena; chunk; chunk = (Word *)chunk[0]) {
        if (!id && !s[1]) break;
        const Word base = id ? (Word)chunk : boot_arena();
        Word end = base + chunk[1];
        const int current = s[1] > base && s[1] <= end;
        for (const struct Run *r = runs ? runs->newest : 0; r; r = r->older)
            if ((Word)r > base && (Word)r < end) end = (Word)r;
        if (current) {
            assert(s[1] == end);
            end = s[0];
        }
        Word at = id ? base + 16 : base;
        while (at < end && *(Word *)at) {
            const Word class = *(Word *)at & 255;
            assert(class <= LAST_CLASS);
            add_block(&found, at, class, id);
            at += 16 + class_bytes(class);
        }
        assert(at <= end && (!current || at == end));
    }
    if (runs) add_runs(&found, runs, id);
    struct Block *blocks = found.at;
    const Word n = found.n;
    if (n) qsort(blocks, n, sizeof *blocks, by_address);

    Word away = 0, charge = 0, seen = 0;
    if (runs) {
        assert(block_at(blocks, n, (Word)runs - 16)->live);
        seen++;
        for (const struct Run *r = runs->newest; r; r = r->older)
            for (const Word *p = r->free; p; p = (Word *)p[1], seen++)
                assert(block_at(blocks, n, (Word)p)->live != LIVE);
    }
    for (Word c = 0; n && c <= LAST_CLASS; c++) {
        for (const Word *p = (Word *)s[FREE_W + c]; p; p = (Word *)p[1]) {
            const struct Block *b = block_at(blocks, n, (Word)p);
            assert(b->live != LIVE && b->class == c);
            /* Under the tag and above the class are the bytes given back. */
            const Word back = (p[0] & ~DEAD) << 8 >> 16;
            assert(back <= class_bytes(c) && (c >= RETURN_CLASS || !back));
            away += back;
            seen++;
        }
    }
    for (Word i = 0; i < count; i++) {
        const struct Object *o = held + i;
        if (!o->at) continue;
        charge += o->charge;
        if (o->stride) {
            assert(block_at(blocks, n, (Word)(o->at - 2))->live);
            seen++;
        }
        const Word *items = o->stride ? (Word *)o->at[0] : o->at;
        if (!items) continue;
        if (o->stride && inside(o)) {
            assert(o->at[-1] == o->charge);
            continue;
        }
        if ((items[-2] & 255) == 253) {
            assert(!items[-1] && items[-2] >> 56 == (id ? 192 | id : 0));
            items = (Word *)items[-3] + 2;
        }
        assert(items[-1] == o->charge);
        if ((items[-2] & 255) == 255) {
            assert(items[-2] >> 56 == (id ? 192 | id : 0));
            assert(items[-3] == 1 && (items[-4] & ~1ULL) % 4096 == 0);
            if (id || !o->stride) assert(!(items[-4] & 1));
            continue;
        }
        assert(block_at(blocks, n, (Word)(items - 2))->live);
        seen++;
    }
    assert(seen == n);
    assert(s[LIMIT_W] == charge);
    assert(s[AWAY_W] == away);
    free(blocks);
}

enum { MANY = 64 };

/* Frees large blocks until pages go back to the system, or far more than that takes. */
static void free_large(Word id) {
    Word *s = heap_page(id);
    struct Object big[MANY];
    s[WHEN_W] = 1; /* As if the last return were long ago. */
    for (Word round = 0; round < 12 && !s[AWAY_W]; round++) {
        for (Word i = 0; i < MANY; i++) big[i] = take(SLAB_LIMIT, 1, i << 32 | 1);
        for (Word i = 0; i < MANY; i++) drop(big + i);
    }
    audit(id, 0, 0);
}

/* Pages given back read as zero when used again. */
static void reuse_returned(Word id) {
    struct Object big[MANY];
    for (Word i = 0; i < MANY; i++) big[i] = take(SLAB_LIMIT - 4096 * (i % 8), 1, i << 32 | 1);
    audit(id, big, MANY);
    for (Word i = 0; i < MANY; i++) drop(big + i);
}

/* Uses a free block of every class again, with the count exact after each. */
static void reuse_every_class(Word id) {
    struct Object o;
    for (Word c = 1; c <= LAST_CLASS; c++) {
        for (Word use = 0; use < 2; use++) {
            o = take(class_bytes(c), c, c << 32 | 1);
            audit(id, &o, 1);
            drop(&o);
            audit(id, 0, 0);
        }
    }
}

static Word next_random(Word *seed) {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    return *seed >> 11;
}

enum { NODES = 20000 };

/* Small blocks die in no order, and the next generation has another size. It still lies in address
 * order but at the end of a run, as on a fresh heap, and no generation takes new memory. */
static void generations(Word id) {
    struct Object *o = calloc(NODES, sizeof *o);
    Word *s = heap_page(id), seed = 0x2545f4914f6cdd1dULL + id, settled = 0;
    Word older[6] = {0};
    assert(o);
    for (Word i = 0; i < RUN_AFTER / 1024; i++) o[i] = take(1024, 0, 1);
    for (Word i = 0; i < RUN_AFTER / 1024; i++) drop(o + i);
    for (Word round = 0; round < 6; round++) {
        const Word size = round % 2 ? 48 : 40 + 8 * round;
        for (const Word *p = (Word *)s[FREE_W + rounded(size, 16) / 16]; p; p = (Word *)p[1])
            older[round]++;
    }
    for (Word round = 0; round < 6; round++) {
        const Word size = round % 2 ? 48 : 40 + 8 * round;
        Word turns = 0, allowed = older[round] + 4;
        allowed += NODES * (16 + rounded(size, 16)) / (RUN_BYTES - 1024);
        for (Word i = 0; i < NODES; i++) {
            o[i] = take(size, i % 3, i << 32 | 1);
            if (i && (Word)o[i].at != (Word)o[i - 1].at + 16 + rounded(size, 16)) turns++;
        }
        assert(turns <= allowed);
        audit(id, o, NODES);
        for (Word i = NODES; i > 1; i--) {
            const Word j = next_random(&seed) % i;
            const struct Object last = o[i - 1];
            o[i - 1] = o[j];
            o[j] = last;
        }
        /* A few blocks come back while the rest die. */
        for (Word i = 0; i < NODES; i++) {
            drop(o + i);
            if (i % 5 == 0) {
                o[i] = take(size, 7, i);
                drop(o + i);
            }
            if (i % 4999 == 0) audit(id, o, NODES);
        }
        audit(id, o, NODES);
        if (round == 4) settled = s[1];
        if (round > 4) assert(s[1] == settled);
    }
    free(o);
}

static Word some_size(Word *seed) {
    const Word pick = next_random(seed) % 100, r = next_random(seed);
    if (pick < 70) return r % 2049;
    if (pick < 95) return 2049 + r % 30000;
    if (pick < 99) return 2049 + r % (SLAB_LIMIT - 2048);
    return SLAB_LIMIT + 1 + r % (1 << 20);
}

enum { BOOT_OBJECTS = 96 };
static struct Object boot[BOOT_OBJECTS];
static pthread_barrier_t ready, start, done;

static void *contending(void *raw) {
    const Word id = (Word)raw;
    struct Object held[SLOTS] = {0};
    Word seed = 0x9e3779b97f4a7c15ULL * id;
    state[WORKER_TIDS_W + id - 1] = self();
    pthread_barrier_wait(&ready);
    pthread_barrier_wait(&start);
    for (Word step = 0; step < STEPS; step++) {
        struct Object *o = held + next_random(&seed) % SLOTS;
        const Word first = id << 56 | step << 24, r = next_random(&seed);
        if (r % 8 == 0) {
            /* The boot thread's blocks stay as they are. */
            const struct Object *theirs = boot + r / 8 % BOOT_OBJECTS;
            if (theirs->at) {
                struct Out got = theirs->stride ? free_list(theirs->at) : heap_free(theirs->at);
                assert(got.value == 0 && got.status == 0);
                check(theirs);
            }
        } else if (o->at && o->stride && r % 32 == 1) {
            detach(o);
        } else if (o->at && o->stride && o->items < 4000 && r % 4) {
            push(o, 1 + r / 8 % 200);
        } else if (o->at) {
            drop(o);
        } else if (r % 3 == 0) {
            const Word stride = 8 * (1 + r / 8 % 4);
            const Word width = stride - r / 64 % 8;
            const Word alignment = 8ULL << r / 92160 % 8;
            *o = r / 512 % 2 ? take_full(stride, width, r / 1024 % 90, alignment, first)
                             : take_list(stride, width, first);
        } else {
            *o = take(some_size(&seed), r / 8 % 5000, first);
        }
        if (step % 1024 == 0) audit(id, held, SLOTS);
    }
    audit(id, held, SLOTS);
    for (Word i = 0; i < SLOTS; i++)
        if (held[i].at) drop(held + i);
    audit(id, held, SLOTS);
    generations(id);
    reuse_every_class(id);
    for (Word round = 0; round < 12; round++) {
        struct Object o = take_list(24, 13, id << 56 | round << 32);
        push(&o, 11000 + next_random(&seed) % 4096);
        for (int i = 0; i < 3; i++) {
            audit(id, &o, 1);
            check(&o);
            push(&o, o.items);
        }
        drop(&o);
        assert(!worker_page(id)[LIMIT_W] && !worker_page(id)[CACHE_W]);
    }
    /* The dispatch unmaps a worker's heap, so none of it goes back before. */
    free_large(id);
    assert(!worker_page(id)[AWAY_W]);
    reuse_every_class(id);
    pthread_barrier_wait(&done);
    return 0;
}

/* Every page of the boot heap: its arena, and its direct mappings in use or kept. */
static void protect_boot(int how) {
    assert(!mprotect((void *)boot_arena(), ARENA, how));
    for (Word i = 0; i < BOOT_OBJECTS; i++) {
        Word *at = boot[i].at;
        if (at && !boot[i].stride && (at[-2] & 255) == 255) assert(!mprotect(at - 4, at[-4], how));
    }
    for (Word i = 0; i < state[CACHE_W] / 16; i++) {
        const Word *slot = state + CACHE_W + 2 + 2 * i;
        assert(!mprotect((void *)slot[0], slot[1], how));
    }
}

static void empty_boot(void) {
    for (Word i = 0; i < state[CACHE_W] / 16; i++) {
        const Word *slot = state + CACHE_W + 2 + 2 * i;
        assert(!munmap((void *)slot[0], slot[1]));
    }
    if (state[1]) assert(!munmap((void *)boot_arena(), ARENA));
    reset_state(state);
}

static void contend(Word workers) {
    pthread_t threads[MOST];
    Word before[512];
    Word seed = 88172645463325252ULL;
    reset_state(state);
    state[EPOCH_W] = 0x100;
    for (Word i = 0; i < BOOT_OBJECTS; i++) {
        if (i % 4 == 1) {
            boot[i] = take_list(16, 13, i << 32);
            push(boot + i, 1 + i);
            push(boot + i, 40);
        } else if (i % 4 == 2) {
            boot[i] = take_full(8, 8, 1 + i % 60, 8, i << 32);
        } else {
            boot[i] = take(i % 16 ? some_size(&seed) : SLAB_LIMIT + 4096 * i + 1, 100 + i, i << 32);
        }
    }
    for (Word i = 0; i < BOOT_OBJECTS; i += 3) drop(boot + i);
    assert(state[CACHE_W] && state[HEADER_FREE_W]);

    assert(!pthread_barrier_init(&ready, 0, workers + 1));
    assert(!pthread_barrier_init(&start, 0, workers + 1));
    assert(!pthread_barrier_init(&done, 0, workers + 1));
    for (Word id = 1; id <= workers; id++) {
        open_worker(id);
        state[WORKER_STATES_W + id - 1] = (Word)worker_page(id);
        assert(!pthread_create(threads + id - 1, 0, contending, (void *)id));
    }
    pthread_barrier_wait(&ready);
    state[BOOT_TID_W] = self();
    state[WORKERS_W] = workers;
    state[MT_FLAG_W] = 1;
    memcpy(before, state, 4096);
    protect_boot(PROT_READ);
    assert(!mprotect(state, 4096, PROT_READ));
    pthread_barrier_wait(&start);
    pthread_barrier_wait(&done);
    assert(!memcmp(before, state, 4096));
    assert(!mprotect(state, 4096, PROT_READ | PROT_WRITE));
    protect_boot(PROT_READ | PROT_WRITE);
    state[MT_FLAG_W] = 0;

    for (Word id = 1; id <= workers; id++) {
        assert(!pthread_join(threads[id - 1], 0));
        for (Word *chunk = (Word *)worker_page(id)[CHUNKS_W]; chunk;) {
            Word *next = (Word *)chunk[0];
            assert(!munmap(chunk, chunk[1]));
            chunk = next;
        }
    }
    assert(!pthread_barrier_destroy(&ready));
    assert(!pthread_barrier_destroy(&start));
    assert(!pthread_barrier_destroy(&done));
    for (Word i = 0; i < BOOT_OBJECTS; i++)
        if (boot[i].at) drop(boot + i);
    assert(state[LIMIT_W] == 0 && state[AWAY_W] == 0);
    empty_boot();
}

/* Only the boot thread keeps freed mappings: at most 32 of them and KEPT bytes, the newest. */
static void keep(Word many, Word size, Word mapped, Word kept) {
    struct Object o[40];
    Word base[40];
    for (Word i = 0; i < many; i++) {
        o[i] = take(size, size, i << 32 | 1);
        base[i] = (Word)(o[i].at - 4);
        assert(o[i].at[-4] == mapped);
    }
    for (Word i = 0; i < many; i++) drop(o + i);
    assert(state[CACHE_W] == 16 * kept && state[CACHE_W + 1] == kept * mapped);
    for (Word i = 0; i < kept; i++) {
        assert(state[CACHE_W + 2 + 2 * i] == base[many - kept + i]);
        assert(state[CACHE_W + 3 + 2 * i] == mapped);
    }
    for (Word i = 0; i < kept; i++) {
        o[i] = take(size, 0, i << 32 | 1);
        assert((Word)(o[i].at - 4) == base[many - 1 - i]);
    }
    assert(state[CACHE_W] == 0 && state[CACHE_W + 1] == 0);
    for (Word i = 0; i < kept; i++) drop(o + i);
}

static void kept_mappings(void) {
    reset_state(state);
    keep(40, 300000, 327680, 32);
    empty_boot();
    keep(KEPT / 4194304 + 2, 4000000, 4194304, KEPT / 4194304);
    Word before[512];
    memcpy(before, state, 4096);
    struct Out huge = map_alloc(KEPT + 1, 0);
    assert(!huge.status && !heap_free((void *)huge.value).status);
    before[2] = state[2]; /* The size saved over mmap. */
    assert(!memcmp(before, state, 4096));
    empty_boot();
}

static void unmapped(Word base) {
    unsigned char resident;
    assert(mincore((void *)base, 4096, &resident) == -1 && errno == ENOMEM);
}

/* A list a worker made, after its two header words, and the header it returns. */
static struct Out worker_list(Word *closure, Word worker) {
    static _Alignas(16) Word block[1026];
    static Word header[3] = {0, 8192, 8192};
    assert(closure[0] == 11 && worker == 3);
    header[0] = (Word)(block + 2);
    memset(block + 2, 0x5a, 8192);
    return (struct Out){(Word)header, 0};
}

/* The dispatch's last routine runs one worker and hands back its list. Its only call has no target
 * until the compiler links it. */
typedef Word (*Bridge)(Word, Word *, Word *);

static Bridge linked_bridge(struct Out (*work)(Word *, Word)) {
    extern unsigned char dispatch[], dispatch_end[];
    static unsigned char *entry, *call;
    for (unsigned char *p = dispatch; !call && p + 5 <= dispatch_end; p++) {
        if (!memcmp(p, "\x55\x48\x89\xe5", 4)) entry = p;
        if (!memcmp(p, "\xe8\0\0\0\0", 5)) call = p;
    }
    assert(entry && call > entry);
    Word page = (Word)call & -4096;
    assert(!mprotect((void *)page, 8192, PROT_READ | PROT_WRITE | PROT_EXEC));
    int32_t target = (int32_t)((Word)work - (Word)(call + 5));
    memcpy(call + 1, &target, 4);
    return (Bridge)entry;
}

static void dispatched_list(void) {
    Bridge bridge = linked_bridge(worker_list);
    reset_state(state);
    Word got[3] = {0}, request[3] = {3, 11, 0};
    Word failed = bridge(0, got, request);
    assert(!failed && got[1] == 8192);
    for (Word i = 0; i < 1024; i++) assert(((Word *)got[0])[i] == 0x5a5a5a5a5a5a5a5aULL);
    assert(!heap_free((void *)got[0]).status);
    assert(state[CACHE_W] == 16 && state[CACHE_W + 2] == got[0] - 32);
    empty_boot();
}

enum { LARGE = 24 };
static struct Object large[MOST][LARGE], answer[MOST], lent;
static Word left[MOST][LARGE];

/* Frees and grows large mappings in every position, then leaves with most of them still held. */
static struct Out leaving(Word *closure, Word worker) {
    assert(closure[0] == 11);
    struct Object *o = large[worker];
    Word seed = 0x9e3779b97f4a7c15ULL * (worker + 1);
    for (Word i = 0; i < LARGE; i++) {
        if (i % 2) {
            o[i] = take(SLAB_LIMIT + 4096 * i + 1, 0, i << 32 | 1);
        } else {
            o[i] = take_list(8, 8, i << 32 | 1);
            push(o + i, SLAB_LIMIT / 8 + 512 * i);
        }
    }
    for (Word step = 0; step < 400; step++) {
        const Word i = next_random(&seed) % LARGE;
        if (i % 2) {
            drop(o + i);
            o[i] = take(SLAB_LIMIT + 1 + next_random(&seed) % (1 << 20), 0, step << 32 | 1);
        } else if (o[i].items < 1 << 18) {
            push(o + i, o[i].at[2] - o[i].items + 1);
        } else {
            drop(o + i);
            o[i] = take_list(8, 8, step << 32 | 1);
            push(o + i, SLAB_LIMIT / 8 + 1);
        }
    }
    for (Word i = 0; i < LARGE; i++) {
        check(o + i);
        left[worker][i] = i % 2 ? (Word)o[i].at : o[i].at[0];
    }
    /* What it hands back is its own mapping, a list too small for one, or the caller's. */
    struct Object *a = answer + worker;
    if (worker == 2) {
        *a = take_list(8, 8, 7);
        a->at[0] = lent.at[0];
        a->items = lent.items;
        a->first = lent.first;
    } else {
        *a = take_list(8, 8, worker << 40 | 1);
        push(a, worker == 1 ? 100 : 40000);
    }
    /* The dispatch returns lists of bytes. */
    a->at[1] = a->at[2] = 8 * a->items;
    return (struct Out){(Word)a->at, 0};
}

struct Hand {
    Bridge bridge;
    Word *result, request[3], failed;
};

static void *handing(void *raw) {
    struct Hand *h = raw;
    h->failed = h->bridge(0, h->result, h->request);
    return 0;
}

/* Stands in for the hook that runs the workers on threads. */
static Word on_threads(Word stack, Word workers, Word root, Word *request) {
    pthread_t threads[MOST];
    struct Hand hands[MOST];
    const Bridge bridge = linked_bridge(leaving);
    assert(stack && root && request[0] == workers && workers <= MOST);
    for (Word i = 0; i < workers; i++) {
        hands[i] = (struct Hand){bridge, (Word *)request[3] + 2 * i,
                                 {i, request[1], request[2]}, 1};
        assert(!pthread_create(threads + i, 0, handing, hands + i));
    }
    for (Word i = 0; i < workers; i++) {
        assert(!pthread_join(threads[i], 0));
        assert(!hands[i].failed);
    }
    return 0;
}

/* After the join nothing is left of a worker but the lists it handed back, which the caller can
 * read, grow and free. */
static void dispatched_mappings(void) {
    enum { WORKERS = 4 };
    extern unsigned char dispatch[];
    reset_state(state);
    state[EPOCH_W] = 0x100;
    state[PAR_CPUS_W] = MOST;
    state[PAR_HOOK_W] = (Word)on_threads;
    lent = take_list(8, 8, 99);
    push(&lent, 50000);
    struct Object got[WORKERS];
    Word rows[WORKERS], header[3] = {(Word)rows, WORKERS, WORKERS}, out = (Word)header, closure[2] = {11, 0};
    for (Word i = 0; i < WORKERS; i++) {
        got[i] = take_list(8, 8, 0);
        rows[i] = (Word)got[i].at;
    }
    const Word charged = state[LIMIT_W];
    struct Out run = ((struct Out(*)(Word *, Word *, Word))dispatch)(&out, closure, WORKERS);
    assert(!run.value && !state[MT_FLAG_W] && state[LIMIT_W] == charged);
    for (Word i = 0; i < WORKERS; i++) {
        for (Word j = 0; j < LARGE; j++) unmapped(left[i][j] - 32);
        assert(got[i].at[1] == 8 * answer[i].items);
        got[i].at[1] = got[i].at[2] = got[i].items = answer[i].items;
        got[i].first = answer[i].first;
        check(got + i);
    }
    check(&lent);
    assert(got[2].at[0] != lent.at[0]);
    for (Word i = 0; i < WORKERS; i++) {
        push(got + i, 70000);
        drop(got + i);
    }
    drop(&lent);
    assert(!state[LIMIT_W]);
    empty_boot();
}

static void growth_charges(void) {
    reset_state(state);
    state[EPOCH_W] = 0x100;
    const Word items = 16385, old = rounded(items * 13, 8), needed = rounded(2 * items * 13, 8);
    state[ROOT_LIMIT_W] = old + needed - 1;
    state[LIMIT_W] = ~state[ROOT_LIMIT_W];
    struct Object o = take_list(24, 13, 33);
    push(&o, items);
    Word *data = (Word *)o.at[0];
    Word before[4];
    memcpy(before, data - 4, sizeof before);
    assert(list_reserve(o.at, o.stride, 1, o.width, 4).status == 7);
    assert(o.at[0] == (Word)data && o.at[1] == o.items && o.at[2] == o.items);
    assert(!memcmp(before, data - 4, sizeof before));
    assert(state[CAUSE_REQ_W] == needed && state[CAUSE_REQ_W + 1] == needed - 1);
    assert(state[LIMIT_W] == ~(needed - 1));
    check(&o);
    Word outer[] = {state[LIMIT_W], 0, 0x200}, inner[] = {101, (Word)outer, 0x300};
    state[BOUND_W] = (Word)inner;
    state[EPOCH_W] = 0x300;
    assert(list_reserve(o.at, o.stride, 1, o.width, 4).status == 7);
    assert(state[LIMIT_W] == ~(needed - 1) && inner[0] == 101 && outer[0] == state[LIMIT_W]);
    assert(o.at[0] == (Word)data && !memcmp(before, data - 4, sizeof before));
    state[LIMIT_W] = ~needed;
    push(&o, 1);
    data = (Word *)o.at[0];
    assert(data[-4] >= 32 + o.at[2] * o.stride && data[-3] == 1);
    assert(data[-2] == 0x3ff && data[-1] == needed);
    assert(state[LIMIT_W] == UINT64_MAX && inner[0] == 101 && outer[0] == ~state[ROOT_LIMIT_W]);
    drop(&o);
    assert(state[LIMIT_W] == ~needed && inner[0] == 101 && outer[0] == ~state[ROOT_LIMIT_W]);
    empty_boot();
}

/* The compiler places the constructor's call to list_reserve. */
static void place_reserve_call(void) {
    uint8_t *at = (uint8_t *)(Word)list_one_block;
    while (memcmp(at, "\xe8\0\0\0", 5)) at++;
    void *page = (void *)((Word)at & -4096);
    assert(!mprotect(page, 8192, 7));
    const int32_t by = (int32_t)((Word)list_reserve - (Word)(at + 5));
    memcpy(at + 1, &by, sizeof by);
    assert(!mprotect(page, 8192, 5));
}

/* A charge is round8(capacity * width) and goes back to the limit it was admitted under. */
static void one_block_lists(void) {
    place_reserve_call();
    reset_state(state);
    static const struct {
        Word stride, count, alignment, inside;
    } edges[] = {{1, 1, 1, 1},      {1, 480, 1, 1},   {1, 481, 1, 0},  {8, 60, 8, 1},
                 {8, 61, 8, 0},    {16, 30, 16, 1},  {32, 15, 32, 0},  {8, 0, 8, 0},
                 {480, 1, 16, 1},  {488, 1, 8, 0},
                 {8, 512, 64, 0},  {1, 9, 4096, 0},  {8, 40000, 64, 0}, {1, 300000, 1 << 20, 0}};
    for (size_t i = 0; i < sizeof edges / sizeof *edges; i++) {
        const Word size = edges[i].stride * edges[i].count;
        for (int full = 0; full < 2; full++) {
            state[LIMIT_W] = full ? ~rounded(size, 8) : 0;
            struct Out got =
                list_one_block(edges[i].stride, edges[i].count, edges[i].stride, edges[i].alignment);
            Word *at = (Word *)got.value;
            assert(!got.status && at[1] == edges[i].count && at[2] == edges[i].count);
            assert((at[0] == (Word)(at + 4)) == edges[i].inside && !at[0] == !size);
            assert(state[LIMIT_W] == (full ? UINT64_MAX : rounded(size, 8)));
            assert(at[0] % edges[i].alignment == 0);
            /* The next list to ask for an aligned buffer gets this one, as it was left. */
            if (full && edges[i].alignment > 16) assert(((uint8_t *)at[0])[size - 1]);
            if (size) memset((void *)at[0], 0xa5, size);
            free_list(at);
            assert(state[LIMIT_W] == (full ? ~rounded(size, 8) : 0));
        }
        if (!size) continue;
        state[LIMIT_W] = ~(rounded(size, 8) - 1);
        assert(list_one_block(edges[i].stride, edges[i].count, edges[i].stride, edges[i].alignment)
                   .status == 7);
        assert(state[CAUSE_REQ_W] == rounded(size, 8));
        assert(state[CAUSE_REQ_W + 1] == rounded(size, 8) - 1);
        assert(state[LIMIT_W] == ~(rounded(size, 8) - 1));
        state[LIMIT_W] = 0;
        audit(0, 0, 0);
    }
    assert(list_one_block(16, 1ULL << 60, 16, 8).status == 7 && state[CAUSE_REQ_W] == UINT64_MAX);
    assert(!state[LIMIT_W]);
    audit(0, 0, 0);
    empty_boot();

    /* An inner limit admits what the lists grow to, and an outer one has the rest. */
    state[EPOCH_W] = 0x100;
    struct Object held[] = {take(100, 1000, 1), take_full(8, 5, 4, 8, 100), take_full(8, 8, 60, 8, 200),
                            take_full(24, 13, 9, 8, 900), take_full(8, 8, 8, 8, 1200)};
    enum { LISTS = sizeof held / sizeof *held };
    const Word first = 1000 + 24 + 480 + 120 + 64;
    assert(state[LIMIT_W] == first);
    audit(0, held, LISTS);
    Word outer[] = {state[LIMIT_W], 0, 0x200};
    state[BOUND_W] = (Word)outer;
    state[EPOCH_W] = 0x200;
    state[LIMIT_W] = UINT64_MAX - 40 - 960;
    push(held + 1, 1);
    push(held + 2, 1);
    assert(outer[0] == first - 24 - 480 && state[LIMIT_W] == UINT64_MAX);
    check(held + 1);
    check(held + 2);

    /* With no room left the items still move, and the whole charge stays where it was. */
    held[3].items = held[3].at[1] = 7;
    detach(held + 3);
    held[4].items = held[4].at[1] = 0;
    detach(held + 4);
    assert(held[3].at[2] == 9 && held[4].at[2] == 8);
    assert(outer[0] == 1000 + 120 + 64 && state[LIMIT_W] == UINT64_MAX);
    check(held + 3);
    Word *moved = (Word *)held[3].at[0];
    detach(held + 3);
    assert(held[3].at[0] == (Word)moved);
    held[3].at[0] = 0;
    free_list(held[3].at);
    assert(outer[0] == 1000 + 120 + 64);
    intact(moved, 21, 900);
    heap_free(moved);
    assert(outer[0] == 1000 + 64 && state[LIMIT_W] == UINT64_MAX);
    held[3].at = 0;
    drop(held + 1);
    drop(held + 2);
    drop(held + 4);
    assert(outer[0] == 1000 && state[LIMIT_W] == UINT64_MAX - 40 - 960);
    state[BOUND_W] = 0;
    state[EPOCH_W] = 0x100;
    state[LIMIT_W] = outer[0];
    audit(0, held, 1);
    drop(held);
    audit(0, 0, 0);

    /* With one item and a capacity of 255 the header reads like a mapping with one owner. */
    struct Out got = list_one_block(1, 255, 1, 1);
    Word *at = (Word *)got.value;
    at[1] = 1;
    *(uint8_t *)at[0] = 7;
    assert(!list_reserve(at, 1, 300000, 1, 4).status);
    assert(at[0] != (Word)(at + 4) && at[2] == 300001 && *(uint8_t *)at[0] == 7);
    assert(state[LIMIT_W] == 300008);
    free_list(at);
    assert(!state[LIMIT_W]);
    audit(0, 0, 0);
    empty_boot();
}

static void shared_growth(void) {
    struct Out spare = map_alloc(2 << 20, 0);
    assert(!spare.status && !heap_free((void *)spare.value).status);
    struct Object a = take_list(16, 8, 41), b = take_list(16, 8, 41);
    push(&a, 1);
    push(&a, 32767);
    const Word borrowed = state[OVERSIZE_W];
    assert(a.at[0] == spare.value && borrowed > (2 << 20));
    memcpy(b.at, a.at, 3 * sizeof(Word));
    b.items = a.items;
    b.charge = a.charge;
    Word *old = (Word *)b.at[0];
    assert(old[-3] == 1);
    old[-3]++;
    push(&a, 1);
    assert(a.at[0] != b.at[0] && old[-3] == 1 && ((Word *)a.at[0])[-3] == 1);
    assert(state[LIMIT_W] == a.charge + b.charge && !state[CACHE_W]);
    check(&a);
    ((Word *)a.at[0])[1]++;
    check(&b);
    ((Word *)a.at[0])[1]--;
    drop(&a);
    assert(state[LIMIT_W] == b.charge && state[OVERSIZE_W] == borrowed);
    drop(&b);
    assert(!state[LIMIT_W] && state[CACHE_W] == 32 && !state[OVERSIZE_W]);
    empty_boot();
}

/* With no cache, successful growth must use mremap when mmap fails and copy when
 * mremap fails. Only copying leaves the old mapping in the cache. */
static void refuse_syscall(int nr) {
    const pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        struct Object o = take_list(8, 5, 23);
        push(&o, 65536);
        Word base = o.at[0] - 32;
        struct sock_filter rows[] = {
            BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
            BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, nr, 0, 1),
            BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOMEM),
            BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
        };
        const struct sock_fprog filter = {sizeof rows / sizeof *rows, rows};
        assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
        assert(!prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter));
        push(&o, 1);
        assert(state[LIMIT_W] == o.charge && ((Word *)o.at[0])[-1] == o.charge);
        if (nr == SYS_mmap) {
            assert(!state[CACHE_W]);
            if (o.at[0] != base + 32) unmapped(base);
        } else {
            assert(o.at[0] != base + 32 && state[CACHE_W] == 16 && state[CACHE_W + 2] == base);
        }
        drop(&o);
        assert(!state[LIMIT_W]);
        _exit(0);
    }
    int status;
    assert(waitpid(child, &status, 0) == child && status == 0);
}

static void mapping_pressure(void) {
    const pid_t child = fork();
    assert(child >= 0);
    if (!child) {
        struct Object o = take(8 << 20, 0, 1);
        drop(&o);
        assert(state[CACHE_W + 1] > (8 << 20));
        FILE *statm = fopen("/proc/self/statm", "r");
        unsigned long pages;
        assert(statm && fscanf(statm, "%lu", &pages) == 1 && !fclose(statm));
        struct rlimit limit;
        assert(!getrlimit(RLIMIT_AS, &limit));
        limit.rlim_cur = pages * 4096;
        assert(!setrlimit(RLIMIT_AS, &limit));
        /* A different class must flush the idle mapping to get any address space. */
        struct Object smaller = take(4 << 20, 11, 5);
        assert(!state[CACHE_W] && !state[CACHE_W + 1] && state[LIMIT_W] == 11);
        drop(&smaller);
        assert(!state[LIMIT_W]);
        _exit(0);
    }
    int status;
    assert(waitpid(child, &status, 0) == child && status == 0);
}

static void bounded_spare(void) {
    const Word root = 96 << 20;
    state[ROOT_LIMIT_W] = root;
    state[LIMIT_W] = ~root;
    struct Out exact = map_alloc(512 << 10, 0), medium = map_alloc(16 << 20, 0);
    struct Out large = map_alloc(64 << 20, 0);
    assert(!exact.status && !medium.status && !large.status);
    const Word m = ((Word *)medium.value)[-4], l = ((Word *)large.value)[-4];
    heap_free((void *)exact.value);
    heap_free((void *)medium.value);
    heap_free((void *)large.value);
    assert(state[CACHE_W] == 48 && state[CACHE_W + 1] <= KEPT);
    struct Object hit = take_list(8, 8, 3);
    push(&hit, 1);
    push(&hit, 65535);
    assert(hit.at[0] == exact.value && !state[OVERSIZE_W]);
    struct Object a = take_list(8, 8, 1), b = take_list(8, 8, 2);
    push(&a, 1);
    push(&b, 1);
    push(&a, 65535);
    assert(a.at[0] == medium.value && state[OVERSIZE_W] == m);
    push(&b, 65535);
    assert(b.at[0] == large.value && state[OVERSIZE_W] == m + l && !state[CACHE_W]);
    drop(&hit);
    assert(state[CACHE_W + 1] && state[CACHE_W + 1] + m + l <= KEPT);
    struct Out extra = map_alloc(8 << 20, 0);
    assert(!extra.status && !heap_free((void *)extra.value).status);
    unmapped(extra.value - 32);
    struct Object pressure = take(8, 6 << 20, 17);
    assert(!state[CACHE_W] && state[OVERSIZE_W] == m + l);
    unmapped(exact.value - 32);
    drop(&pressure);
    const Word charge = state[LIMIT_W];
    state[LIMIT_W] = ~(Word)1024;
    assert(list_reserve(a.at, 8, 1, 8, 4).status == 7);
    assert(state[LIMIT_W] == ~(Word)1024 && state[OVERSIZE_W] == m + l);
    assert(a.at[0] == medium.value && a.at[1] == a.items && a.at[2] == a.items);
    state[LIMIT_W] = charge;
    check(&a);
    push(&a, 1);
    assert(state[OVERSIZE_W] == m + l);
    push(&a, (m >> 3) - a.items);
    assert(state[OVERSIZE_W] == l && ((Word *)a.at[0])[-4] > m);
    drop(&a);
    assert(state[CACHE_W + 1] + l <= KEPT);
    drop(&b);
    assert(!state[OVERSIZE_W] && state[CACHE_W + 1] <= KEPT && state[LIMIT_W] == ~root);
    empty_boot();
}

static void overlapping_growth(void) {
    const Word strides[] = {40, 48, 56, 64, 80};
    enum { N = sizeof strides / sizeof *strides };
    struct Object lists[N];
    Word addresses[N], lengths[N], total = 0;
    struct rusage warm, after;
    for (Word round = 0; round < 6; round++) {
        Word outstanding = 0;
        for (Word i = 0; i < N; i++) {
            lists[i] = take_list(strides[i], strides[i] / 2, (round + 1) << 40 | i << 32);
            push(&lists[i], 2048);
            push(&lists[i], 6144);
            if (round) {
                outstanding += lengths[i];
                assert(lists[i].at[0] == addresses[i]);
                assert(state[OVERSIZE_W] == outstanding);
                assert(state[CACHE_W + 1] + outstanding == total);
            }
        }
        for (Word i = 0; i < N; i++) {
            push(&lists[i], 8192);
            assert(state[OVERSIZE_W] == outstanding);
        }
        for (Word i = N; i--;) {
            push(&lists[i], 16384);
            if (!round) {
                addresses[i] = lists[i].at[0];
                lengths[i] = ((Word *)addresses[i])[-4];
                total += lengths[i];
            } else {
                outstanding -= lengths[i];
                assert(lists[i].at[0] == addresses[i]);
            }
            assert(state[OVERSIZE_W] == outstanding);
            drop(&lists[i]);
        }
        assert(!state[LIMIT_W] && state[CACHE_W] == N * 16 && state[CACHE_W + 1] == total);
        if (!round) assert(!getrusage(RUSAGE_SELF, &warm));
    }
    assert(!getrusage(RUSAGE_SELF, &after));
    assert(after.ru_minflt - warm.ru_minflt < (long)(total / 4096 / 8));
    empty_boot();
}

static void reuse_large_list(void) {
    const Word limit = 64 << 20;
    state[ROOT_LIMIT_W] = limit;
    state[LIMIT_W] = ~limit;
    Word base = 0;
    struct rusage warm, after;
    for (Word round = 0; round < 4; round++) {
        struct Object o = take_list(24, 12, 1 + (round << 32));
        push(&o, 4);
        for (Word count = 16384; count <= 2097152; count *= 2) {
            push(&o, count - o.items);
            assert(state[LIMIT_W] == ~limit + o.charge);
            if (round) assert(o.at[0] == base + 32);
        }
        assert(!state[OVERSIZE_W]);
        base = o.at[0] - 32;
        drop(&o);
        assert(state[LIMIT_W] == ~limit && state[CACHE_W] == 16);
        assert(state[CACHE_W + 2] == base && state[CACHE_W + 1] == *(Word *)base);
        assert(state[CACHE_W + 1] >= (48 << 20) && state[CACHE_W + 1] <= limit);
        if (!round) assert(!getrusage(RUSAGE_SELF, &warm));
    }
    assert(!getrusage(RUSAGE_SELF, &after));
    assert(after.ru_minflt - warm.ru_minflt < (48 << 20) / 4096 / 8);

    /* A nested bound does not supply the root's headroom. */
    Word outer[] = {state[LIMIT_W], 0, 0x100};
    state[BOUND_W] = (Word)outer;
    state[EPOCH_W] = 0x100;
    state[LIMIT_W] = ~(Word)16;
    struct Object small = take(16, 16, 3);
    drop(&small);
    assert(state[CACHE_W] == 16);
    state[BOUND_W] = 0;
    state[LIMIT_W] = outer[0];
    small = take(16, 20 << 20, 7);
    assert(!state[CACHE_W] && !state[CACHE_W + 1]);
    unmapped(base);
    struct Out large = map_alloc(48 << 20, 0);
    assert(!large.status && !heap_free((void *)large.value).status);
    assert(!state[CACHE_W]);
    unmapped(large.value - 32);
    drop(&small);
    assert(state[LIMIT_W] == ~limit);
    empty_boot();
}

/* The boot thread returns whole pages, and counts them until each is used again. */
static void returned_pages(void) {
    reset_state(state);
    state[EPOCH_W] = 0x100;
    reuse_every_class(0);
    free_large(0);
    assert(state[AWAY_W]);
    reuse_every_class(0);
    reuse_returned(0);
    audit(0, 0, 0);
    empty_boot();
    reset_state(state);
    generations(0);
    audit(0, 0, 0);
    empty_boot();
}

/* What a child that must trap leaves for its parent. */
static struct Fate {
    int armed, passed;
    Word pages[3][512];
} *fate;

static void arm(void) {
    for (Word id = 1; id < 3; id++) memcpy(fate->pages[id], worker_page(id), 4096);
    fate->armed = 1;
}

/* The calling thread as worker `id`, the only one of a dispatch. */
static void become(Word id) {
    state[BOOT_TID_W] = 1;
    state[WORKERS_W] = 1;
    state[WORKER_TIDS_W] = self();
    state[WORKER_STATES_W] = (Word)worker_page(id);
    state[MT_FLAG_W] = 1;
}

static Word owner_of(struct Out got) {
    assert(got.status == 0);
    return ((Word *)got.value)[-2] >> 56;
}

/* A worker finds its own page whichever hints others hold, and after its thread turns to the
 * work of another. */
static void find_page(void) {
    open_worker(1);
    open_worker(2);
    reset_state(state);
    become(1);
    state[WORKERS_W] = 2;
    state[WORKER_TIDS_W + 1] = 1;
    state[WORKER_STATES_W + 1] = (Word)worker_page(2);
    Word *hints = worker_page(1) + HINTS_W;
    for (Word empty = 0; empty < HINTS; empty++) {
        for (Word i = 0; i < HINTS; i++) hints[i] = (Word)(state + WORKER_TIDS_W + 1);
        hints[empty] = 0;
        assert(owner_of(map_alloc(16, 0)) == 193);
        assert(owner_of(list_new()) == 193);
    }
    memset(hints, 0, 8 * HINTS);
    assert(owner_of(map_alloc(16, 0)) == 193);
    state[WORKER_TIDS_W] = 0;
    state[WORKER_TIDS_W + 1] = self();
    assert(owner_of(map_alloc(16, 0)) == 194);
    assert(owner_of(list_new()) == 194);
    reset_state(state);
}

static void become_boot(void) {
    state[BOOT_TID_W] = self();
}

/* The boot thread leaves a list's one block free, and the next list of its class takes it. */
static void one_block_reuse(void) {
    reset_state(state);
    state[EPOCH_W] = 0x300;
    for (Word size = 1; size <= 480; size += size < 40 ? 1 : 11) {
        const Word class = (32 + size + 15) / 16, charge = rounded(size, 8);
        Word *at = (Word *)list_one_block(1, size, 1, 1).value;
        at[3] = 7;
        for (int turn = 0; turn < 2; turn++) {
            free_list(at);
            assert(state[FREE_W + class] == (Word)(at - 2) && at[-2] == class + DEAD);
            assert(!at[-1] && !state[LIMIT_W]);
            const struct Out got = list_one_block(1, size, 1, 1);
            assert(!got.status && got.value == (Word)at && !state[FREE_W + class]);
            assert(at[-2] == (0x300 | class) && at[-1] == charge && state[LIMIT_W] == charge);
            assert(at[0] == (Word)(at + 4) && at[1] == size && at[2] == size && !at[3]);
        }
        free_list(at);
    }

    /* A list from before a scope goes back to the limit outside it. */
    Word *at = (Word *)list_one_block(8, 13, 8, 8).value;
    Word outer[] = {1000, 0, 0x400};
    state[LIMIT_W] = 500;
    state[EPOCH_W] = 0x400;
    state[BOUND_W] = (Word)outer;
    free_list(at);
    assert(outer[0] == 1000 - 104 && state[LIMIT_W] == 500);
    state[BOUND_W] = 0;

    /* A limit never goes below zero, and a region keeps its lists. */
    at = (Word *)list_one_block(8, 13, 8, 8).value;
    state[LIMIT_W] = 10;
    free_list(at);
    assert(!state[LIMIT_W]);
    _Alignas(16) Word kept[8] = {0x400 | 254, 24, (Word)(kept + 6), 3, 3};
    state[LIMIT_W] = 100;
    free_list(kept + 2);
    assert(kept[0] == (0x400 | 254) && kept[1] == 24 && state[LIMIT_W] == 100);

    /* What the boot thread keeps mapped gives way to a list as to any other block. */
    state[LIMIT_W] = 0;
    heap_free((void *)map_alloc(300000, 0).value);
    assert(state[CACHE_W] == 16 && state[FREE_W + 9]);
    state[LIMIT_W] = ~200;
    at = (Word *)list_one_block(8, 13, 8, 8).value;
    assert(!state[CACHE_W] && state[LIMIT_W] == ~200 + 104);
    free_list(at);

    /* A worker takes nothing the boot thread left. */
    open_worker(1);
    become(1);
    const Word left = state[LIMIT_W];
    Word *theirs = (Word *)list_one_block(8, 13, 8, 8).value;
    assert(theirs != at && state[FREE_W + 9] == (Word)(at - 2) && state[LIMIT_W] == left);
    assert(worker_page(1)[LIMIT_W] == 104);
    free_list(theirs);
    become_boot();
    empty_boot();
}

static void borrowed_growth(void) {
    struct Object owner = take_list(24, 12, 12);
    push(&owner, 16384);
    Word *data = (Word *)owner.at[0];
    assert(!mprotect(data - 4, data[-4], PROT_READ));
    open_worker(1);
    become(1);
    struct Object o = take_list(owner.stride, owner.width, owner.first);
    memcpy(o.at, owner.at, 3 * sizeof(Word));
    o.items = owner.items;
    push(&o, 1);
    Word base = o.at[0] - 32;
    assert(o.at[0] != owner.at[0] && data[-3] == 1 && state[LIMIT_W] == owner.charge);
    audit(1, &o, 1);
    drop(&o);
    assert(!worker_page(1)[CACHE_W] && !worker_page(1)[LIMIT_W]);
    unmapped(base);
    Word *chunk = (Word *)worker_page(1)[CHUNKS_W];
    assert(!chunk[0] && !munmap(chunk, chunk[1]));
    state[MT_FLAG_W] = 0;
    assert(!mprotect(data - 4, data[-4], PROT_READ | PROT_WRITE));
    drop(&owner);
    empty_boot();
}

static void *ask(void *raw) {
    arm();
    map_alloc(16, 0);
    return raw;
}

static void unregistered(void) {
    pthread_t thread;
    become_boot();
    state[WORKERS_W] = 1;
    state[WORKER_TIDS_W] = 1;
    state[WORKER_STATES_W] = (Word)worker_page(1);
    state[MT_FLAG_W] = 1;
    assert(!pthread_create(&thread, 0, ask, 0));
    assert(!pthread_join(thread, 0));
}

/* The hint of a worker that is done names no page. */
static void finished(void) {
    become(1);
    map_alloc(16, 0);
    state[WORKER_TIDS_W] = 0;
    arm();
    map_alloc(16, 0);
}

static void low_next(Word size) {
    Word *at = (Word *)map_alloc(size, 0).value;
    heap_free(at);
    at[-1] = 8;
    arm();
    map_alloc(size, 0);
}

static void low_next_small(void) {
    low_next(100);
}

static void low_next_stepped(void) {
    low_next(5000);
}

static void low_next_list(void) {
    Word *at = (Word *)list_one_block(8, 4, 8, 8).value;
    free_list(at);
    at[-1] = 8;
    arm();
    list_one_block(8, 4, 8, 8);
}

static void low_next_header(void) {
    Word *at = (Word *)list_new().value;
    free_list(at);
    at[-1] = 8;
    arm();
    list_new();
}

static void other_worker(Word size) {
    become(1);
    void *theirs = (void *)map_alloc(size, 64).value;
    become(2);
    heap_free((void *)map_alloc(size, 64).value);
    arm();
    heap_free(theirs);
}

static void other_worker_small(void) {
    other_worker(100);
}

static void other_worker_large(void) {
    other_worker(100000);
}

static void other_worker_list(void) {
    become(1);
    Word *theirs = (Word *)list_new().value;
    list_reserve(theirs, 8, 4, 8, 4);
    become(2);
    arm();
    free_list(theirs);
}

static void worker_on_boot(void) {
    become(1);
    void *theirs = (void *)map_alloc(100, 64).value;
    become_boot();
    arm();
    heap_free(theirs);
}

static void reserve_foreign(void) {
    Word *theirs = (Word *)list_new().value;
    list_reserve(theirs, 8, 1, 8, 4);
    become(1);
    arm();
    list_reserve(theirs, 8, 1, 8, 4);
}

static void reserve_other_worker(void) {
    become(1);
    Word *theirs = (Word *)list_new().value;
    become(2);
    arm();
    list_reserve(theirs, 8, 1, 8, 4);
}

static void boot_reserves_worker(void) {
    become(1);
    Word *theirs = (Word *)list_new().value;
    list_reserve(theirs, 8, 1, 8, 4);
    become_boot();
    arm();
    list_reserve(theirs, 8, 1, 8, 4);
}

static void detach_other_worker(void) {
    become(1);
    Word *theirs = (Word *)list_one_block(8, 4, 8, 8).value;
    become(2);
    arm();
    list_detach(theirs, 8, 8);
}

static void grow_foreign_backing(void) {
    become(1);
    struct Object o = take_list(8, 8, 1);
    push(&o, 65536);
    become(2);
    Word *mine = (Word *)list_new().value;
    memcpy(mine, o.at, 3 * sizeof(Word));
    arm();
    list_reserve(mine, 8, 1, 8, 4);
}

static void worker_twice(void) {
    become(1);
    void *at = (void *)map_alloc(100, 64).value;
    heap_free(at);
    arm();
    heap_free(at);
}

#ifdef HIRSEL_DEBUG_HEAP
static void twice(Word size) {
    void *at = (void *)map_alloc(size, size).value;
    heap_free(at);
    arm();
    heap_free(at);
}

static void twice_small(void) {
    twice(100);
}

static void twice_empty(void) {
    twice(0);
}

static void twice_stepped(void) {
    twice(5000);
}

static void twice_large(void) {
    twice(100000);
}

static void twice_kept(void) {
    twice(300000);
}

static void twice_worker_large(void) {
    become(1);
    twice(100000);
}

static void twice_list(void) {
    Word *at = (Word *)list_new().value;
    list_reserve(at, 8, 4, 8, 4);
    free_list(at);
    arm();
    free_list(at);
}

/* Changes one byte of a free block, then takes the block. */
static void late(Word size, Word byte) {
    uint8_t *at = (uint8_t *)map_alloc(size, size).value;
    heap_free(at);
    at[byte] ^= 1;
    arm();
    map_alloc(size, size);
}

static void late_first(void) {
    late(96, 0);
}

static void late_last(void) {
    late(96, 95);
}

static void late_stepped(void) {
    late(5000, 5119);
}

static void late_large(void) {
    late(SLAB_LIMIT, SLAB_LIMIT / 2);
}

static void late_worker(void) {
    become(1);
    late(2048, 1024);
}

static void late_header(void) {
    Word *at = (Word *)list_new().value;
    free_list(at);
    at[1] = 0;
    arm();
    list_new();
}

static void late_growth(void) {
    Word *list = (Word *)list_new().value;
    uint8_t *at = (uint8_t *)map_alloc(64, 64).value;
    heap_free(at);
    at[63] = 0;
    arm();
    list_reserve(list, 8, 8, 8, 8);
}

/* The pages that a free block gave back read as zero, not as 0xDD. */
static void late_returned(void) {
    free_large(0);
    for (Word *p = (Word *)state[FREE_W + LAST_CLASS]; p; p = (Word *)p[1])
        if ((p[0] & ~DEAD) >> 8) ((uint8_t *)p)[SLAB_LIMIT / 2] = 1;
    arm();
    for (Word i = 0; i < MANY; i++) map_alloc(SLAB_LIMIT, 0);
}
#endif

static void misuse(void) {
    static const struct {
        const char *name;
        void (*run)(void);
    } cases[] = {
#define CASE(f) {#f, f}
        CASE(unregistered),
        CASE(finished),
        CASE(low_next_small),
        CASE(low_next_stepped),
        CASE(low_next_list),
        CASE(low_next_header),
        CASE(other_worker_small),
        CASE(other_worker_large),
        CASE(other_worker_list),
        CASE(worker_on_boot),
        CASE(reserve_foreign),
        CASE(reserve_other_worker),
        CASE(boot_reserves_worker),
        CASE(detach_other_worker),
        CASE(grow_foreign_backing),
        CASE(worker_twice),
#ifdef HIRSEL_DEBUG_HEAP
        CASE(twice_empty),
        CASE(twice_small),
        CASE(twice_stepped),
        CASE(twice_large),
        CASE(twice_kept),
        CASE(twice_worker_large),
        CASE(twice_list),
        CASE(late_first),
        CASE(late_last),
        CASE(late_stepped),
        CASE(late_large),
        CASE(late_worker),
        CASE(late_header),
        CASE(late_growth),
        CASE(late_returned),
#endif
#undef CASE
    };
    fate = mmap(0, sizeof *fate, 3, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    assert(fate != MAP_FAILED);
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        memset(fate, 0, sizeof *fate);
        open_worker(1);
        open_worker(2);
        reset_state(state);
        const pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            /* A core handler would take a second for each trap, whatever the size limit. */
            assert(!prctl(PR_SET_DUMPABLE, 0));
            cases[i].run();
            fate->passed = 1;
            _exit(0);
        }
        int status = 0;
        assert(waitpid(child, &status, 0) == child);
        int trapped = WIFSIGNALED(status) && WTERMSIG(status) == SIGILL;
        /* The trap comes before any change to a worker's lists or charge. */
        if (cases[i].run == other_worker_small || cases[i].run == other_worker_large
            || cases[i].run == other_worker_list || cases[i].run == worker_on_boot
            || cases[i].run == grow_foreign_backing)
            for (Word id = 1; id < 3; id++)
                trapped &= !memcmp(fate->pages[id], worker_page(id), 8 * HINTS_W);
        if (!trapped || !fate->armed || fate->passed) {
            fprintf(stderr, "%s: wait status %#x, armed %d, passed %d\n", cases[i].name, status,
                    fate->armed, fate->passed);
            exit(1);
        }
    }
}

int main(void) {
    void *at = mmap(state, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    assert(at == (void *)state);
    Word *worker_state = mmap(0, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(worker_state != MAP_FAILED);

    /* Aligned backing blocks: 16-byte allocation header + payload. */
    _Alignas(16) Word buf_block[16];
    _Alignas(16) Word hdr_block[8];

    /* 1. Fast path: uncharged class-2 header with epoch and non-null buffer. */
    reset_state(state);
    state[LIMIT_W] = 1000;
    const Word sentinel = 0x1234567800ULL;
    state[HEADER_FREE_W] = sentinel;
    memset(buf_block, 0, sizeof(buf_block));
    memset(hdr_block, 0, sizeof(hdr_block));
    buf_block[0] = 0x300ULL | 4ULL;
    buf_block[1] = 64;
    hdr_block[0] = 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 936);
    assert(state[FREE_W + 4] == (Word)buf_block);
    assert(buf_block[0] == 4 + DEAD);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    /* 2. Null pointer and null buffers (uncharged and charged headers). */
    reset_state(state);
    state[LIMIT_W] = 500;
    state[HEADER_FREE_W] = sentinel;
    call_free_list(0);
    assert(state[LIMIT_W] == 500);
    assert(state[HEADER_FREE_W] == sentinel);

    memset(hdr_block, 0, sizeof(hdr_block));
    hdr_block[0] = 0x500ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = 0; /* null data buffer */
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 500);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    memset(hdr_block, 0, sizeof(hdr_block));
    hdr_block[0] = 0x600ULL | HEADER_CLASS;
    hdr_block[1] = 48; /* charged header with null buffer */
    hdr_block[2] = 0;
    state[HEADER_FREE_W] = sentinel;
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 452);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    /* 3. Accounting: charged class-2 header (root + open bound) and non-class-2 header. */
    reset_state(state);
    state[LIMIT_W] = 500;
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 32;
    hdr_block[0] = 0x200ULL | HEADER_CLASS;
    hdr_block[1] = 96;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 372);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    /* Open bound frame: header predates bound (epoch 0x100 < 0x200), buffer is inside (0x200). */
    reset_state(state);
    Word bound_frame[3] = {400, 0, 0x200ULL};
    state[LIMIT_W] = 100;
    state[BOUND_W] = (Word)bound_frame;
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 32;
    hdr_block[0] = 0x100ULL | HEADER_CLASS;
    hdr_block[1] = 80;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);
    assert(state[LIMIT_W] == 68);
    assert(bound_frame[0] == 320);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    /* Non-class-2 uncharged header must route through ordinary release to class 3. */
    reset_state(state);
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x400ULL | 3ULL;
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(state[FREE_W + 3] == (Word)hdr_block);
    assert(hdr_block[0] == 3 + DEAD);
    assert(hdr_block[1] == 0);

    /* 4. Multi-threaded fallback: boot-owned block skipped, worker-owned freed to worker heap. */
    reset_state(state);
    reset_state(worker_state);
    state[MT_FLAG_W] = 1;
    __asm__("movq %%fs:0, %0" : "=r"(state[BOOT_TID_W]));
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x100ULL | HEADER_CLASS; /* bit 63 clear => boot-owned */
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(hdr_block[0] == (0x100ULL | HEADER_CLASS));

    const Word worker_sentinel = 0x9988776600ULL;
    worker_state[HEADER_FREE_W] = worker_sentinel;
    /* A worker's blocks have bits 62 and 63 and the low six bits of its page's number. */
    const Word owner = (Word)worker_state >> 12 & 63;
    buf_block[0] = (192 | owner) << 56 | 4ULL;
    buf_block[1] = 0;
    hdr_block[0] = (192 | owner) << 56 | 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    struct WorkerArgs wa = {worker_state, buf_block, hdr_block};
    pthread_t th;
    assert(pthread_create(&th, 0, worker_free_thread, &wa) == 0);
    assert(pthread_join(th, 0) == 0);
    assert(state[HEADER_FREE_W] == sentinel);
    assert(worker_state[FREE_W + 4] == (Word)buf_block);
    assert(buf_block[0] == ((64 | owner) << 56 | 4) + DEAD);
    assert(worker_state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == ((64 | owner) << 56 | HEADER_CLASS) + DEAD);
    assert(hdr_block[1] == worker_sentinel);

    /* 5. Tracing enabled: both buffer and header release records emitted on fd 198. */
    reset_state(state);
    int pfd[2];
    assert(pipe2(pfd, O_NONBLOCK) == 0);
    assert(dup2(pfd[1], 198) == 198);
    observer(0x10000000, NULL);
    assert(state[OBSERVE_W]);
    state[HEADER_FREE_W] = sentinel;
    buf_block[0] = 0x200ULL | 4ULL;
    buf_block[1] = 0;
    hdr_block[0] = 0x200ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = (Word)(buf_block + 2);
    call_free_list(hdr_block + 2);

    struct TraceRecord recs[3];
    ssize_t got = read_full(pfd[0], recs, sizeof(struct TraceRecord) * 2);
    assert(got == (ssize_t)(sizeof(struct TraceRecord) * 2));
    char extra = 0;
    assert(read(pfd[0], &extra, 1) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK));
    assert(recs[0].ptr == (Word)(buf_block + 2));
    assert(recs[0].size == 256 && recs[0].cls == 256);
    assert((recs[0].caller >> 63) == 1);
    assert(recs[1].ptr == (Word)(hdr_block + 2));
    assert(recs[1].size == 256 && recs[1].cls == 256);
    assert((recs[1].caller >> 63) == 1);
    assert(recs[0].caller == recs[1].caller);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);
    assert(hdr_block[1] == sentinel);

    /* Tracing enabled with null buffer: exactly 1 record (header release). */
    state[HEADER_FREE_W] = sentinel;
    hdr_block[0] = 0x300ULL | HEADER_CLASS;
    hdr_block[1] = 0;
    hdr_block[2] = 0;
    call_free_list(hdr_block + 2);
    got = read_full(pfd[0], recs, sizeof(struct TraceRecord));
    assert(got == (ssize_t)sizeof(struct TraceRecord));
    assert(read(pfd[0], &extra, 1) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK));
    assert(recs[0].ptr == (Word)(hdr_block + 2));
    assert(recs[0].size == 256 && recs[0].cls == 256);
    assert((recs[0].caller >> 63) == 1);
    assert(state[HEADER_FREE_W] == (Word)hdr_block);
    assert(hdr_block[0] == HEADER_CLASS + DEAD);

    reset_state(state);
    struct Object traced = take_list(24, 12, 31);
    push(&traced, 16384);
    const Word old = traced.at[0];
    observer(0x10000000, NULL);
    push(&traced, 1);
    got = read_full(pfd[0], recs, 2 * sizeof *recs);
    assert(got == 2 * sizeof *recs);
    assert(recs[0].ptr == old && recs[0].cls == 256 && recs[0].size == 256);
    assert(recs[1].ptr == traced.at[0] && recs[1].cls == 255);
    assert(recs[1].size == 32768 * traced.stride && recs[0].caller == recs[1].caller);
    assert(read(pfd[0], &extra, 1) == -1 && (errno == EAGAIN || errno == EWOULDBLOCK));
    state[OBSERVE_W] = 0;
    drop(&traced);
    empty_boot();
    close(198);
    close(pfd[0]);
    close(pfd[1]);

    sampled_lifetimes(1);
    sampled_lifetimes(97);
    sampled_lifetimes(524288);
    sampled_lifetimes(1ULL << 40);

    open_workers();
    kept_mappings();
    dispatched_list();
    dispatched_mappings();
    growth_charges();
    one_block_lists();
    one_block_reuse();
    shared_growth();
    refuse_syscall(SYS_mmap);
    refuse_syscall(SYS_mremap);
    mapping_pressure();
    bounded_spare();
    overlapping_growth();
    reuse_large_list();
    borrowed_growth();
    returned_pages();
    find_page();
    contend(4);
    contend(8);
    misuse();
    return 0;
}

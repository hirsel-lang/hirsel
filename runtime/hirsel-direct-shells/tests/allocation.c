#define _GNU_SOURCE
#include "../../include/hirsel_core_rt.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <ucontext.h>
#include <unistd.h>
#ifdef __x86_64__
#include "held.c"
#ifndef NO_EMITTERS
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#endif

static bool unmapped(const void *p) {
    unsigned char vec;
    return mincore((void *)held_page(p), 1, &vec) == -1 && errno == ENOMEM;
}

#ifdef NO_EMITTERS
// An archive with the embedding takes every block from its host's calloc and returns it through
// free (docs/spec/embed.md). Whether the pages then leave the address space is up to the host,
// so there the law reads the host's books. Every other archive maps its blocks and unmaps them.
extern const char hirsel_embed_archive_start[] __attribute__((weak));
void *__libc_calloc(size_t count, size_t size);
void __libc_free(void *p);
static struct { uintptr_t from, to; bool marked; } lent[4096];
static size_t lent_count;
static pthread_mutex_t books = PTHREAD_MUTEX_INITIALIZER;
static _Thread_local struct {
    uintptr_t context;
    void *block;
    size_t size;
} recycle;

static bool embeds(void) { return hirsel_embed_archive_start != NULL; }

void *calloc(size_t count, size_t size) {
    void *p;
    if (recycle.block && count == 1 && size == recycle.size) {
        p = memset(recycle.block, 0, size);
        recycle.block = NULL;
    } else {
        p = __libc_calloc(count, size);
    }
    if (!p) return NULL;
    pthread_mutex_lock(&books);
    if (lent_count == sizeof lent / sizeof *lent) abort();
    lent[lent_count].from = (uintptr_t)p;
    lent[lent_count].to = (uintptr_t)p + count * size;
    lent[lent_count++].marked = false;
    pthread_mutex_unlock(&books);
    return p;
}

void free(void *p) {
    pthread_mutex_lock(&books);
    for (size_t i = 0; p && i < lent_count; ++i)
        if (lent[i].from == (uintptr_t)p) {
            if (lent[i].from <= recycle.context && recycle.context < lent[i].to) {
                recycle.block = p;
                recycle.size = lent[i].to - lent[i].from;
                recycle.context = 0;
                p = NULL;
            }
            lent[i] = lent[--lent_count];
            break;
        }
    pthread_mutex_unlock(&books);
    __libc_free(p);
}

// Whether the host still lends the block that holds p, or one marked since it was lent.
static bool on_loan(const void *p, bool mark, bool marked) {
    bool found = false;
    pthread_mutex_lock(&books);
    for (size_t i = 0; !found && i < lent_count; ++i)
        if ((uintptr_t)p >= lent[i].from && (uintptr_t)p < lent[i].to) {
            lent[i].marked |= mark;
            found = !marked || lent[i].marked;
            break;
        }
    pthread_mutex_unlock(&books);
    return found;
}

// A marked block comes from the one allocator its archive was linked with.
static void mark_block(const void *p) {
    assert(on_loan(p, true, false) == embeds());
    if (!embeds()) mark_held(p);
}

static bool block_held(const void *p) { return embeds() ? on_loan(p, false, true) : still_held(p); }
static bool block_gone(const void *p) { return embeds() ? !on_loan(p, false, false) : unmapped(p); }
#else
static void mark_block(const void *p) { mark_held(p); }
static bool block_held(const void *p) { return still_held(p); }
static bool block_gone(const void *p) { return unmapped(p); }
#endif
#endif

typedef HirselCoreContext Context;
typedef HirselCoreAllocation Allocation;
extern uint64_t hirsel_core_test_sweep_begin(uint64_t, uint64_t);
extern uint64_t hirsel_core_test_sweep_end(void);

enum { WORKERS = 4, BLOCKS = 1536, SIZE = 64, SHARES = 10000 };
static pthread_barrier_t ready;
static uint64_t shared;
static void *blocks[BLOCKS];

static void sync_workers(void) {
    int rc = pthread_barrier_wait(&ready);
    assert(!rc || rc == PTHREAD_BARRIER_SERIAL_THREAD);
}

static void *release_remote(void *arg) {
    size_t i = (uintptr_t)arg;
    for (size_t j = 0; j < SHARES; ++j) hirsel_core_share(&shared, true);
    for (; i < BLOCKS / 2; i += WORKERS) hirsel_core_free(blocks[i], SIZE);
    sync_workers();
    sync_workers();
    for (; i < BLOCKS; i += WORKERS) hirsel_core_free(blocks[i], SIZE);
    return NULL;
}

static void *allocate(Context *ctx) {
    Allocation a = hirsel_core_alloc(ctx, NULL, SIZE, 32, SIZE, false, 0);
    assert(a.pointer && !((uintptr_t)a.pointer & 31));
    memset(a.pointer, 0x55, SIZE);
    return a.pointer;
}

static void *foreign_miss_worker(void *arg) {
    void *p = arg;
    Context *other = hirsel_core_context_new(65536);
    hirsel_core_task_bind(other);
    assert(!hirsel_core_free_small(other, p, SIZE));
    hirsel_core_free_miss(other, p, SIZE);
    hirsel_core_context_free(other);
    return NULL;
}

static void assert_room(Context *ctx, uint64_t room) {
    Allocation check = hirsel_core_frame_admit(ctx, room + 1, false);
    assert(!check.pointer && check.capacity.available == room);
}

// Draining a stack of transferred grants must reach every suspended local
// scope, but never follow a grant's funding edge into another running task.
static void verify_grant_refunds(void) {
    enum { ROOM = 8192, GRANT = 512, FRAME = 37, DEPTH = 3 };
    void *resources[DEPTH], *pending[DEPTH + 1];
    Context *source = hirsel_core_context_new(ROOM);
    Context *receiver = hirsel_core_context_new(ROOM);
    hirsel_core_task_bind(source);
    void *foreign = allocate(source);
    uint64_t slots[DEPTH][7];
    for (int i = 0; i < DEPTH; ++i) {
        resources[i] = hirsel_core_resource_alloc(source, 8, 8, 8, GRANT).pointer;
        assert(resources[i]);
    }
    const uint64_t remaining = ROOM - DEPTH * (GRANT + 8 + 32);
    hirsel_core_task_bind(receiver);
    for (int i = 0; i <= DEPTH; ++i) {
        if (i) hirsel_core_finalizer_begin(receiver, resources[i - 1], slots[i - 1]);
        assert(hirsel_core_frame_admit(receiver, FRAME, false).pointer);
        pending[i] = allocate(receiver);
    }
    hirsel_core_free(foreign, SIZE);
    for (int i = 0; i <= DEPTH; ++i) {
        pthread_t worker;
        assert(!pthread_create(&worker, NULL, foreign_miss_worker, pending[i]));
        assert(!pthread_join(worker, NULL));
    }
    hirsel_core_refunds_drain(receiver);
    hirsel_core_task_bind(source);
    assert_room(source, remaining - SIZE);
    hirsel_core_refunds_drain(source);
    assert_room(source, remaining);
    hirsel_core_task_bind(receiver);
    for (int i = DEPTH; i >= 0; --i) {
        assert_room(receiver, (i ? GRANT : ROOM) - FRAME);
        hirsel_core_frame_refund(receiver, FRAME);
        if (i) {
            hirsel_core_finalizer_end(receiver, resources[i - 1], slots[i - 1]);
            hirsel_core_resource_free(resources[i - 1], 8);
        }
    }
    assert_room(receiver, ROOM);
    hirsel_core_context_free(receiver);
    hirsel_core_task_bind(source);
    hirsel_core_refunds_drain(source);
    assert_room(source, ROOM);
    hirsel_core_context_free(source);
}

static void release_charge(Context *ctx, void *p, uint64_t charge) {
    if (!hirsel_core_free_small(ctx, p, charge)) hirsel_core_free_miss(ctx, p, charge);
}

static void release(Context *ctx, void *p) { release_charge(ctx, p, SIZE); }

// Credit leaving a closed limit reaches the nearest open payer exactly once, whether
// that payer is the owner's own open limit, a closed limit further up or a foreign task.
static void verify_nested_returns(Context *ctx, uint64_t room) {
    enum { OUTER = 1024, INNER = 256 };
    pthread_t t;

    // Inner close forwards its leftover to the open outer limit, and the inner block's
    // return walks the closed inner limit and credits the open outer limit.
    assert(hirsel_core_limit_enter(ctx, OUTER).pointer);
    assert(hirsel_core_limit_enter(ctx, INNER).pointer);
    void *inner = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(inner);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, OUTER - INNER + (INNER - SIZE));
    release(ctx, inner);
    assert_room(ctx, OUTER);
    hirsel_core_limit_exit(ctx);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, room);

    // Both limits closed: the inner block's return releases the inner limit, passes the
    // closed outer limit and credits the root, and the outer block's return then
    // releases the outer limit.
    assert(hirsel_core_limit_enter(ctx, OUTER).pointer);
    void *outer = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(outer);
    assert(hirsel_core_limit_enter(ctx, INNER).pointer);
    inner = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(inner);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, room - 2 * SIZE);
    release(ctx, inner);
    assert_room(ctx, room - SIZE);
    release(ctx, outer);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, room);

    // A foreign task returning a block of the closed inner limit posts the credit to the
    // open outer limit's inbox instead.
    assert(hirsel_core_limit_enter(ctx, OUTER).pointer);
    assert(hirsel_core_limit_enter(ctx, INNER).pointer);
    inner = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(inner);
    hirsel_core_limit_exit(ctx);
    assert(!pthread_create(&t, NULL, foreign_miss_worker, inner));
    assert(!pthread_join(t, NULL));
    assert_room(ctx, OUTER - SIZE);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, OUTER);
    hirsel_core_limit_exit(ctx);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, room);

    // Three levels: the deepest block's return passes two closed limits.
    assert(hirsel_core_limit_enter(ctx, OUTER).pointer);
    assert(hirsel_core_limit_enter(ctx, OUTER / 2).pointer);
    assert(hirsel_core_limit_enter(ctx, INNER).pointer);
    inner = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(inner);
    hirsel_core_limit_exit(ctx);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, OUTER - SIZE);
    release(ctx, inner);
    assert_room(ctx, OUTER);
    hirsel_core_limit_exit(ctx);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, room);
}

// Blocks of two ended limits come back by turns to a limit that then ends itself. Before that,
// an allocation gets every byte that is back and not one more.
static void verify_room_after_limits(Context *ctx) {
    enum { LIMITS = 2, EACH = 4, BACK = LIMITS * EACH * SIZE };
    void *held[LIMITS][EACH];
    assert(hirsel_core_limit_enter(ctx, BACK).pointer);
    for (int k = 0; k < LIMITS; ++k) {
        assert(hirsel_core_limit_enter(ctx, EACH * SIZE).pointer);
        for (int i = 0; i < EACH; ++i) held[k][i] = allocate(ctx);
        hirsel_core_limit_exit(ctx);
    }
    for (int i = 0; i < EACH; ++i)
        for (int k = 0; k < LIMITS; ++k) release(ctx, held[k][i]);
    Allocation a = hirsel_core_alloc(ctx, NULL, SIZE, 8, BACK + 1, false, 0);
    assert(!a.pointer && a.capacity.requested == BACK + 1 && a.capacity.available == BACK);
    a = hirsel_core_alloc(ctx, NULL, SIZE, 8, BACK, false, 0);
    assert(a.pointer);
    release_charge(ctx, a.pointer, BACK);
    hirsel_core_limit_exit(ctx);
}

static void verify_free_small_miss(Context *ctx, uint64_t room, bool expect_fast_hit) {
    // Null handling: no-op, budget unchanged.
    hirsel_core_free_miss(ctx, NULL, SIZE);
    hirsel_core_free_miss(NULL, NULL, SIZE);
    assert(hirsel_core_frame_admit(ctx, room, false).pointer);
    hirsel_core_frame_refund(ctx, room);

    // 1. Local small release (fast hit when unobserved) and non-small miss (>512 B).
    void *small = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(small);
    bool fast = hirsel_core_free_small(ctx, small, SIZE);
    if (expect_fast_hit) assert(fast);
    if (!fast) hirsel_core_free_miss(ctx, small, SIZE);

    void *wide = hirsel_core_alloc(ctx, NULL, 2048, 8, 2048, false, 0).pointer;
    assert(wide);
    assert(!hirsel_core_free_small(ctx, wide, 2048));
    hirsel_core_free_miss(ctx, wide, 2048);

    // 2. Closed-payer release refunds exactly once.
    assert(hirsel_core_limit_enter(ctx, 1024).pointer);
    void *escaped = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(escaped);
    hirsel_core_limit_exit(ctx);
    release(ctx, escaped);
    hirsel_core_refunds_drain(ctx);
    Allocation check = hirsel_core_frame_admit(ctx, room + 1, false);
    assert(!check.pointer && check.capacity.available == room);

    // 3. Cross-task / foreign-inbox release via free_small miss -> free_miss.
    void *remote = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(remote);
    pthread_t t;
    assert(!pthread_create(&t, NULL, foreign_miss_worker, remote));
    assert(!pthread_join(t, NULL));
    hirsel_core_refunds_drain(ctx);
    check = hirsel_core_frame_admit(ctx, room + 1, false);
    assert(!check.pointer && check.capacity.available == room);

    verify_nested_returns(ctx, room);
    verify_room_after_limits(ctx);

    // 4. Lent-frame unlinking + non-lent free while lent_frames != 0.
    uint8_t frame_buf[SIZE];
    assert(hirsel_core_admit_lent_frame(ctx, frame_buf, SIZE, SIZE, false).pointer == frame_buf);
    void *other_small = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(other_small);
    assert(!hirsel_core_free_small(ctx, other_small, SIZE));
    hirsel_core_free_miss(ctx, other_small, SIZE);
    assert(!hirsel_core_free_small(ctx, frame_buf, SIZE));
    hirsel_core_free_miss(ctx, frame_buf, SIZE);

    // Lent list is empty again, and budget is restored exactly once.
    void *after = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0).pointer;
    assert(after);
    fast = hirsel_core_free_small(ctx, after, SIZE);
    if (expect_fast_hit) assert(fast);
    if (!fast) hirsel_core_free_miss(ctx, after, SIZE);

    check = hirsel_core_frame_admit(ctx, room + 1, false);
    assert(!check.pointer && check.capacity.available == room);
    assert(hirsel_core_frame_admit(ctx, room, false).pointer);
    hirsel_core_frame_refund(ctx, room);
}

static uint8_t exercise(Context *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    assert(config && out);
    uint64_t room = hirsel_core_test_sweep_begin(1, 0);
    Allocation a = hirsel_core_alloc(ctx, NULL, SIZE, 8, 1, true, 0);
    assert(!a.pointer && a.capacity.requested == UINT64_MAX && a.capacity.available == room);
    a = hirsel_core_alloc(ctx, NULL, SIZE, 8, SIZE, false, 0);
    assert(!a.pointer && a.capacity.requested == SIZE && a.capacity.available == room);
    assert(hirsel_core_test_sweep_end() == 1);
    assert(hirsel_core_limit_enter(ctx, BLOCKS * SIZE).pointer);
    for (size_t i = 0; i < BLOCKS; ++i) blocks[i] = allocate(ctx);
    a = hirsel_core_frame_admit(ctx, 1, false);
    assert(!a.pointer && a.capacity.requested == 1 && !a.capacity.available);
    // A list's header still fits under a full limit, as a new slot and as a returned one, and
    // leaves the limit full. Its first charged byte is refused.
    for (int i = 0; i < 2; ++i) {
        uint64_t *header = hirsel_core_alloc(ctx, NULL, 32, 8, 0, false, 0).pointer;
        assert(header && !header[0] && !header[1] && !header[2] && !header[3]);
        header[0] = header[3] = UINT64_MAX;
        assert(!hirsel_core_alloc(ctx, NULL, 32, 8, 1, false, 0).pointer);
        hirsel_core_free(header, 0);
        a = hirsel_core_frame_admit(ctx, 1, false);
        assert(!a.pointer && a.capacity.requested == 1 && !a.capacity.available);
    }

    pthread_t workers[WORKERS];
    hirsel_core_counted_init(&shared, true);
    assert(!pthread_barrier_init(&ready, NULL, WORKERS + 1));
    for (uintptr_t i = 0; i < WORKERS; ++i)
        assert(!pthread_create(&workers[i], NULL, release_remote, (void *)i));
    sync_workers();
    assert(!hirsel_core_frame_admit(ctx, 1, false).pointer);
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, BLOCKS / 2 * SIZE, false).pointer);
    hirsel_core_frame_refund(ctx, BLOCKS / 2 * SIZE);
    sync_workers();
    // Race remote returns against closing the payer and rotating the slab.
    hirsel_core_limit_exit(ctx);
    for (size_t i = 0; i < BLOCKS / 2; ++i) blocks[i] = allocate(ctx);
    for (size_t i = 0; i < BLOCKS / 2; ++i) hirsel_core_free(blocks[i], SIZE);
    for (size_t i = 0; i < WORKERS; ++i) assert(!pthread_join(workers[i], NULL));
    assert(!pthread_barrier_destroy(&ready));
    assert(shared == 1 + WORKERS * SHARES);
    while (!hirsel_core_try_unwrap(&shared, true))
        assert(!hirsel_core_arc_decrement_for_replay(&shared));
    assert(hirsel_core_arc_decrement_for_replay(&shared));
    hirsel_core_refunds_drain(ctx);
    a = hirsel_core_frame_admit(ctx, room + 1, false);
    assert(!a.pointer && a.capacity.available == room);
    assert(hirsel_core_frame_admit(ctx, room, false).pointer);
    hirsel_core_frame_refund(ctx, room);
    verify_free_small_miss(ctx, room, false);
    return 0;
}

static bool descend(Context *ctx, void *data, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx;
    if (*cursor || !*(void **)data) return true;
    *cursor = 1;
    void *child = *(void **)data;
    hirsel_core_release_buffer_enqueue(work, child, 16, child, descend, 0);
    return false;
}

typedef struct Link {
    uint64_t refs;
    struct Link *edges[2];
    bool atomic;
} Link;

static Link *link_new(Context *ctx, bool atomic, Link *a, Link *b) {
    Allocation r = hirsel_core_alloc(ctx, NULL, sizeof(Link), 8, sizeof(Link), false, 0);
    Link *node = r.pointer;
    assert(node);
    hirsel_core_counted_init(node, atomic);
    node->edges[0] = a;
    node->edges[1] = b;
    node->atomic = atomic;
    return node;
}

static bool last(Link *node) {
    return node->atomic ? hirsel_core_arc_decrement_for_replay(node) : --node->refs == 0;
}

static bool descend_links(Context *ctx, void *data, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx;
    Link *node = data;
    while (*cursor < 2) {
        Link *child = node->edges[(*cursor)++];
        if (child && last(child)) {
            hirsel_core_release_buffer_enqueue(work, child, sizeof(Link), child, descend_links, 0);
            return false;
        }
    }
    return true;
}

static void release_diamond(Context *ctx, bool atomic) {
    const HirselCoreFixedDescriptor desc = {descend_links, sizeof(Link), 0};
    Link *middle = link_new(ctx, atomic, link_new(ctx, atomic, NULL, NULL), NULL);
    hirsel_core_share(middle, atomic);
    hirsel_core_share(middle, atomic);
    Link *left = link_new(ctx, atomic, middle, NULL);
    Link *right = link_new(ctx, atomic, middle, NULL);
    Link *root = link_new(ctx, atomic, left, right);
    hirsel_core_share(root, atomic);
    assert(!last(root) && last(root));
    assert(!hirsel_core_release(ctx, root, &desc, 0));
    assert(hirsel_core_try_unwrap(middle, atomic) && last(middle));
    assert(!hirsel_core_release(ctx, middle, &desc, 0));
}

typedef struct DrainProbe {
    uint64_t id;
    uint64_t expected_site;
    bool should_fail;
    struct DrainProbe *child;
    struct DrainProbe *reenter;
} DrainProbe;

static uint64_t drain_freed_order[8];
static size_t drain_freed_count;

static bool probe_clean(Context *ctx, void *data, uint64_t *cursor, HirselCoreWorklist *work) {
    DrainProbe *node = data;
    assert(*(const uint64_t *)((const char *)work + 32) == node->expected_site);
    if (*cursor == 0) {
        *cursor = 1;
        if (node->reenter) {
            bool inner_failed = hirsel_core_release_buffer(
                ctx, node->reenter, sizeof(DrainProbe), node->reenter, probe_clean,
                node->reenter->expected_site);
            if (inner_failed) *((uint8_t *)work + 40) = 1;
        }
        if (node->child) {
            hirsel_core_release_buffer_enqueue(work, node->child, sizeof(DrainProbe), node->child,
                                               probe_clean, 0);
            return false;
        }
    }
    if (node->should_fail) *((uint8_t *)work + 40) = 1;
    assert(drain_freed_count < 8);
    drain_freed_order[drain_freed_count++] = node->id;
    return true;
}

static DrainProbe *probe_new(Context *ctx, uint64_t id, uint64_t site, bool fail,
                             DrainProbe *child, DrainProbe *reenter) {
    Allocation a = hirsel_core_alloc(ctx, NULL, sizeof(DrainProbe), 8, sizeof(DrainProbe), false, 0);
    assert(a.pointer);
    DrainProbe *node = a.pointer;
    node->id = id;
    node->expected_site = site;
    node->should_fail = fail;
    node->child = child;
    node->reenter = reenter;
    return node;
}

static void verify_drain_reentrant_and_failure(void) {
    Context *ctx = hirsel_core_context_new(1UL << 20);
    hirsel_core_task_bind(ctx);

    drain_freed_count = 0;
    DrainProbe *leaf = probe_new(ctx, 1, 0x1234, true, NULL, NULL);
    assert(hirsel_core_release_buffer(ctx, leaf, sizeof(DrainProbe), leaf, probe_clean, 0x1234));
    assert(drain_freed_count == 1 && drain_freed_order[0] == 1);

    drain_freed_count = 0;
    DrainProbe *side_child = probe_new(ctx, 12, 0x2222, true, NULL, NULL);
    DrainProbe *side_root = probe_new(ctx, 11, 0x2222, false, side_child, NULL);
    DrainProbe *main_child = probe_new(ctx, 22, 0x1111, false, NULL, NULL);
    DrainProbe *main_root = probe_new(ctx, 21, 0x1111, false, main_child, side_root);
    assert(hirsel_core_release_buffer(ctx, main_root, sizeof(DrainProbe), main_root, probe_clean, 0x1111));
    assert(drain_freed_count == 4 && drain_freed_order[0] == 12 && drain_freed_order[1] == 11 &&
           drain_freed_order[2] == 22 && drain_freed_order[3] == 21);

    drain_freed_count = 0;
    DrainProbe *ok_side = probe_new(ctx, 31, 0x3333, false, NULL, NULL);
    DrainProbe *ok_main = probe_new(ctx, 41, 0x4444, false, NULL, ok_side);
    assert(!hirsel_core_release_buffer(ctx, ok_main, sizeof(DrainProbe), ok_main, probe_clean, 0x4444));
    assert(drain_freed_count == 2 && drain_freed_order[0] == 31 && drain_freed_order[1] == 41);

    Allocation check = hirsel_core_frame_admit(ctx, 1UL << 20, false);
    assert(check.pointer);
    hirsel_core_frame_refund(ctx, 1UL << 20);
    hirsel_core_context_free(ctx);
}

enum { RESERVE = 4 << 20, DEPTH = 31, REPORT_BYTES = 32 + 256 };

static void measured_sequence(Context *ctx) {
    Allocation a = hirsel_core_alloc(ctx, NULL, RESERVE, 4096, RESERVE, false, 0);
    assert(a.pointer);
    for (size_t i = 0; i < RESERVE; i += 4096) ((volatile char *)a.pointer)[i] = 1;
    hirsel_core_free(a.pointer, RESERVE);
    assert(hirsel_core_frame_admit(ctx, RESERVE, false).pointer);
    a = hirsel_core_alloc(ctx, NULL, 16, 8, 1, false, 0);
    assert(!a.pointer && a.capacity.requested == 1 && a.capacity.available == 0);
    hirsel_core_frame_refund(ctx, RESERVE);
    HirselCoreRegion *r = hirsel_core_region_open(ctx);
    assert(hirsel_core_region_alloc(ctx, r, 24, 8, 24, false).pointer);
    hirsel_core_region_close(r);
    void *head = NULL;
    for (size_t i = 0; i < DEPTH; ++i) {
        a = hirsel_core_alloc(ctx, NULL, 16, 8, 16, false, 0);
        assert(a.pointer);
        *(void **)a.pointer = head;
        head = a.pointer;
    }
    assert(!hirsel_core_release_buffer(ctx, head, 16, head, descend, 0));
    release_diamond(ctx, false);
    release_diamond(ctx, true);
}

static void verify_alloc_observer(bool memory) {
    FILE *tmp = tmpfile();
    assert(tmp);
    int fd = fileno(tmp);
    uint64_t seed = 0x123456789abcdef0ULL;
    assert(write(fd, &seed, 8) == 8);
    pid_t pid = fork();
    assert(pid >= 0);
    if (pid == 0) {
        assert(dup2(fd, 198) == 198);
        assert(fcntl(198, F_SETFD, 0) == 0);
        assert(setenv("HIRSEL_PROF_ALLOC_FD", "198", 1) == 0);
        Context *ctx = hirsel_core_context_new(4UL << 20);
        hirsel_core_task_bind(ctx);
        measured_sequence(ctx);
        Allocation small = hirsel_core_alloc(ctx, NULL, 96, 32, 96, false, 0);
        Allocation large = hirsel_core_alloc(ctx, NULL, 300000, 16, 300000, false, 0);
        assert(small.pointer && large.pointer);
        hirsel_core_free(small.pointer, 96);
        hirsel_core_free(large.pointer, 300000);
        HirselCoreOsConfig input = {.root_limit = 1UL << 20};
        assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, exercise));
        hirsel_core_context_free(ctx);
        _exit(0);
    }
    int status = 0;
    assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    off_t total = lseek(fd, 0, SEEK_END);
#ifdef NO_EMITTERS
    (void)memory;
    assert(total == 8);
    fclose(tmp);
#else
    assert(total > 8 && (total - 8) % 40 == 0);
    size_t count = (size_t)((total - 8) / 40);
    assert(count >= 4);
    assert(lseek(fd, 8, SEEK_SET) == 8);
    uint64_t *live = calloc(count, sizeof(uint64_t));
    assert(live);
    size_t live_n = 0;
    uint64_t prev_ts = 0;
    uint64_t frames[DEPTH], live_size = 0, peak = 0, pushes = 0, pops = 0, suspended = 0;
    uint64_t *sizes = calloc(count, sizeof(uint64_t));
    assert(sizes);
    uint64_t roots = 0, since_root = 0, frame_allocs = 0;
    int observed = 0, reserved = 0, touched = 0, refused = 0, slack = 0, charged = 0, checked = 0;
    int saw_arena = 0, saw_heap = 0, saw_free = 0, saw_stack = 0;
    for (size_t i = 0; i < count; ++i) {
        uint64_t rec[5];
        assert(read(fd, rec, sizeof(rec)) == (ssize_t)sizeof(rec));
        uint64_t ts = rec[0], addr = rec[1], size = rec[2], cls = rec[3], pc = rec[4];
        assert(ts >= prev_ts);
        prev_ts = ts;
        if (cls >= 258 && cls <= 271) {
            if (cls == 258) {
                assert(pc == 2);
                observed++;
            } else if (cls == 259 && observed == 1 && size == RESERVE) {
                assert(pc == RESERVE);
                ++charged;
            } else if (cls == 260 && observed == 1) {
                if (size == 4096 && pc == 24) ++slack;
                if (size == 0 && pc == 4072) ++slack;
            } else if (cls == 261 && observed == 1) {
                assert(charged == 2 && size == 1 && pc == 0);
                ++refused;
            } else if (cls == 265 && observed == 1 && live_size == RESERVE + REPORT_BYTES) {
                if (!reserved) { assert(size == REPORT_BYTES); ++reserved; }
                else { assert(size == RESERVE + REPORT_BYTES); ++touched; }
            } else if (cls == 262 || cls == 264 || cls == 263) {
                assert(size == 48 && pushes >= pops);
                if (cls == 263) {
                    assert(pushes > pops && frames[pushes - pops - 1] == addr);
                    ++pops;
                    if (pops == pushes) {
                        const uint64_t expected[] = {DEPTH, 3, 2, 3, 2};
                        assert(roots < 5 && pushes - since_root == expected[roots]);
                        since_root = pushes;
                        ++roots;
                    }
                } else {
                    assert(pushes - pops < DEPTH);
                    assert(pc == (pushes == pops ? 0 : frames[pushes - pops - 1]));
                    assert((cls == 264) == (pc != 0));
                    suspended += cls == 264;
                    frames[pushes - pops] = addr;
                    ++pushes;
                    if (pushes - pops > peak) peak = pushes - pops;
                }
            } else if (cls == 266) {
                assert(addr == (uint64_t)saw_free + live_n && size == (uint64_t)saw_free && pc == 0);
            } else if (cls == 267) {
                assert(addr == pushes && size == pops && pops == pushes && pc == peak * 48);
                ++checked;
            } else if (cls == 268) {
                assert(size == suspended);
            }
            continue;
        }
        assert(addr != 0);
        if (cls == 257) {
            assert(size != 0);
            saw_stack++;
        } else if (cls == 256) {
            assert(size == 0 && pc == 0);
            size_t found = live_n;
            for (size_t j = 0; j < live_n; ++j) {
                if (live[j] == addr) { found = j; break; }
            }
            assert(found < live_n);
            live_size -= sizes[found];
            live[found] = live[--live_n];
            sizes[found] = sizes[live_n];
            saw_free++;
        } else {
            cls &= 511;
            assert(pc != 0 && (cls == 1 || cls == 255));
            sizes[live_n] = size;
            live_size += size;
            for (size_t j = 0; j < live_n; ++j) assert(live[j] != addr);
            live[live_n++] = addr;
            if (cls == 1 && size == 48 && !saw_arena) frame_allocs++;
            if (cls == 1 && size == 96) saw_arena++;
            if (cls == 255 && size == 300000) saw_heap++;
        }
    }
    assert(saw_arena >= 1 && saw_heap >= 1 && saw_free >= 2 + BLOCKS);
    assert(frame_allocs == (memory ? DEPTH + 10 : DEPTH + 5));
    assert(observed == (memory ? 4 : 0));
    if (memory) {
        assert(reserved == 1 && touched == 1 && refused == 1 && slack == 2);
        assert(roots == 5 && peak == DEPTH && pushes == DEPTH + 10);
        assert(suspended == pushes - roots && checked == 4);
    }
    free(sizes);
    (void)saw_stack;
    free(live);
    fclose(tmp);
#endif
}

struct RemoteFreeJob {
    void *ptr;
    uint64_t charge;
};

static void *free_one_remote(void *arg) {
    struct RemoteFreeJob *job = arg;
    hirsel_core_free(job->ptr, job->charge);
    return NULL;
}

// The largest block kept for reuse after its first free. The system places any larger one anew.
#ifdef NO_EMITTERS
enum { LARGEST_KEPT = 224 };
#else
enum { LARGEST_KEPT = 131072 };
#endif

static bool observed = true;

// Only a run without a watcher takes and returns slots by the short path. The archive's
// bare kernel has no short path, so its hirsel_core_free_small always misses.
#ifdef NO_EMITTERS
enum { SHORT_PATH = 0 };
#else
enum { SHORT_PATH = 1 };
#endif

// A context made here carries an observer, which keeps its blocks off the short path. The
// runtime attaches none to an ordinary run, so the run's pass takes it off.
static Context *block_context(uint64_t limit) {
    Context *ctx = hirsel_core_context_new(limit);
#ifndef NO_EMITTERS
    enum { OBSERVER = 152 };
    if (!observed) *(uint64_t *)((char *)ctx + OBSERVER) = 0;
#endif
    return ctx;
}

// A block with the mark that a random tape sets on its cell: freeing it wipes it.
static Allocation alloc_wiped(Context *ctx, size_t n) {
    Allocation a = hirsel_core_alloc(ctx, NULL, n, 8, n, false, 0);
    assert(a.pointer);
    ((uint64_t *)a.pointer)[-3] |= UINT64_C(1) << 63;
    return a;
}

static void verify_slab_classes(void) {
    Context *ctx = block_context(32UL << 20);
    hirsel_core_task_bind(ctx);

    // The 96-byte class opens once the ordinary slab's 63 slots are taken.
    enum { HELD = 72, SMALL = 96 };
    unsigned char *held[HELD];
    for (size_t i = 0; i < HELD; ++i) {
        Allocation a = hirsel_core_alloc(ctx, NULL, SMALL, 32, SMALL, false, 0);
        assert(a.pointer);
        held[i] = a.pointer;
        memset(held[i], (int)i + 1, SMALL);
    }

    // Slab classes on both sides of a transfer-size boundary.
    const size_t slab_sizes[] = {96, 224, 574, 1024, 2240, 2241, 4096};
    for (size_t s = 0; s < sizeof(slab_sizes) / sizeof(slab_sizes[0]); ++s) {
        size_t n = slab_sizes[s];
        Allocation a = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(a.pointer && !((uintptr_t)a.pointer & 31));
        memset(a.pointer, 0xa5, n);
        void *first = a.pointer;
        hirsel_core_free(first, n);

        Allocation b = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(b.pointer && (n > LARGEST_KEPT || b.pointer == first));
        for (size_t k = 0; k < n; ++k) assert(((unsigned char *)b.pointer)[k] == 0);
        memset(b.pointer, 0x3c, n);

        // Remote free returns slot to slab inbox and drains on next alloc.
        struct RemoteFreeJob job = {b.pointer, n};
        pthread_t th;
        assert(!pthread_create(&th, NULL, free_one_remote, &job));
        assert(!pthread_join(th, NULL));
        hirsel_core_refunds_drain(ctx);

        Allocation c = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(c.pointer && (n > LARGEST_KEPT || c.pointer == first));
        for (size_t k = 0; k < n; ++k) assert(((unsigned char *)c.pointer)[k] == 0);
        hirsel_core_free(c.pointer, n);

        // Wipe-on-free on slab class.
        Allocation sec = alloc_wiped(ctx, n);
        assert(sec.pointer && !((uintptr_t)sec.pointer & 31));
        memset(sec.pointer, 0x77, n);
        hirsel_core_free(sec.pointer, n);
    }
    // Blocks too large for a slab, freed among headers and without a charge like them. Taken
    // for a slab's slot, one would come back as the next header.
    for (size_t n = 4097; n <= 300000; n *= 8) {
        uint64_t *header[3], *large[3];
        for (size_t i = 0; i < 3; ++i) {
            header[i] = hirsel_core_alloc(ctx, NULL, 32, 8, 0, false, 0).pointer;
            large[i] = hirsel_core_alloc(ctx, NULL, n, 16, 0, false, 0).pointer;
            assert(header[i] && large[i]);
            memset(header[i], 0x11, 32);
            memset(large[i], 0x22, n);
        }
        for (size_t i = 0; i < 3; ++i) {
            hirsel_core_free(header[i], 0);
            hirsel_core_free(large[i], 0);
        }
        for (size_t i = 0; i < 3; ++i) {
            uint64_t *again = hirsel_core_alloc(ctx, NULL, 32, 8, 0, false, 0).pointer;
            assert(again == header[2 - i]);
            assert(!again[0] && !again[1] && !again[2] && !again[3]);
            header[2 - i] = again;
        }
        for (size_t i = 0; i < 3; ++i) hirsel_core_free(header[i], 0);
    }
    for (size_t i = 0; i < HELD; ++i) {
        for (size_t k = 0; k < SMALL; ++k) assert(held[i][k] == i + 1);
        hirsel_core_free(held[i], SMALL);
    }

    // Verify full charge refund (exact 32 MiB limit intact).
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, 32UL << 20, false).pointer);
    hirsel_core_frame_refund(ctx, 32UL << 20);
    hirsel_core_context_free(ctx);

    // Slabs that close with every slot returned leave with their context.
#ifdef __x86_64__
    assert(block_gone(held[0]));
    assert(block_gone(held[HELD - 1]));
#endif
}

// A new block reads as zero whatever its pages held before: a first or returned slot, a slot
// in a slab another round retired, and a kept or fresh mapping.
static void verify_new_blocks_are_zero(void) {
    static const struct { size_t n, align, count; } shapes[] = {
        {1, 8, 200}, {32, 8, 200}, {96, 16, 200}, {224, 16, 200}, {225, 8, 100}, {512, 8, 100},
        {1000, 16, 60}, {4096, 8, 20}, {48, 64, 6}, {5000, 8, 6}, {60000, 16, 6},
        {300000, 8, 6}, {3000000, 16, 3},
    };
    Context *ctx = block_context(64UL << 20);
    hirsel_core_task_bind(ctx);
    for (int round = 0; round < 3; ++round) {
        for (size_t s = 0; s < sizeof(shapes) / sizeof(shapes[0]); ++s) {
            unsigned char *held[200];
            size_t n = shapes[s].n;
            for (size_t i = 0; i < shapes[s].count; ++i) {
                held[i] = hirsel_core_alloc(ctx, NULL, n, shapes[s].align, n, false, 0).pointer;
                assert(held[i]);
                for (size_t k = 0; k < n; ++k) assert(!held[i][k]);
                memset(held[i], 0xa5, n);
            }
            for (size_t i = 0; i < shapes[s].count; ++i) hirsel_core_free(held[i], n);
        }
    }
    hirsel_core_context_free(ctx);
}

#ifndef NO_EMITTERS
static void verify_slot_charges(Context *ctx, size_t n, unsigned char **blocks, size_t count) {
    const size_t charge = n + 3;
    assert(hirsel_core_limit_enter(ctx, charge * count).pointer);
    for (size_t i = 0; i < count; ++i) {
        blocks[i] = hirsel_core_alloc_dirty(ctx, NULL, n, 32, charge, false, 0).pointer;
        assert(blocks[i] && !((uintptr_t)blocks[i] & 31));
        memset(blocks[i], (int)i + 1, n);
    }
    Allocation refused = hirsel_core_alloc_dirty(ctx, NULL, n, 32, 1, false, 0);
    assert(!refused.pointer && refused.capacity.requested == 1 && !refused.capacity.available);
    for (size_t i = 0; i < count; i += 2) {
        for (size_t k = 0; k < n; ++k) assert(blocks[i][k] == i + 1);
        release_charge(ctx, blocks[i], charge);
    }
    assert_room(ctx, charge * (count / 2));
    for (size_t i = 0; i < count; i += 2) {
        blocks[i] = hirsel_core_alloc(ctx, NULL, n, 32, charge, false, 0).pointer;
        assert(blocks[i]);
        for (size_t k = 0; k < n; ++k) assert(!blocks[i][k]);
        memset(blocks[i], (int)i + 1, n);
    }
    assert_room(ctx, 0);
    hirsel_core_limit_exit(ctx);
    for (size_t i = 0; i < count; ++i) {
        for (size_t k = 0; k < n; ++k) assert(blocks[i][k] == i + 1);
        release_charge(ctx, blocks[i], charge);
    }
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, 1UL << 20);
}

// Test both ends of each 32-byte interval, crossing slabs and recycling dirty slots.
static void verify_class_edges(void) {
    for (size_t n = 0; n <= 224; n += n % 32 ? 31 : 1) {
        unsigned char *blocks[96];
        Context *ctx = block_context(1UL << 20);
        hirsel_core_task_bind(ctx);
        verify_slot_charges(ctx, n, blocks, sizeof(blocks) / sizeof(blocks[0]));
        hirsel_core_context_free(ctx);
    }
    static const struct { size_t last, stride; } classes[] = {
        {256, 288}, {320, 352}, {384, 416}, {448, 480}, {512, 544},
        {544, 608}, {608, 672}, {672, 736}, {736, 800}, {800, 864}, {928, 992}, {1088, 1152},
        {1280, 1344}, {1536, 1600}, {1728, 1792}, {1952, 2016}, {2240, 2304},
        {2624, 2688}, {3136, 3200}, {3968, 4032}, {4096, 4160},
    };
    enum { MOST = 2 * (16128 / 288) };
    size_t e = 0;
    for (size_t n = 225; n <= 4096; n += n % 32 ? 31 : 1) {
        if (n > classes[e].last) ++e;
        assert(e < sizeof(classes) / sizeof(classes[0]) && n <= classes[e].last);
        size_t slots = 16128 / classes[e].stride, count = 2 * slots;
        unsigned char *blocks[MOST];
        Context *ctx = block_context(1UL << 20);
        hirsel_core_task_bind(ctx);
        for (size_t i = 0; i < count; ++i) {
            blocks[i] = hirsel_core_alloc(ctx, NULL, n, 8, n, false, 0).pointer;
            assert(blocks[i]);
            unsigned char *first = blocks[i - i % slots];
            assert(((uintptr_t)first & 4095) == 256 + (n <= 512 ? 32 : 64));
            assert(blocks[i] == first + i % slots * classes[e].stride);
            for (size_t k = 0; k < n; ++k) assert(!blocks[i][k]);
            memset(blocks[i], (int)i + 1, n);
        }
        for (size_t i = 0; i < count; i += 2) {
            for (size_t k = 0; k < n; ++k) assert(blocks[i][k] == i + 1);
            hirsel_core_free(blocks[i], n);
        }
        for (size_t i = 0; i < count; i += 2) {
            blocks[i] = hirsel_core_alloc(ctx, NULL, n, 8, n, false, 0).pointer;
            assert(blocks[i]);
            for (size_t k = 0; k < n; ++k) assert(!blocks[i][k]);
            memset(blocks[i], (int)i + 1, n);
        }
        for (size_t i = 0; i < count; ++i) {
            for (size_t k = 0; k < n; ++k) assert(blocks[i][k] == i + 1);
            hirsel_core_free(blocks[i], n);
        }

        verify_slot_charges(ctx, n, blocks, count);

        // Freeing a marked block wipes it to its last byte. The slab stays mapped.
        unsigned char *secret = alloc_wiped(ctx, n).pointer;
        assert(secret);
        memset(secret, 0x77, n);
        hirsel_core_free(secret, n);
        for (size_t k = 0; k < n; ++k) assert(!((volatile unsigned char *)secret)[k]);
        hirsel_core_context_free(ctx);
    }
}
#endif

// A list's header: 32 bytes without a charge. No other payload here has this size.
enum { HEADER = 32 };

static size_t charge_of(size_t n) { return n == HEADER ? 0 : n; }

// Exercise short, tiny, ordinary, wide and transferable blocks.
#ifdef NO_EMITTERS
static const size_t slab_payloads[] = {224};
enum { CLASSES = 1, SLAB = 65536, MOST_SLOTS = SLAB / 256, FREERS = 2 };
#else
static const size_t slab_payloads[] = {HEADER, 64, 224, 256, 512, 1024, 2240, 4096};
enum { CLASSES = 8, SLAB = 16384, MOST_SLOTS = SLAB / 64, FREERS = 2 };
#endif

static uintptr_t page_of(const uint64_t *p) { return (uintptr_t)p & ~(uintptr_t)4095; }

static uint64_t *stamped(Context *ctx, size_t n, uint64_t stamp) {
    uint64_t *p = hirsel_core_alloc(ctx, NULL, n, 8, charge_of(n), false, 0).pointer;
    assert(p);
    for (size_t k = 0; k < n / 8; ++k) assert(!p[k]);
    p[0] = p[n / 8 - 1] = stamp;
    return p;
}

static void free_stamped(uint64_t *p, size_t n, uint64_t stamp) {
    assert(p[0] == stamp && p[n / 8 - 1] == stamp);
    hirsel_core_free(p, charge_of(n));
}

// Releases a block as a compiled program does on the unit that owns it.
static void drop_stamped(Context *ctx, uint64_t *p, size_t n, uint64_t stamp) {
    assert(p[0] == stamp && p[n / 8 - 1] == stamp);
    if (!hirsel_core_free_small(ctx, p, charge_of(n))) hirsel_core_free_miss(ctx, p, charge_of(n));
}

struct Batch {
    uint64_t **blocks;
    size_t from, to, step, n;
    pthread_barrier_t *start;
};

static void *free_batch(void *arg) {
    struct Batch *b = arg;
    if (b->start) pthread_barrier_wait(b->start);
    for (size_t i = b->from; i < b->to; i += b->step) free_stamped(b->blocks[i], b->n, i);
    return NULL;
}

// Only a run installs per-thread reports. Before that, root teardown
// shares one report and only unbound workers may race the owner.
static void *bound_free_batch(void *arg) {
    Context *ctx = hirsel_core_context_new(65536);
    assert(ctx);
    hirsel_core_task_bind(ctx);
    free_batch(arg);
    hirsel_core_context_free(ctx);
    return NULL;
}

static int by_address(const void *a, const void *b) {
    uintptr_t x = *(const uintptr_t *)a, y = *(const uintptr_t *)b;
    return (x > y) - (x < y);
}

// The fewest slabs that could hold these blocks.
static size_t slabs_holding(uint64_t **blocks, size_t count) {
    static uintptr_t at[8 * MOST_SLOTS];
    assert(count && count <= sizeof(at) / sizeof(at[0]));
    for (size_t i = 0; i < count; ++i) at[i] = (uintptr_t)blocks[i];
    qsort(at, count, sizeof(at[0]), by_address);
    size_t slabs = 1;
    uintptr_t first = at[0];
    for (size_t i = 1; i < count; ++i)
        if (at[i] - first >= SLAB) { first = at[i]; ++slabs; }
    return slabs;
}

static void mark_blocks(uint64_t **blocks, size_t from, size_t to) {
#ifdef __x86_64__
    for (size_t i = from; i < to; ++i)
        if (i == from || page_of(blocks[i]) != page_of(blocks[i - 1])) mark_block(blocks[i]);
#else
    (void)blocks; (void)from; (void)to;
#endif
}

// A full slab whose returned slots reach an eighth hands them out before another slab is
// mapped, whichever thread returned them. One with every slot back leaves its class.
// The owner returns the last `own` of the slots and another thread those before them.
// Returns the slots of the class's slabs.
static size_t verify_full_slab(size_t n, size_t returned, size_t own) {
    static uint64_t *blocks[5 * MOST_SLOTS];
    Context *ctx = block_context(8UL << 20);
    hirsel_core_task_bind(ctx);
    // Fresh slots of one slab are evenly spaced. A new slab breaks the run.
    size_t starts[3], made = 0, run = 0;
    for (size_t i = 0; i < 3; ++made) {
        blocks[made] = stamped(ctx, n, made);
        if (made - run > 1 && blocks[made] - blocks[made - 1] != blocks[run + 1] - blocks[run])
            starts[i++] = run = made;
    }
    mark_blocks(blocks, 0, made);
    size_t slots = starts[1] - starts[0];
    uint64_t *low = blocks[starts[0]], *high = blocks[starts[1] - 1], *last = blocks[starts[2]];
    struct Batch batch = {blocks, starts[0], starts[0] + returned - own, 1, n, NULL};
    if (own < returned) {
        pthread_t thread;
        assert(!pthread_create(&thread, NULL, free_batch, &batch));
        assert(!pthread_join(thread, NULL));
    }
    for (size_t i = batch.to; i < batch.to + own; ++i) drop_stamped(ctx, blocks[i], n, i);
    // The owner may keep eight of the blocks it frees for itself before its slab sees one.
    size_t kept = SHORT_PATH && !observed && n <= 512 ? (own < 8 ? own : 8) : 0;
    if (returned == slots && (!own || CLASSES == 1)) {
#ifdef __x86_64__
        assert(!block_held(low));
#endif
    } else if (returned == slots) {
        size_t other = n == 512 ? 1024 : 512;
        uint64_t *p = stamped(ctx, other, 0);
        assert(page_of(p) == page_of(low));
        free_stamped(p, other, 0);
    } else {
        size_t end = starts[2] + slots + returned;
        for (; made < end; ++made) {
            blocks[made] = stamped(ctx, n, made);
            if ((returned - kept) * 8 >= slots)
                assert((blocks[made] >= low && blocks[made] <= high)
                       || (blocks[made] >= last && blocks[made] - last <= high - low));
        }
    }
    for (size_t i = 0; i < made; ++i)
        if (i < starts[0] || i >= starts[0] + returned) free_stamped(blocks[i], n, i);
    hirsel_core_context_free(ctx);
#ifdef __x86_64__
    for (size_t i = 0; i < 3; ++i) assert(!block_held(blocks[starts[i]]));
#endif
    return slots;
}

// Each round allocates a burst and keeps a few blocks of it, replacing the oldest kept.
// The slabs in use stay within the most blocks ever live at once, at seven eighths full.
static void verify_slabs_follow_live_blocks(size_t n, size_t slots, bool remote) {
    enum { ROUNDS = 160, PER_ROUND = 4 };
    static uint64_t *kept[8 * MOST_SLOTS], *bursts[2][4 * MOST_SLOTS];
    size_t keep = 8 * slots, burst = PER_ROUND * slots;
    Context *ctx = block_context(64UL << 20);
    hirsel_core_task_bind(ctx);
    for (size_t i = 0; i < keep; ++i) kept[i] = stamped(ctx, n, i);
    pthread_t threads[FREERS];
    struct Batch batches[FREERS];
    for (size_t round = 0; round < ROUNDS; ++round) {
        uint64_t **now = bursts[round & 1];
        for (size_t i = 0; i < burst; ++i) now[i] = stamped(ctx, n, i);
        for (size_t i = 0; remote && round && i < FREERS; ++i) assert(!pthread_join(threads[i], NULL));
        for (size_t i = 0; i < PER_ROUND; ++i) {
            size_t at = (round * PER_ROUND + i) % keep;
            uint64_t *old = kept[at];
            kept[at] = now[i * slots];
            now[i * slots] = old;
            uint64_t stamp = old[0];
            assert(stamp == at);
            old[0] = old[n / 8 - 1] = i * slots;
            kept[at][0] = kept[at][n / 8 - 1] = at;
        }
        for (size_t i = 0; i < FREERS; ++i) {
            batches[i] = (struct Batch){now, i, burst, FREERS, n, NULL};
            for (size_t k = i; !remote && k < burst; k += FREERS) drop_stamped(ctx, now[k], n, k);
            if (!remote) continue;
            assert(!pthread_create(&threads[i], NULL, free_batch, &batches[i]));
        }
    }
    for (size_t i = 0; remote && i < FREERS; ++i) assert(!pthread_join(threads[i], NULL));
    // One slab is active, another opened before the smallest class, and each freeing thread
    // may be about to hand one back.
    size_t live = keep + burst * (remote ? 2 : 1);
    assert(slabs_holding(kept, keep) <= live / (slots - slots / 8) + 3 + (remote ? FREERS : 0));
    for (size_t i = 0; i < keep; ++i) free_stamped(kept[i], n, i);
    hirsel_core_context_free(ctx);
}

// Two threads free into a context's slabs while its owner allocates and then closes it. The
// next context, often at the same address, frees what outlived it.
static void verify_close_during_returns(const size_t *slots) {
    enum { ROUNDS = 40 * CLASSES, SPARED = 2 };
    static uint64_t *blocks[6 * MOST_SLOTS];
    uint64_t *spared[SPARED] = {NULL, NULL};
    size_t n = 0;
    size_t rounds = SHORT_PATH && !observed ? 2 * ROUNDS : ROUNDS;
    for (size_t round = 0; round <= rounds; ++round) {
        uint64_t *before[SPARED] = {spared[0], spared[1]};
        Context *ctx = block_context(16UL << 20);
        hirsel_core_task_bind(ctx);
        for (size_t i = 0; round && i < SPARED; ++i) free_stamped(spared[i], n, spared[i][0]);
        n = slab_payloads[round % CLASSES];
        size_t count = 5 * slots[round % CLASSES], more = slots[round % CLASSES];
        for (size_t i = 0; i < count; ++i) blocks[i] = stamped(ctx, n, i);
        mark_blocks(blocks, 0, count);
        pthread_barrier_t start;
        assert(!pthread_barrier_init(&start, NULL, FREERS + 1));
        pthread_t threads[FREERS];
        struct Batch batches[FREERS];
        for (size_t i = 0; i < FREERS; ++i) {
            batches[i] = (struct Batch){blocks, 1 + i, count, FREERS, n, &start};
            void *(*drop)(void *) = round >= ROUNDS && rounds > ROUNDS && i % 2 ? bound_free_batch : free_batch;
            assert(!pthread_create(&threads[i], NULL, drop, &batches[i]));
        }
        pthread_barrier_wait(&start);
        for (size_t i = count; i < count + more; ++i) blocks[i] = stamped(ctx, n, i);
        mark_blocks(blocks, count, count + more);
        for (size_t i = count; i < count + more - 1; ++i) drop_stamped(ctx, blocks[i], n, i);
        hirsel_core_context_free(ctx);
        for (size_t i = 0; i < FREERS; ++i) assert(!pthread_join(threads[i], NULL));
        assert(!pthread_barrier_destroy(&start));
        spared[0] = blocks[0];
        spared[1] = blocks[count + more - 1];
#ifdef __x86_64__
        assert(block_held(spared[0]) && block_held(spared[1]));
        void *taken = NULL;
        uintptr_t checked = 0;
        for (size_t i = 0; i < count + more + SPARED; ++i) {
            uint64_t *p = i < SPARED ? before[i] : blocks[i - SPARED];
            bool beside = false;
            for (size_t k = 0; k < SPARED; ++k)
                beside |= (uintptr_t)p - (uintptr_t)spared[k] + SLAB < 2 * SLAB;
            if (!p || beside || page_of(p) == checked) continue;
            checked = page_of(p);
            // Put a stranger's page where the first slab was, as a sanitizer may.
            if (!taken) {
                taken = mmap((void *)page_of(p), 4096, PROT_READ | PROT_WRITE,
                             MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
                assert(taken != MAP_FAILED ? taken == (void *)page_of(p) : errno == EEXIST);
            }
            assert(!block_held(p));
        }
        if (taken && taken != MAP_FAILED) assert(!munmap(taken, 4096));
#else
        (void)before;
#endif
    }
    for (size_t i = 0; i < SPARED; ++i) free_stamped(spared[i], n, spared[i][0]);
}

// Stress concurrent remote returns + owner refund drains + active/full slab
// replacement + close_ring visit_slab handshakes so ordering regressions in
// return_slot, visit_slab/close_ring, or hirsel_core_refunds_drain lose a
// refund, UAF a retired slab, or deadlock. Half the blocks belong to an outer limit and half
// to an inner one, and both close while the remote threads return them.
static void verify_concurrent_refund_and_slab_stress(const size_t *slots) {
    enum { ROUNDS = 16, STRESS_FREERS = 4 };
    static uint64_t *stress_blocks[4 * MOST_SLOTS];
    static uint64_t *owner_blocks[2 * MOST_SLOTS];
    size_t rounds = SHORT_PATH && !observed ? 2 * ROUNDS : ROUNDS;
    for (size_t round = 0; round < rounds; ++round) {
        size_t n = slab_payloads[round % CLASSES];
        size_t charge = charge_of(n);
        if (!charge) {
            n = 64;
            charge = 64;
        }
        size_t per_slab = slots[round % CLASSES];
        size_t count = 3 * per_slab;
        if (count > 4 * MOST_SLOTS) count = 4 * MOST_SLOTS;
        size_t extra = 2 * per_slab;
        if (extra > 2 * MOST_SLOTS) extra = 2 * MOST_SLOTS;
        uint64_t room = (uint64_t)(count + extra) * charge + 4096;
        Context *ctx = block_context(room);
        hirsel_core_task_bind(ctx);
        assert(hirsel_core_limit_enter(ctx, room).pointer);
        for (size_t i = 0; i < count; ++i) {
            if (i == count / 2) assert(hirsel_core_limit_enter(ctx, room - i * charge).pointer);
            stress_blocks[i] = stamped(ctx, n, i);
        }
        pthread_barrier_t start;
        assert(!pthread_barrier_init(&start, NULL, STRESS_FREERS + 1));
        pthread_t threads[STRESS_FREERS];
        struct Batch batches[STRESS_FREERS];
        for (size_t i = 0; i < STRESS_FREERS; ++i) {
            batches[i] = (struct Batch){stress_blocks, i, count, STRESS_FREERS, n, &start};
            void *(*drop)(void *) = round >= ROUNDS && rounds > ROUNDS && i % 2 ? bound_free_batch : free_batch;
            assert(!pthread_create(&threads[i], NULL, drop, &batches[i]));
        }
        pthread_barrier_wait(&start);
        // Allocate across multiple slabs (forcing replace_slab/reopen_slab) and
        // repeatedly drain refunds while 4 remote threads race in return_slot,
        // visit_slab, and refund_flag publication.
        for (size_t k = 0; k < extra; ++k) {
            uint64_t frame = 1 + (k * 73 + round) % 4096;
            if (k == extra / 16 || k == extra / 8) hirsel_core_limit_exit(ctx);
            assert(hirsel_core_frame_admit(ctx, frame, false).pointer);
            hirsel_core_refunds_drain(ctx);
            owner_blocks[k] = stamped(ctx, n, count + k);
            hirsel_core_frame_refund(ctx, frame);
        }
        for (size_t k = 0; k < extra; ++k) {
            hirsel_core_refunds_drain(ctx);
            drop_stamped(ctx, owner_blocks[k], n, count + k);
        }
        for (size_t i = 0; i < STRESS_FREERS; ++i) assert(!pthread_join(threads[i], NULL));
        assert(!pthread_barrier_destroy(&start));
        // A single final drain must observe every remote refund with zero lost updates.
        hirsel_core_refunds_drain(ctx);
        assert_room(ctx, room);
        hirsel_core_context_free(ctx);
    }
}

// Prove closed-slab owner-word sealing (`s + 40 = 2`) defeats unit-context ABA across
// both root-context reuse (`new_ctx == old_ctx`) and unbound (`tls == 0`) frees, including
// zero-charge blocks where `unit_root == s + 40` is the sole guard on the local free path.
static void verify_context_aba_reuse(const size_t *slots) {
    // Enough of a full slab outlives the unit that the slab still lent the unit's cache.
    enum { ROUNDS = 64, OUTLIVING = 10 };
    static uint64_t *aba_blocks[3 * MOST_SLOTS];
    size_t aba_hits = 0;
    for (size_t round = 0; round < ROUNDS; ++round) {
        size_t c = round % CLASSES;
        size_t n = slab_payloads[c];
        size_t charge = charge_of(n);
        size_t per_slab = slots[c];
        size_t full_idx = (n <= 96 && CLASSES > 1) ? 63 : 0;
        size_t count = (n <= 96 && CLASSES > 1 ? 63 + per_slab : 2 * per_slab) + 3;
        size_t full_end = full_idx + (per_slab < OUTLIVING ? per_slab : OUTLIVING);
        assert(count <= sizeof(aba_blocks) / sizeof(aba_blocks[0]));
        uint64_t room = 16UL << 20;
        Context *old_ctx = block_context(room);
        hirsel_core_task_bind(old_ctx);
        for (size_t i = 0; i < count; ++i)
            aba_blocks[i] = stamped(old_ctx, n, 0x10000ULL + round * 1024ULL + i);
        uint64_t *full_blk = aba_blocks[full_idx];
        uint64_t *unbound_blk = aba_blocks[count - 3];
        uint64_t *fast_blk = aba_blocks[count - 2];
        uint64_t *free_blk = aba_blocks[count - 1];
        uint64_t unbound_stamp = 0x10000ULL + round * 1024ULL + (count - 3);
        uint64_t fast_stamp = 0x10000ULL + round * 1024ULL + (count - 2);
        uint64_t free_stamp = 0x10000ULL + round * 1024ULL + (count - 1);
        for (size_t i = 0; i < count; ++i) {
            if ((i < full_idx || i >= full_end) && i < count - 3)
                free_stamped(aba_blocks[i], n, 0x10000ULL + round * 1024ULL + i);
        }
#ifndef NO_EMITTERS
        uint64_t zero_stamp = 0x90000ULL + round;
        uint64_t *zero_blk = stamped(old_ctx, HEADER, zero_stamp);
#endif
#ifdef __x86_64__
        mark_block(full_blk);
        mark_block(fast_blk);
#ifndef NO_EMITTERS
        mark_block(zero_blk);
#endif
#endif
        uintptr_t old_address = (uintptr_t)old_ctx;
#if defined(__x86_64__) && defined(NO_EMITTERS)
        // The embedded allocator lends the same backing block to the next root.
        if (embeds()) recycle.context = old_address;
#endif
        hirsel_core_context_free(old_ctx);

        // With TLS cleared to 0 after context_free, freeing a closed active-slab slot must
        // miss the local path (`0 != 2`) and return the pin without dereferencing ctx == 0.
        free_stamped(unbound_blk, n, unbound_stamp);

        Context *new_ctx = block_context(room);
        hirsel_core_task_bind(new_ctx);
#if defined(__x86_64__) && defined(NO_EMITTERS)
        if (embeds()) {
            assert(!recycle.context && !recycle.block);
            assert((uintptr_t)new_ctx == old_address);
        }
#endif
        if ((uintptr_t)new_ctx == old_address) ++aba_hits;

        // Warm up new_ctx so its own fast path is live before testing old_ctx's slabs.
        uint64_t *warm = stamped(new_ctx, SIZE, 0x7777ULL + round);
        bool fast = hirsel_core_free_small(new_ctx, warm, SIZE);
        if (SHORT_PATH && !observed) assert(fast);
        if (!fast) hirsel_core_free_miss(new_ctx, warm, SIZE);

        // Allocate fresh blocks from new_ctx while old_ctx's slabs are still pinned:
        // none may alias old_ctx's surviving blocks.
        uint64_t *fresh[8];
        for (size_t i = 0; i < 8; ++i) {
            fresh[i] = stamped(new_ctx, n, 0x50000ULL + i);
            assert(fresh[i] != full_blk && fresh[i] != fast_blk && fresh[i] != free_blk);
        }
        for (size_t i = 0; i < 8; ++i) free_stamped(fresh[i], n, 0x50000ULL + i);

        // Even when new_ctx == old_ctx, every block from old_ctx's closed slabs must miss
        // the fast path and release its slab pin via return_slot (returning empty slabs to
        // new_ctx's page bin, which unmaps them when new_ctx closes).
        assert(fast_blk[0] == fast_stamp && fast_blk[n / 8 - 1] == fast_stamp);
        assert(!hirsel_core_free_small(new_ctx, fast_blk, charge));
        hirsel_core_free_miss(new_ctx, fast_blk, charge);
#ifndef NO_EMITTERS
        assert(zero_blk[0] == zero_stamp && zero_blk[HEADER / 8 - 1] == zero_stamp);
        assert(!hirsel_core_free_small(new_ctx, zero_blk, 0));
        hirsel_core_free_miss(new_ctx, zero_blk, 0);
#endif
        free_stamped(free_blk, n, free_stamp);
        for (size_t i = full_idx; i < full_end; ++i) {
            uint64_t *p = aba_blocks[i], stamp = 0x10000ULL + round * 1024ULL + i;
            assert(p[0] == stamp && p[n / 8 - 1] == stamp);
            assert(!hirsel_core_free_small(new_ctx, p, charge));
            hirsel_core_free_miss(new_ctx, p, charge);
        }
        hirsel_core_refunds_drain(new_ctx);
        assert_room(new_ctx, room);
        hirsel_core_context_free(new_ctx);
#ifdef __x86_64__
        // When `observed` is true, `save_report` maps a retained JSON report buffer
        // after `close_slabs` and may reuse a freshly-unmapped slab address.
        if (!observed) {
            assert(!block_held(full_blk));
            assert(!block_held(fast_blk));
#ifndef NO_EMITTERS
            assert(!block_held(zero_blk));
#endif
        }
#endif
    }
    assert(aba_hits > 0);
}

// Hammer CL1 (s + 96) with 4 concurrent remote free threads on both full slabs and the
// active slab while the owner runs CL0-only local bumps and local frees without draining
// refunds in the inner loop, proving zero lost slots, zero lost refunds, and clean unmap.
static void verify_active_slab_cl0_churn(const size_t *slots) {
    enum { ROUNDS = 16, CHURN_FREERS = 4 };
    static uint64_t *remote_blocks[3 * MOST_SLOTS];
    static uint64_t *owner_blocks[3 * MOST_SLOTS];
    for (size_t round = 0; round < ROUNDS; ++round) {
        size_t c = round % CLASSES;
        size_t n = slab_payloads[c];
        size_t charge = charge_of(n);
        size_t per_slab = slots[c];
        size_t remote_count = 2 * per_slab + (per_slab > 2 ? per_slab / 2 : 1);
        size_t owner_count = 3 * per_slab;
        assert(remote_count <= sizeof(remote_blocks) / sizeof(remote_blocks[0]));
        assert(owner_count <= sizeof(owner_blocks) / sizeof(owner_blocks[0]));
        uint64_t unit = charge ? charge : 64;
        uint64_t room = (uint64_t)(remote_count + owner_count) * unit + 4096;
        Context *ctx = block_context(room);
        hirsel_core_task_bind(ctx);
        for (size_t i = 0; i < remote_count; ++i) remote_blocks[i] = stamped(ctx, n, i);
        mark_blocks(remote_blocks, 0, remote_count);

        pthread_barrier_t start;
        assert(!pthread_barrier_init(&start, NULL, CHURN_FREERS + 1));
        pthread_t threads[CHURN_FREERS];
        struct Batch batches[CHURN_FREERS];
        for (size_t i = 0; i < CHURN_FREERS; ++i) {
            batches[i] = (struct Batch){remote_blocks, i, remote_count, CHURN_FREERS, n, &start};
            assert(!pthread_create(&threads[i], NULL, free_batch, &batches[i]));
        }
        pthread_barrier_wait(&start);

        for (size_t k = 0; k < owner_count; ++k) {
            uint64_t stamp = remote_count + k;
            uint64_t *p = NULL;
            if (n <= 224 && SHORT_PATH && !observed) {
                p = hirsel_core_alloc_small(ctx, n, charge);
                if (p) {
                    for (size_t j = 0; j < n / 8; ++j) assert(!p[j]);
                    p[0] = p[n / 8 - 1] = stamp;
                }
            }
            if (!p) p = stamped(ctx, n, stamp);
            owner_blocks[k] = p;
            if (k & 1) {
                assert(p[0] == stamp && p[n / 8 - 1] == stamp);
                if (!hirsel_core_free_small(ctx, p, charge))
                    hirsel_core_free_miss(ctx, p, charge);
                owner_blocks[k] = NULL;
            }
        }
        for (size_t k = 0; k < owner_count; ++k) {
            if (!owner_blocks[k]) continue;
            uint64_t stamp = remote_count + k;
            uint64_t *p = owner_blocks[k];
            assert(p[0] == stamp && p[n / 8 - 1] == stamp);
            if ((k & 2) == 0) {
                if (!hirsel_core_free_small(ctx, p, charge))
                    hirsel_core_free_miss(ctx, p, charge);
            } else {
                hirsel_core_free(p, charge);
            }
        }
        for (size_t i = 0; i < CHURN_FREERS; ++i) assert(!pthread_join(threads[i], NULL));
        assert(!pthread_barrier_destroy(&start));

        hirsel_core_refunds_drain(ctx);
        assert_room(ctx, room);
        hirsel_core_context_free(ctx);
#ifdef __x86_64__
        // When `observed` is true, `save_report` maps a retained JSON report buffer
        // after `close_slabs` and may reuse a freshly-unmapped slab address.
        if (!observed) {
            assert(!block_held(remote_blocks[0]));
            assert(!block_held(remote_blocks[remote_count - 1]));
        }
#endif
    }
}

struct Loose {
    void *p;
    uint64_t charge;
};

static void *free_loose(void *arg) {
    struct Loose *one = arg;
    hirsel_core_free(one->p, one->charge);
    return NULL;
}

// Random blocks of random sizes against a model of the live ones, returned by the owner's
// short path, its general path or another thread. A block handed out twice, or to a request
// it has no room for, overwrites a live one. Limits open and close around them. The room left
// is always the innermost limit less the live charges and the limits inside it, so a request is
// refused exactly when it needs more than that. A closing limit leaves its live blocks and the
// rest of its room to the limit around it.
static void verify_against_live_blocks(void) {
    enum { LIVE = 600, STEPS = 60000, ROOM = 48 << 10, DEPTH = 4 };
    static const size_t sizes[] = {
        1, 32, 33, 64, 96, 97, 224, 225, 256, 257, 320, 321, 384, 385, 448, 449, 512, 513, 1088,
    };
    static struct { unsigned char *p; size_t n, charge, limit; unsigned char fill; } live[LIVE];
    memset(live, 0, sizeof live);
    Context *ctx = block_context(ROOM);
    hirsel_core_task_bind(ctx);
    uint64_t seed = 88172645463325252ULL, room[DEPTH + 1] = {ROOM};
    size_t refused = 0, depth = 0;
    for (size_t step = 0; step < STEPS + LIVE; ++step) {
        seed ^= seed << 13, seed ^= seed >> 7, seed ^= seed << 17;
        size_t at = step < STEPS ? seed % LIVE : step - STEPS;
        uint64_t pick = seed >> 32;
        if (step % 61 == 0 && pick % 2 && depth < DEPTH) {
            uint64_t n = room[depth] - pick % (room[depth] / 2 + 1);
            assert(hirsel_core_limit_enter(ctx, n).pointer);
            room[depth++] -= n;
            room[depth] = n;
        } else if (step % 61 == 0 && depth) {
            hirsel_core_limit_exit(ctx);
            for (size_t i = 0; i < LIVE; ++i)
                if (live[i].limit == depth) live[i].limit = depth - 1;
            room[depth - 1] += room[depth];
            --depth;
        }
        if (!live[at].p && step < STEPS) {
            // Requests cluster, so that one class at a time fills and empties its slabs.
            size_t n = sizes[(step / 512 * 7 + pick % 3) % (sizeof sizes / sizeof *sizes)];
            size_t charge = pick / 3 % 8 ? n : 0;
            unsigned char *p = NULL;
            if (SHORT_PATH && !observed) p = hirsel_core_alloc_small(ctx, n, charge);
            if (!p) {
                Allocation a = hirsel_core_alloc(ctx, NULL, n, 8, charge, false, 0);
                p = a.pointer;
                if (!p) assert(a.capacity.requested == charge && a.capacity.available == room[depth]);
            }
            assert(!p == (charge > room[depth]));
            if (!p) { ++refused; continue; }
            for (size_t k = 0; k < n; ++k) assert(!p[k]);
            live[at].p = p, live[at].n = n, live[at].charge = charge, live[at].limit = depth;
            live[at].fill = (unsigned char)(1 + step % 255);
            memset(p, live[at].fill, n);
            room[depth] -= charge;
        } else if (live[at].p) {
            unsigned char *p = live[at].p;
            for (size_t k = 0; k < live[at].n; ++k) assert(p[k] == live[at].fill);
            live[at].p = NULL;
            room[live[at].limit] += live[at].charge;
            if (pick % 16 == 0) {
                pthread_t thread;
                struct Loose one = {p, live[at].charge};
                assert(!pthread_create(&thread, NULL, free_loose, &one));
                assert(!pthread_join(thread, NULL));
                hirsel_core_refunds_drain(ctx);
            } else if (pick % 16 == 1) {
                hirsel_core_free(p, live[at].charge);
            } else if (!hirsel_core_free_small(ctx, p, live[at].charge)) {
                hirsel_core_free_miss(ctx, p, live[at].charge);
            }
        }
        assert_room(ctx, room[depth]);
    }
    for (; depth; --depth) hirsel_core_limit_exit(ctx);
    assert(refused);
    assert_room(ctx, ROOM);
    hirsel_core_context_free(ctx);
}

static void verify_slab_reuse(void) {
    size_t slots[CLASSES];
    for (size_t c = 0; c < CLASSES; ++c) {
        size_t n = slab_payloads[c];
        slots[c] = verify_full_slab(n, 1, 1);
        for (size_t returned = 1; returned <= slots[c]; ++returned) {
            verify_full_slab(n, returned, returned);
            verify_full_slab(n, returned, 0);
            // The last slots back are the owner's own: the eight it may keep, the one that
            // sends those back, and one more.
            if (returned <= 10) verify_full_slab(n, slots[c], returned);
        }
        verify_slabs_follow_live_blocks(n, slots[c], false);
        verify_slabs_follow_live_blocks(n, slots[c], true);
    }
    verify_close_during_returns(slots);
    verify_concurrent_refund_and_slab_stress(slots);
    verify_context_aba_reuse(slots);
    verify_active_slab_cl0_churn(slots);
    verify_against_live_blocks();
}

#if defined __x86_64__ && !defined NO_EMITTERS
// A run keeps freed blocks over 128 KiB up to the bytes it freed and then asked for again, and
// never over an eighth of its limit, or 8 MiB if that is more.
enum { EXTENT_PAGE = 4096, LEAST_LARGE = 33 * EXTENT_PAGE, LARGE_CAP = 8 << 20 };

// A block that fills a mapping of `extent` bytes. Its header takes 48 and its alignment 16.
static unsigned char *map_block(Context *ctx, size_t extent) {
    size_t n = extent - 64;
    unsigned char *p = hirsel_core_alloc(ctx, NULL, n, 16, 0, false, 0).pointer;
    assert(p && !p[0] && !memcmp(p, p + 1, n - 1));
    mark_block(p);
    return p;
}

static bool kept_when_freed(unsigned char *p, size_t extent) {
    memset(p, 0xa5, extent - 64);
    hirsel_core_free(p, 0);
    return block_held(p);
}

static void verify_large_block_bounds(uint64_t limit) {
    const size_t mib = 1 << 20;
    Context *ctx = block_context(limit);
    hirsel_core_task_bind(ctx);
    for (int round = 0; round < 3; ++round) {
        size_t over = LARGE_CAP + EXTENT_PAGE;
        assert(!kept_when_freed(map_block(ctx, over), over));
    }
    assert(!kept_when_freed(map_block(ctx, LARGE_CAP), LARGE_CAP));
    unsigned char *most = map_block(ctx, LARGE_CAP);
    assert(kept_when_freed(most, LARGE_CAP));
    // The cap has room for one of the two.
    unsigned char *six = map_block(ctx, 6 * mib);
    assert(six == most);
    assert(kept_when_freed(six, 6 * mib));
    unsigned char *four = map_block(ctx, 4 * mib);
    assert(four != most);
    assert(kept_when_freed(four, 4 * mib) && !block_held(most));
    // At most a third of a reused block goes unused.
    six = map_block(ctx, 6 * mib);
    assert(kept_when_freed(six, 6 * mib) && !block_held(four));
    four = map_block(ctx, 4 * mib - EXTENT_PAGE);
    assert(four != six);
    hirsel_core_free(four, 0);
    six = map_block(ctx, 6 * mib);
    assert(kept_when_freed(six, 6 * mib));
    assert(map_block(ctx, 4 * mib) == six);
    hirsel_core_free(six, 0);
    // A list writes all of its block, so a reused one is not cleared for it.
    assert(hirsel_core_alloc_dirty(ctx, NULL, 6 * mib - 64, 16, 0, false, 0).pointer == six);
    assert(kept_when_freed(six, 6 * mib));

    enum { LIVE = 4, STEPS = 80 };
    struct Mapped { unsigned char *p; size_t extent; } live[LIVE] = {{0}}, freed[STEPS];
    size_t frees = 0;
    uint64_t seed = 88172645463325252;
    for (size_t step = 0; step < STEPS; ++step) {
        seed ^= seed << 13, seed ^= seed >> 7, seed ^= seed << 17;
        size_t i = seed % LIVE;
        if (live[i].p) {
            memset(live[i].p, 0xa5, live[i].extent - 64);
            hirsel_core_free(live[i].p, 0);
            freed[frees++] = live[i];
        }
        live[i].extent = LEAST_LARGE + seed / LIVE % 1700 * EXTENT_PAGE;
        live[i].p = map_block(ctx, live[i].extent);
        size_t kept = 0;
        for (size_t f = 0; f < frees; ++f) {
            bool counted = false;
            for (size_t k = 0; k < LIVE; ++k) counted |= live[k].p == freed[f].p;
            for (size_t k = f + 1; k < frees; ++k) counted |= freed[k].p == freed[f].p;
            if (!counted && block_held(freed[f].p)) kept += freed[f].extent;
        }
        assert(kept <= LARGE_CAP);
    }
    for (size_t i = 0; i < LIVE; ++i) if (live[i].p) hirsel_core_free(live[i].p, 0);
    hirsel_core_context_free(ctx);
    for (size_t f = 0; f < frees; ++f) assert(!block_held(freed[f].p));
}

// A limit large enough to keep more blocks than the table has rows. A full table gives up
// its oldest mapping, also for a block that is too big to keep itself.
static void verify_full_block_table(void) {
    enum { ROWS = 64, MORE = 70 };
    const size_t mib = 1 << 20, small = LEAST_LARGE;
    Context *ctx = block_context(4096 * mib);
    hirsel_core_task_bind(ctx);
    unsigned char *p[MORE];
    for (int round = 0; round < 2; ++round) {
        for (size_t i = 0; i < MORE; ++i) p[i] = map_block(ctx, small);
        if (!round) for (size_t i = 0; i < MORE; ++i) hirsel_core_free(p[i], 0);
    }
    hirsel_core_free(map_block(ctx, 200 * mib), 0);
    unsigned char *wide = map_block(ctx, 200 * mib);
    hirsel_core_free(wide, 0);
    assert(block_held(wide));
    for (size_t i = 0; i < MORE; ++i) hirsel_core_free(p[i], 0);
    size_t kept = 0;
    for (size_t i = 0; i < MORE; ++i) kept += block_held(p[i]);
    assert(kept == ROWS && !block_held(wide) && block_held(p[MORE - 1]));
    hirsel_core_free(map_block(ctx, 400 * mib), 0);
    assert(!block_held(p[MORE - ROWS]) && block_held(p[MORE - 1]));
    hirsel_core_context_free(ctx);
    for (size_t i = 0; i < MORE; ++i) assert(!block_held(p[i]));
}

// Four threads free each other's blocks through one run's cache. No two hold one block.
enum { MAPPED = 30, ROOT = 344 };
static Context *swap_run, *swappers[WORKERS];
static unsigned char *_Atomic mailbox[WORKERS];
static unsigned char *swapped[WORKERS][MAPPED];

static void *swap_blocks(void *arg) {
    size_t id = (uintptr_t)arg;
    Context *own = swappers[id];
    hirsel_core_task_bind(own);
    for (size_t i = 0; i < MAPPED; ++i) {
        size_t n = LEAST_LARGE + (id * 31 + i * 17) % 300 * EXTENT_PAGE - 64;
        unsigned char *p = map_block(own, n + 64);
        swapped[id][i] = p;
        memset(p, (int)(id * MAPPED + i) % 255 + 1, n);
        unsigned char *old = atomic_exchange(&mailbox[(id + i) % WORKERS], p);
        if (old) {
            assert(old[0] && !memcmp(old, old + 1, LEAST_LARGE - 65));
            hirsel_core_free(old, 0);
        }
    }
    return NULL;
}

static void verify_large_blocks_across_threads(void) {
    pthread_t threads[WORKERS];
    swap_run = block_context(256UL << 20);
    for (size_t i = 0; i < WORKERS; ++i) {
        swappers[i] = block_context(1UL << 20);
        *(Context **)((char *)swappers[i] + ROOT) = swap_run;
        assert(!pthread_create(&threads[i], NULL, swap_blocks, (void *)i));
    }
    for (size_t i = 0; i < WORKERS; ++i) {
        assert(!pthread_join(threads[i], NULL));
        *(Context **)((char *)swappers[i] + ROOT) = swappers[i];
        hirsel_core_context_free(swappers[i]);
    }
    hirsel_core_task_bind(swap_run);
    for (size_t i = 0; i < WORKERS; ++i) hirsel_core_free(mailbox[i], 0);
    size_t kept = 0;
    for (size_t i = 0; i < WORKERS; ++i) kept += block_held(atomic_exchange(&mailbox[i], NULL));
    assert(kept);
    hirsel_core_context_free(swap_run);
    for (size_t i = 0; i < WORKERS * MAPPED; ++i)
        assert(!block_held(swapped[i / MAPPED][i % MAPPED]));
}

// The system refuses a mapping that fits once the kept block is given back.
static void verify_refused_mapping_is_retried(void) {
#if defined __SANITIZE_ADDRESS__ || defined __SANITIZE_THREAD__
    puts("the sanitizer needs mappings of its own, refused mapping not run");
#else
    pid_t child = fork();
    int status;
    assert(child >= 0);
    if (!child) {
        const size_t mib = 1 << 20;
        Context *ctx = block_context(512 * mib);
        hirsel_core_task_bind(ctx);
        assert(!kept_when_freed(map_block(ctx, 48 * mib), 48 * mib));
        unsigned char *kept = map_block(ctx, 48 * mib);
        assert(kept_when_freed(kept, 48 * mib));
        FILE *statm = fopen("/proc/self/statm", "r");
        unsigned long pages;
        assert(statm && fscanf(statm, "%lu", &pages) == 1 && !fclose(statm));
        struct rlimit limit = {pages * EXTENT_PAGE + 16 * mib, RLIM_INFINITY};
        assert(!setrlimit(RLIMIT_AS, &limit));
        assert(hirsel_core_alloc(ctx, NULL, 56 * mib, 16, 0, false, 0).pointer);
        _exit(0);
    }
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && !WEXITSTATUS(status));
#endif
}
#endif

static void verify_blocks(void) {
    verify_slab_classes();
#ifndef NO_EMITTERS
    verify_class_edges();
#endif
#if defined __x86_64__ && !defined NO_EMITTERS
    verify_large_block_bounds(8UL * LARGE_CAP);
    verify_large_block_bounds(1UL * LARGE_CAP);
    verify_full_block_table();
    verify_large_blocks_across_threads();
    verify_refused_mapping_is_retried();
#endif
    verify_new_blocks_are_zero();
    verify_slab_reuse();
}

// Dirty storage is reserved for list backing whose logical length is written before any read.
// A zeroed map allocation immediately after it must still hide the dirty block's old bytes.
static void verify_dirty_list_storage(void) {
    Context *ctx = block_context(1UL << 20);
    hirsel_core_task_bind(ctx);
    const size_t capacity = 256 * 1024;
    unsigned char *old = hirsel_core_alloc_dirty(ctx, NULL, capacity, 16, capacity, false, 0).pointer;
    assert(old);
    memset(old, 0xa6, capacity);
    hirsel_core_free(old, capacity);

    Allocation map = hirsel_core_alloc(ctx, NULL, capacity, 16, capacity, false, 0);
    assert(map.pointer == old);
    for (size_t i = 0; i < capacity; ++i) assert(((unsigned char *)map.pointer)[i] == 0);
    hirsel_core_free(map.pointer, capacity);

    unsigned char *list = hirsel_core_alloc_dirty(ctx, NULL, capacity, 16, capacity, false, 0).pointer;
    assert(list == old);
    const size_t len = 65;
    for (size_t i = 0; i < len; ++i) list[i] = (unsigned char)(i ^ 0x5a);
    for (size_t i = 0; i < len; ++i) assert(list[i] == (unsigned char)(i ^ 0x5a));
    hirsel_core_free(list, capacity);
    hirsel_core_context_free(ctx);
}

static void verify_growth_zeroes_unwritten_tail(void) {
    Context *ctx = block_context(1UL << 20);
    hirsel_core_task_bind(ctx);
    uint64_t carrier[3] = {0, 0, 8};
    // Each growth lands in a block that still holds another list's bytes: a
    // slab slot, a slot with a mapping's header, and pages kept after a free.
    const struct { size_t moved, capacity; } growths[] = {
        {64, 256}, {77, 512}, {600, 2048}, {1025, 4096}, {5000, 256 * 1024}, {70001, 1024 * 1024}};
    for (size_t g = 0; g < sizeof growths / sizeof *growths; ++g) {
        const size_t moved = growths[g].moved, capacity = growths[g].capacity;
        unsigned char *stale = hirsel_core_alloc_dirty(ctx, NULL, capacity, 8, 1, false, 0).pointer;
        Allocation old = hirsel_core_alloc_dirty(ctx, NULL, moved, 8, 1, false, 0);
        assert(stale && old.pointer);
        memset(stale, 0xa6, capacity);
        memset(old.pointer, 0x7d, moved);
        hirsel_core_free(stale, 1);
        carrier[0] = (uint64_t)old.pointer;
        HirselCoreGrowth grown = hirsel_core_grow_cold(
            ctx, carrier, capacity, 8, 1, 1, capacity, moved, 1, false, 0);
#ifndef NO_EMITTERS
        assert(grown.pointer == stale);
#endif
        unsigned char *data = grown.pointer;
        assert(data && data == (void *)carrier[0]);
        for (size_t i = 0; i < moved; ++i) assert(data[i] == 0x7d);
        for (size_t i = moved; i < capacity; ++i) assert(data[i] == 0);
        hirsel_core_free(data, 1);
    }

    carrier[0] = 0;
    Allocation old = hirsel_core_alloc_dirty(ctx, NULL, 32, 8, 32, false, 0);
    assert(old.pointer);
    memset(old.pointer, 0x6c, 32);
    carrier[0] = (uint64_t)old.pointer;
    HirselCoreGrowth grown = hirsel_core_grow_small_bytes(ctx, carrier, 128, 128, 32, 32);
    assert(grown.pointer == (void *)carrier[0]);
    unsigned char *data = grown.pointer;
    for (size_t i = 0; i < 32; ++i) assert(data[i] == 0x6c);
    for (size_t i = 32; i < 128; ++i) assert(data[i] == 0);
    hirsel_core_free(data, 128);
    hirsel_core_context_free(ctx);
}

#ifdef __x86_64__
// The list routines a compiled task program links, from the assembly it takes them from.
__asm__(".irp name, list_new, list_one_block, list_detach, list_reserve, list_try_reserve, free_list\n"
        ".section .text.task_\\name,\"ax\"\n"
        "task_\\name:\n"
        ".endr\n"
        ".include \"tools/self-hosting/tasks-x86_64.s\"\n"
        ".irp name, list_new, list_one_block, list_detach, list_reserve, list_try_reserve, free_list\n"
        ".section .text.task_\\name\n"
        "task_\\name\\()_end:\n"
        ".endr\n"
        ".section .text.call_routine,\"ax\"\n"
        // call_routine(ctx, routine, words): the context goes in r14.
        "call_routine:\n"
        "push r14\n"
        "mov r14, rdi\n"
        "mov rax, rsi\n"
        "mov r10, rdx\n"
        "mov rdi, [r10]\n"
        "mov rsi, [r10 + 8]\n"
        "mov rdx, [r10 + 16]\n"
        "mov rcx, [r10 + 24]\n"
        "mov r8, [r10 + 32]\n"
        "mov r9, [r10 + 40]\n"
        "call rax\n"
        "pop r14\n"
        "ret\n"
        ".att_syntax\n.text\n");

typedef struct { uint64_t value, status; } Answer;
extern Answer call_routine(Context *, const void *routine, const uint64_t *words);
#define ROUTINE(name) extern unsigned char name[], name##_end[];
ROUTINE(task_list_new)
ROUTINE(task_list_one_block)
ROUTINE(task_list_detach)
ROUTINE(task_list_reserve)
ROUTINE(task_list_try_reserve)
ROUTINE(task_free_list)
#undef ROUTINE
#define CALL(ctx, routine, ...) call_routine(ctx, routine, (uint64_t[6]){__VA_ARGS__})

static bool no_memory;
static struct { uint64_t count, requested, available; } raised;

static void *list_alloc_small(Context *ctx, uint64_t n, uint64_t charge) {
    return no_memory ? NULL : hirsel_core_alloc_small(ctx, n, charge);
}

static Allocation list_alloc_dirty(Context *ctx, void *reserved, uint64_t n, uint64_t a,
                                   uint64_t charge, bool overflow, uint8_t kind) {
    if (no_memory) return (Allocation){0};
    return hirsel_core_alloc_dirty(ctx, reserved, n, a, charge, overflow, kind);
}

static void list_raise(Context *ctx, uint64_t site, uint64_t requested, uint64_t available) {
    assert(ctx && !site);
    raised.count++;
    raised.requested = requested;
    raised.available = available;
}

// What the placer does: the imports in instruction order, and the one call between routines.
static void link_list_routines(void) {
    enum { SMALL, ALLOC, DIRTY, FREE_SMALL, FREE_MISS, FREE_VALUE, REFUND, RAISE };
    static void *imports[] = {
        (void *)list_alloc_small, (void *)hirsel_core_alloc, (void *)list_alloc_dirty,
        (void *)hirsel_core_free_small, (void *)hirsel_core_free_miss,
        (void *)hirsel_core_free_value, (void *)hirsel_core_refund, (void *)list_raise};
    const struct { unsigned char *at, *end; int count, rows[7]; } routines[] = {
        {task_list_new, task_list_new_end, 3, {SMALL, ALLOC, RAISE}},
        {task_list_one_block, task_list_one_block_end, 4, {SMALL, DIRTY, FREE_VALUE, RAISE}},
        {task_list_detach, task_list_detach_end, 3, {SMALL, DIRTY, RAISE}},
        {task_list_reserve, task_list_reserve_end, 7,
         {SMALL, DIRTY, FREE_SMALL, FREE_MISS, REFUND, RAISE, ALLOC}},
        {task_list_try_reserve, task_list_try_reserve_end, 3, {DIRTY, FREE_VALUE, REFUND}},
        {task_free_list, task_free_list_end, 6,
         {FREE_SMALL, FREE_SMALL, FREE_MISS, FREE_MISS, FREE_SMALL, FREE_MISS}}};
    for (size_t i = 0; i < sizeof routines / sizeof *routines; ++i) {
        unsigned char *from = (unsigned char *)((uintptr_t)routines[i].at & ~(uintptr_t)4095);
        const size_t size = (size_t)(routines[i].end - from);
        assert(!mprotect(from, size, PROT_READ | PROT_WRITE | PROT_EXEC));
        int found = 0;
        for (unsigned char *p = routines[i].at; p + 5 <= routines[i].end; ++p) {
            int32_t by;
            if (!memcmp(p, "\xff\x15\0\0\0", 6)) {
                assert(found < routines[i].count);
                by = (int32_t)((unsigned char *)(imports + routines[i].rows[found++]) - (p + 6));
                memcpy(p + 2, &by, sizeof by);
                p += 5;
            } else if (!memcmp(p, "\xe8\0\0\0", 5)) {
                by = (int32_t)(task_list_reserve - (p + 5));
                memcpy(p + 1, &by, sizeof by);
                p += 4;
            }
        }
        assert(found == routines[i].count);
        assert(!mprotect(from, size, PROT_READ | PROT_EXEC));
    }
}

static bool one_block(const uint64_t *list) { return list[0] == (uint64_t)(list + 4); }

/* Growth leaves the first storage behind until the list is dropped, so it may start in the header's
 * block only while its bytes are within the charge at the least next capacity (MEM-28). */
static bool starts_inside(uint64_t stride, uint64_t count, uint64_t width) {
    const uint64_t next = count < 2 ? 4 : 2 * count;
    return count && stride * count <= 480 && stride * count <= ((next * width + 7) & ~7UL);
}

static uint64_t *full_list(Context *ctx, uint64_t stride, uint64_t count, uint64_t logical) {
    Answer made = CALL(ctx, task_list_one_block, stride, count, logical, 8);
    uint64_t *list = (uint64_t *)made.value;
    assert(!made.status && list[1] == count && list[2] == count);
    assert(one_block(list) == starts_inside(stride, count, logical));
    for (uint64_t i = 0; i < stride * count; ++i) ((unsigned char *)list[0])[i] = (unsigned char)(i * 7);
    return list;
}

static void assert_items(const void *data, uint64_t size) {
    for (uint64_t i = 0; i < size; ++i) assert(((const unsigned char *)data)[i] == (unsigned char)(i * 7));
}

static void free_list(Context *ctx, uint64_t *list) {
    assert(!CALL(ctx, task_free_list, (uint64_t)list).status);
}

static unsigned char growth_pattern(uint64_t i) {
    return (unsigned char)(i * 37 + 11 + (i >> 3));
}

#ifndef NO_EMITTERS
static void refuse_remap(void) {
    struct sock_filter rows[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_mremap, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOMEM),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    };
    const struct sock_fprog filter = {sizeof rows / sizeof *rows, rows};
    assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    assert(!prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter));
}

// Mark the whole mapping, not a single page which would split it. Only a remap
// transfers the mark to the new backing, even if its address changes.
static void mark_mapping(uint64_t data) {
    const uint64_t *p = (void *)data;
    assert(!madvise((void *)p[-4], p[-3], MADV_DONTDUMP));
}

static void large_reserve(uint64_t stride, uint64_t count, uint64_t width, uint64_t align,
                          bool fallible, bool remaps) {
    const uint64_t room = 128UL << 20;
    const uint64_t old = (count * width + 7) & ~7UL, charge = (2 * count * width + 7) & ~7UL;
    const uint64_t bytes = stride * count;
    Context *ctx = block_context(room);
    hirsel_core_task_bind(ctx);
    assert(hirsel_core_limit_enter(ctx, old).pointer);
    uint64_t *list = (void *)CALL(ctx, task_list_new, 0).value;
    Answer made = CALL(ctx, task_list_reserve, (uint64_t)list, stride, count, width, 4, align);
    assert(!made.status && made.value == list[0] && list[1] == count && list[2] == count);
    assert(list[3] == old && !(list[0] % align));
    for (uint64_t j = 0; j < bytes; ++j) ((unsigned char *)list[0])[j] = growth_pattern(j);
    assert_room(ctx, 0);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, room - old);
    mark_mapping(list[0]);
    uint64_t prior[4], refusal[2] = {0};
    memcpy(prior, list, sizeof prior);
    Answer overflow = CALL(ctx, task_list_try_reserve, (uint64_t)list, stride, UINT64_MAX,
                           width, 4, (uint64_t)refusal);
    assert(!overflow.status && overflow.value == 1 && refusal[0] == UINT64_MAX);
    assert(refusal[1] == room - old && !memcmp(prior, list, sizeof prior));
    assert(hirsel_core_limit_enter(ctx, charge - 1).pointer);
    raised.count = 0;
    if (fallible) {
        Answer no = CALL(ctx, task_list_try_reserve, (uint64_t)list, stride, 1, width, 4, (uint64_t)refusal);
        assert(no.value == 1 && !no.status && !raised.count);
        assert(refusal[0] == charge && refusal[1] == charge - 1);
    } else {
        Answer no = CALL(ctx, task_list_reserve, (uint64_t)list, stride, 1, width, 4, align);
        assert(no.status == 255 && raised.count == 1);
        assert(raised.requested == charge && raised.available == charge - 1);
    }
    assert(!memcmp(prior, list, sizeof prior) && still_held((void *)prior[0]));
    assert_room(ctx, charge - 1);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, room - old);
    if (fallible) {
        Answer ok = CALL(ctx, task_list_try_reserve, (uint64_t)list, stride, 1, width, 4, (uint64_t)refusal);
        assert(!ok.value && !ok.status && list[1] == count);
    }
    Answer ok = CALL(ctx, task_list_reserve, (uint64_t)list, stride, 1, width, 4, align);
    assert(!ok.status && ok.value == list[0] + bytes && list[1] == count + 1);
    assert(list[2] == 2 * count && list[3] == charge && !(list[0] % align));
    assert(still_held((void *)list[0]) == remaps);
    if (prior[0] != list[0]) assert(!still_held((void *)prior[0]));
    assert_room(ctx, room - charge);
    memset((void *)ok.value, 0xc3, stride);
    for (uint64_t j = 0; j < bytes; ++j) assert(((unsigned char *)list[0])[j] == growth_pattern(j));
    for (uint64_t j = 0; j < stride; ++j) assert(((unsigned char *)ok.value)[j] == 0xc3);
    unsigned char *first = (void *)list[0], *last = first + 2 * bytes - 1;
    *last = 0x7d;
    mark_held(first);
    mark_held(last);
    free_list(ctx, list);
    assert_room(ctx, room);
    hirsel_core_context_free(ctx);
    assert(!still_held(first) && !still_held(last));
}

static void explicit_large_capacity(uint64_t count, uint64_t live, bool remaps) {
    const uint64_t extra = 1UL << 20, reserve = count - live + extra;
    const uint64_t old = (count + 7) & ~7UL, limit = old + extra;
    const uint64_t trimmed = (live + 7) & ~7UL;
    Context *ctx = block_context(limit);
    hirsel_core_task_bind(ctx);
    uint64_t *list = full_list(ctx, 1, count, 1);
    list[1] = live;
    uint64_t refusal[2] = {0}, prior[4];
    mark_mapping(list[0]);
    memcpy(prior, list, sizeof prior);
    Answer no = CALL(ctx, task_list_try_reserve, (uint64_t)list, 1, reserve + 8, 1, 1, (uint64_t)refusal);
    assert(no.value == 1 && !no.status && refusal[0] == extra + 8 && refusal[1] == extra);
    assert(!memcmp(prior, list, sizeof prior) && still_held((void *)list[0]));
    Answer yes = CALL(ctx, task_list_try_reserve, (uint64_t)list, 1, reserve, 1, 1, (uint64_t)refusal);
    assert(!yes.value && !yes.status && list[1] == live && list[2] == count + extra && list[3] == limit);
    assert_room(ctx, 0);
    uint64_t data = list[0];
    assert(still_held((void *)data) == remaps);
    if (data != prior[0]) assert(!still_held((void *)(prior[0] + count - 1)));
    mark_mapping(data);
    unsigned char *tail = (void *)(data + count + extra - 1);
    *tail = 0x7d;
    assert(still_held(tail));
    Answer trim = CALL(ctx, task_list_try_reserve, (uint64_t)list, 1, 0, 1, 2, (uint64_t)refusal);
    assert(!trim.value && !trim.status && list[0] == data && list[1] == live && list[2] == live);
    assert(list[3] == trimmed && still_held((void *)data) && !still_held(tail));
    assert_items((void *)data, live);
    assert_room(ctx, limit - trimmed);
    free_list(ctx, list);
    assert_room(ctx, limit);
    hirsel_core_context_free(ctx);
}

static void large_cleared_growth(uint64_t n, uint64_t moved, bool remaps) {
    const uint64_t room = 4 * n;
    Context *ctx = block_context(room);
    hirsel_core_task_bind(ctx);
    Allocation old = hirsel_core_alloc_dirty(ctx, NULL, n, 8, n, false, 0);
    assert(old.pointer);
    memset(old.pointer, 0xa5, n);
    uint64_t carrier[] = {(uint64_t)old.pointer, moved, n};
    const uint64_t prior = carrier[0];
    mark_mapping(carrier[0]);
    HirselCoreGrowth grown = hirsel_core_grow_cold(ctx, carrier, 2*n, 8, 1, 2*n, 2*n, moved, n, false, 0);
    unsigned char *data = grown.pointer;
    assert(data && (uint64_t)data == carrier[0] && carrier[1] == moved && carrier[2] == 2*n);
    assert(still_held(data) == remaps);
    if (carrier[0] != prior) assert(!still_held((void *)(prior + n - 1)));
    for (uint64_t i = 0; i < 2*n; ++i) assert(data[i] == (i < moved ? 0xa5 : 0));
    assert_room(ctx, room - 2*n);
    unsigned char *last = data + 2*n - 1;
    *last = 0x7d;
    mark_mapping(carrier[0]);
    assert(still_held(last));
    hirsel_core_free(data, 2*n);
    assert(!still_held(data) && !still_held(last));
    assert_room(ctx, room);
    hirsel_core_context_free(ctx);
}

static void verify_large_growth(void) {
    for (int deny = 0; deny < 2; ++deny) {
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            if (deny) refuse_remap();
            observed = false;
            large_reserve(32, 262147, 21, 32, false, !deny);
            large_reserve(1, (4UL << 20) + 17, 1, 8, true, !deny);
            large_reserve(8, 524289, 5, 4096, false, !deny);
            large_reserve(8, 524289, 5, 8192, false, false);
            const uint64_t dense = (4UL << 20) + 71, sparse = (8UL << 20) + 71;
            const uint64_t threshold = 2UL << 20;
            explicit_large_capacity((4UL << 20) + 1, (4UL << 20) + 1, !deny);
            explicit_large_capacity(sparse, threshold + 71, !deny);
            large_cleared_growth(dense, dense - 8195, !deny);
            large_cleared_growth(sparse, threshold - 1, false);
            large_cleared_growth(sparse, threshold, !deny);
            large_cleared_growth(sparse, threshold + 71, !deny);
            observed = true;
            large_reserve(16, 262145, 8, 16, false, false);
            _exit(0);
        }
        int status;
        assert(waitpid(child, &status, 0) == child && status == 0);
    }
}
#endif

static void verify_task_list_growth_copies(void) {
    enum { ROOT = 1 << 20 };
    static const uint64_t old_sizes[] = {
        0, 1, 7, 8, 9, 15, 16, 17, 31, 32, 33, 63, 64, 65, 4097};
    Context *ctx = block_context(ROOT);
    hirsel_core_task_bind(ctx);
    for (size_t i = 0; i < sizeof old_sizes / sizeof *old_sizes; ++i) {
        const uint64_t old_size = old_sizes[i];
        const uint64_t old_charge = (old_size + 7) & ~7UL;
        uint64_t *list = (uint64_t *)CALL(ctx, task_list_new, 0).value;
        assert(list && !list[0] && !list[1] && !list[2] && !list[3]);
        if (old_size) {
            Answer made = CALL(ctx, task_list_reserve, (uint64_t)list, 1, old_size, 1, old_size, 8);
            assert(!made.status && list[1] == old_size && list[2] == old_size);
            assert(list[3] == old_charge);
            for (uint64_t j = 0; j < old_size; ++j)
                ((unsigned char *)list[0])[j] = growth_pattern(j);
        }
        assert_room(ctx, ROOT - old_charge);
        const uint64_t new_capacity = old_size ? old_size * 2 : 1;
        const uint64_t new_charge = (new_capacity + 7) & ~7UL;
        Answer grown = CALL(ctx, task_list_reserve, (uint64_t)list, 1, 1, 1, 0, 8);
        assert(!grown.status && list[1] == old_size + 1 && list[2] == new_capacity);
        assert(list[3] == new_charge);
        for (uint64_t j = 0; j < old_size; ++j)
            assert(((unsigned char *)list[0])[j] == growth_pattern(j));
        assert_room(ctx, ROOT - new_charge);
        free_list(ctx, list);
        assert_room(ctx, ROOT);
    }
    hirsel_core_context_free(ctx);
}

// A block with no charge names no payer: its limit may be gone before the block is.
static void assert_unpaid(const uint64_t *block) { assert(!block[-2] && !block[-1]); }

static void *free_list_elsewhere(void *list) {
    Context *other = hirsel_core_context_new(4096);
    hirsel_core_task_bind(other);
    free_list(other, list);
    hirsel_core_context_free(other);
    return NULL;
}

// A charge is round8(capacity * logical size). It goes back to the limit that admitted it, which
// for a limit already left is the one around it.
static void verify_one_block_lists(void) {
    enum { ROOT = 1 << 20, ROOM = 65536 };
    Context *ctx = block_context(ROOT);
    hirsel_core_task_bind(ctx);
    static const struct { uint64_t stride, count, alignment; bool one; } edges[] = {
        {1, 1, 1, true},    {1, 480, 1, true},   {1, 481, 1, false}, {8, 60, 8, true},
        {8, 61, 8, false},  {32, 15, 32, true},  {64, 7, 64, false}, {8, 0, 8, false}};
    for (size_t i = 0; i < sizeof edges / sizeof *edges; ++i) {
        const uint64_t size = edges[i].stride * edges[i].count, charge = (size + 7) & ~7UL;
        assert(hirsel_core_limit_enter(ctx, charge).pointer);
        Answer made = CALL(ctx, task_list_one_block, edges[i].stride, edges[i].count, edges[i].stride,
                           edges[i].alignment);
        uint64_t *list = (uint64_t *)made.value;
        assert(!made.status && list[1] == edges[i].count && list[2] == edges[i].count);
        assert(one_block(list) == edges[i].one && !list[0] == !size && list[3] == charge);
        assert(!size || list[0] % edges[i].alignment == 0);
        if (size) memset((void *)list[0], 0xa5, size);
        assert_room(ctx, 0);
        free_list(ctx, list);
        assert_room(ctx, charge);
        hirsel_core_limit_exit(ctx);
        assert_room(ctx, ROOT);
        if (!charge) continue;
        assert(hirsel_core_limit_enter(ctx, charge - 1).pointer);
        raised.count = 0;
        made = CALL(ctx, task_list_one_block, edges[i].stride, edges[i].count, edges[i].stride,
                    edges[i].alignment);
        assert(made.status == 255 && raised.count == 1);
        assert(raised.requested == charge && raised.available == charge - 1);
        assert_room(ctx, charge - 1);
        hirsel_core_limit_exit(ctx);
    }
    raised.count = 0;
    assert(CALL(ctx, task_list_one_block, 16, 1UL << 60, 16, 8).status == 255);
    assert(raised.count == 1 && raised.requested == UINT64_MAX && raised.available == ROOT);
    // A refused list leaves no header behind: they would have filled the first one's slab.
    uint64_t *ends[2] = {(uint64_t *)CALL(ctx, task_list_new, 0).value};
    for (int i = 0; i < 2 * MOST_SLOTS; ++i)
        assert(CALL(ctx, task_list_one_block, 8, ROOT, 8, 8).status == 255);
    ends[1] = (uint64_t *)CALL(ctx, task_list_new, 0).value;
    assert(slabs_holding(ends, 2) == 1);
    free_list(ctx, ends[0]);
    free_list(ctx, ends[1]);
    // Nor does a closed limit leave its own record, which is as large as these blocks.
    ends[0] = hirsel_core_alloc(ctx, NULL, 88, 8, 88, false, 0).pointer;
    for (int i = 0; i < 2 * MOST_SLOTS; ++i) {
        assert(hirsel_core_limit_enter(ctx, 88).pointer);
        assert_room(ctx, 88);
        hirsel_core_limit_exit(ctx);
    }
    ends[1] = hirsel_core_alloc(ctx, NULL, 88, 8, 88, false, 0).pointer;
    assert(ends[0] && ends[1] && slabs_holding(ends, 2) == 1);
    hirsel_core_free_value(ctx, ends[0], 88);
    hirsel_core_free_value(ctx, ends[1], 88);
    assert_room(ctx, ROOT);
    no_memory = true;
    raised.count = 0;
    assert(CALL(ctx, task_list_one_block, 8, 4, 8, 8).status == 255 && raised.count == 1);
    no_memory = false;
    assert_room(ctx, ROOT);

    // Growth admits from the open limit and refunds the limit around it, once.
    for (int fallible = 0; fallible < 2; ++fallible) {
        assert(hirsel_core_limit_enter(ctx, ROOM).pointer);
        uint64_t *few = full_list(ctx, 8, 4, 5), *many = full_list(ctx, 8, 60, 8);
        assert_room(ctx, ROOM - 24 - 480);
        assert(hirsel_core_limit_enter(ctx, 40 + 959).pointer);
        uint64_t refusal[2] = {0};
        raised.count = 0;
        if (fallible) {
            assert(!CALL(ctx, task_list_try_reserve, (uint64_t)few, 8, 1, 5, 4, (uint64_t)refusal).value);
            Answer no = CALL(ctx, task_list_try_reserve, (uint64_t)many, 8, 1, 8, 4, (uint64_t)refusal);
            assert(no.value == 1 && refusal[0] == 960 && refusal[1] == 959 && !raised.count);
        } else {
            Answer at = CALL(ctx, task_list_reserve, (uint64_t)few, 8, 1, 5, 4, 8);
            assert(!at.status && at.value == few[0] + 32 && few[1] == 5);
            Answer no = CALL(ctx, task_list_reserve, (uint64_t)many, 8, 1, 8, 4, 8);
            assert(no.status == 255 && raised.requested == 960 && raised.available == 959);
        }
        assert(few[2] == 8 && few[3] == 40 && !one_block(few));
        assert_unpaid(few);
        assert(one_block(many) && many[1] == 60 && many[2] == 60 && many[3] == 480);
        assert_items((void *)few[0], 32);
        assert_items((void *)many[0], 480);
        assert_room(ctx, 959);
        hirsel_core_limit_exit(ctx);
        assert_room(ctx, ROOM - 40 - 480);
        if (fallible)
            assert(!CALL(ctx, task_list_try_reserve, (uint64_t)many, 8, 1, 8, 4, (uint64_t)refusal).value);
        else
            assert(!CALL(ctx, task_list_reserve, (uint64_t)many, 8, 1, 8, 4, 8).status);
        assert_items((void *)many[0], 480);
        assert_room(ctx, ROOM - 40 - 960);
        free_list(ctx, few);
        assert_room(ctx, ROOM - 960);
        free_list(ctx, many);
        assert_room(ctx, ROOM);
        hirsel_core_limit_exit(ctx);
        assert_room(ctx, ROOT);
    }

    // A limit is left while lists it paid for live on: released, grown and moved apart.
    assert(hirsel_core_limit_enter(ctx, 80 + 88 + 400).pointer);
    uint64_t *kept = full_list(ctx, 8, 10, 8), *grown = full_list(ctx, 8, 11, 8);
    uint64_t *moved = full_list(ctx, 8, 50, 8);
    assert_room(ctx, 0);
    moved[1] = 40;
    // Moving the items apart keeps the room the list was charged for, so it never needs more.
    raised.count = 0;
    assert(!CALL(ctx, task_list_detach, (uint64_t)moved, 8, 8, 8).status && !raised.count);
    assert_unpaid(moved);
    assert(!one_block(moved) && moved[1] == 40 && moved[2] == 50 && moved[3] == 400);
    assert_items((void *)moved[0], 320);
    assert_room(ctx, 0);
    const uint64_t data = moved[0];
    assert(!CALL(ctx, task_list_detach, (uint64_t)moved, 8, 8, 8).status && moved[0] == data);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, ROOT - 80 - 88 - 400);
    free_list(ctx, kept);
    assert_room(ctx, ROOT - 88 - 400);
    assert(!CALL(ctx, task_list_reserve, (uint64_t)grown, 8, 1, 8, 4, 8).status);
    assert_room(ctx, ROOT - 176 - 400);
    moved[0] = 0;
    hirsel_core_free_value(ctx, (void *)data, 400);
    assert_room(ctx, ROOT - 176);
    free_list(ctx, moved);
    free_list(ctx, grown);
    assert_room(ctx, ROOT);

    // A crossing adopts a block only if it is the one list_reserve makes for that capacity.
    uint64_t *plain = (uint64_t *)CALL(ctx, task_list_new, 0).value;
    assert(!CALL(ctx, task_list_reserve, (uint64_t)plain, 8, 50, 8, 0, 8).status);
    moved = full_list(ctx, 8, 50, 8);
    assert(one_block(moved));
    assert(!CALL(ctx, task_list_detach, (uint64_t)moved, 8, 8, 8).status);
    const uint64_t *want = (uint64_t *)plain[0], *got = (uint64_t *)moved[0];
    assert(got[-3] == want[-3] && got[-2] == want[-2] && got[-1] == want[-1] && got[-1]);
    free_list(ctx, plain);
    free_list(ctx, moved);

    // Bit 32 beside the alignment asks for items that read as zero, whatever the block held before.
    for (uint64_t size = 262144; size <= 786432; size += 262144) {
        uint64_t *old = full_list(ctx, 1, size, 1);
        free_list(ctx, old);
        Answer made = CALL(ctx, task_list_one_block, 1, size, 1, (1UL << 32) + 8);
        uint64_t *clear = (uint64_t *)made.value;
        assert(!made.status && !one_block(clear));
        assert(clear[1] == size && clear[2] == size && clear[3] == size);
        for (uint64_t i = 0; i < size; ++i) assert(!((unsigned char *)clear[0])[i]);
        assert_room(ctx, ROOT - size);
        free_list(ctx, clear);
        assert_room(ctx, ROOT);
    }
    raised.count = 0;
    assert(CALL(ctx, task_list_one_block, 1, ROOT + 8, 1, (1UL << 32) + 8).status == 255);
    assert(raised.count == 1 && raised.requested == ROOT + 8 && raised.available == ROOT);

    uint64_t *empty = full_list(ctx, 8, 4, 8);
    empty[1] = 0;
    assert(!CALL(ctx, task_list_detach, (uint64_t)empty, 8, 8, 8).status);
    assert(!one_block(empty) && empty[2] == 4 && empty[3] == 32);
    assert_unpaid(empty);
    assert_room(ctx, ROOT - 32);
    free_list(ctx, empty);
    assert_room(ctx, ROOT);

    // Without memory for the move the list stays as it was, and the caller hears of it.
    uint64_t *stuck = full_list(ctx, 8, 9, 8);
    no_memory = true;
    raised.count = 0;
    assert(CALL(ctx, task_list_detach, (uint64_t)stuck, 8, 8, 8).status == 255 && raised.count == 1);
    no_memory = false;
    assert(one_block(stuck) && stuck[1] == 9 && stuck[2] == 9 && stuck[3] == 72);
    assert_items((void *)stuck[0], 72);
    assert_room(ctx, ROOT - 72);
    free_list(ctx, stuck);
    assert_room(ctx, ROOT);

    // The kernel's own growth, which adapters use to answer into a program's list.
    uint64_t *reply = full_list(ctx, 1, 101, 1);
    assert(hirsel_core_grow_small_bytes(ctx, reply, 300, 304, 101, 104).pointer);
    assert(!one_block(reply) && reply[2] == 300);
    assert_unpaid(reply);
    assert_items((void *)reply[0], 101);
    assert_room(ctx, ROOT - 304);
    reply[3] = 304;
    free_list(ctx, reply);
    assert_room(ctx, ROOT);

    uint64_t *sent = full_list(ctx, 8, 30, 8);
    pthread_t worker;
    assert(!pthread_create(&worker, NULL, free_list_elsewhere, sent));
    assert(!pthread_join(worker, NULL));
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, ROOT);
    hirsel_core_context_free(ctx);
}
#endif

// FAIL-16: an isolation takes 32 bytes from the open limit. Leaving it returns them, and causes it
// catches keep them until they are dropped, even past the limit. Each level catches its own causes.
static void verify_isolations(Context *ctx) {
    enum { DEPTH = 3, COST = 32 };
    uint64_t records[DEPTH][4];
    const uint64_t room = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
    for (unsigned fails = 0; fails < 1u << DEPTH; ++fails) {
        // A caller's frame holds what ran there before.
        memset(records, 0xa5, sizeof records);
        for (uint64_t i = 0; i < DEPTH; ++i) {
            assert(hirsel_core_isolate_enter(ctx, records[i]).entered);
            assert_room(ctx, room - COST * (i + 1));
            if (fails >> i & 1) hirsel_core_raise_builtin(ctx, 1, 10 * i + 1);
        }
        for (uint64_t i = DEPTH; i-- > 0;) {
            if (fails >> i & 1) {
                hirsel_core_raise_builtin(ctx, 1, 10 * i + 2);
                HirselCoreIsolateCatch caught = hirsel_core_isolate_catch(ctx);
                const HirselCoreCauseCell *second = hirsel_core_cause_next(caught.causes);
                assert(!caught.status && second && !hirsel_core_cause_next(second));
                assert(((const uint64_t *)hirsel_core_cause_value(caught.causes))[3] == 10 * i + 1);
                assert(((const uint64_t *)hirsel_core_cause_value(second))[3] == 10 * i + 2);
                assert_room(ctx, room - COST * (i + 1));
                hirsel_core_causes_drop(caught.causes);
            } else {
                hirsel_core_isolate_leave(ctx);
            }
            assert_room(ctx, room - COST * i);
        }
        assert(!hirsel_core_causes_take(ctx));
    }
    // Causes that already hold a charge leave the next level's to be returned.
    assert(hirsel_core_isolate_enter(ctx, records[0]).entered);
    assert(hirsel_core_isolate_enter(ctx, records[1]).entered);
    hirsel_core_raise_builtin(ctx, 1, 7);
    HirselCoreCauseCell *again = hirsel_core_isolate_catch(ctx).causes;
    hirsel_core_fail_causes(ctx, again);
    assert(hirsel_core_isolate_catch(ctx).causes == again);
    assert_room(ctx, room - COST);
    hirsel_core_causes_drop(again);
    assert_room(ctx, room);
    for (uint64_t limit = COST - 1; limit <= COST; ++limit) {
        // The limit holds one isolation, and then one byte too few or just enough for another.
        assert(hirsel_core_limit_enter(ctx, COST + limit).pointer);
        assert(hirsel_core_isolate_enter(ctx, records[0]).entered);
        HirselCoreIsolateEnter inner = hirsel_core_isolate_enter(ctx, records[1]);
        assert(inner.entered == (limit == COST));
        if (inner.entered) {
            assert_room(ctx, 0);
            hirsel_core_isolate_leave(ctx);
        } else {
            assert(inner.available == limit);
        }
        assert_room(ctx, limit);
        hirsel_core_raise_builtin(ctx, 1, 7);
        HirselCoreIsolateCatch caught = hirsel_core_isolate_catch(ctx);
        assert(!caught.status && caught.causes && !hirsel_core_cause_next(caught.causes));
        hirsel_core_limit_exit(ctx);
        assert_room(ctx, room - COST);
        hirsel_core_causes_drop(caught.causes);
        assert_room(ctx, room);
    }
}

#ifndef NO_EMITTERS
// Before a unit opens the narrower slabs it must still be able to reuse a small
// block, even across a limit. Its neighbour stays live through both handovers.
static void verify_first_slab_reuse(void) {
    const size_t sizes[] = {32, 33, 96, 97, 224, 225, 512};
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        size_t n = sizes[i];
        Context *ctx = block_context(1024);
        hirsel_core_task_bind(ctx);
        uint64_t *held = stamped(ctx, 224, 0x1234);
        void *first = hirsel_core_alloc(ctx, NULL, n, 32, 17, false, 0).pointer;
        assert(first && hirsel_core_limit_enter(ctx, 41).pointer);
        assert(hirsel_core_free_small(ctx, first, 17));
        assert_room(ctx, 41);
        assert(!hirsel_core_alloc_small(ctx, n, 42));
        void *dirty = hirsel_core_alloc_dirty(ctx, NULL, n, 32, 41, false, 0).pointer;
        assert(dirty == first);
        memset(dirty, 0xa5, n);
        assert_room(ctx, 0);
        hirsel_core_limit_exit(ctx);
        assert_room(ctx, 1024 - 224 - 41);
        assert(hirsel_core_free_small(ctx, dirty, 41));
        assert_room(ctx, 1024 - 224);
        unsigned char *clean = hirsel_core_alloc_small(ctx, n, 0);
        assert(clean == first);
        for (size_t k = 0; k < n; ++k) assert(!clean[k]);
        hirsel_core_free(clean, 0);
        free_stamped(held, 224, 0x1234);
        assert_room(ctx, 1024);
        hirsel_core_context_free(ctx);
    }
}
#endif

#ifdef __x86_64__
enum { HALF = 40 };
static void *halves[2][HALF];
static atomic_int arrived;

static void release_when_both(Context *ctx, void **half) {
    atomic_fetch_add(&arrived, 1);
    while (atomic_load(&arrived) < 2) {}
    for (int i = 0; i < HALF; ++i)
        if (ctx) release(ctx, half[i]);
        else hirsel_core_free(half[i], SIZE);
}

static void *release_other_half(void *arg) {
    release_when_both(NULL, arg);
    return NULL;
}

// The task and a thread without one return the blocks of two ended limits at once. Whoever
// brings the last bytes ends the limit. One that never ended would keep its slab.
static void verify_limits_end_once(void) {
    for (int round = 0; round < 300; ++round) {
        Context *ctx = block_context(1UL << 16);
        hirsel_core_task_bind(ctx);
        for (int k = 0; k < 2; ++k) {
            assert(hirsel_core_limit_enter(ctx, HALF * SIZE).pointer);
            for (int i = k; i < 2 * HALF; i += 2) halves[i / HALF][i % HALF] = allocate(ctx);
            hirsel_core_limit_exit(ctx);
        }
        void *low = halves[0][0];
        mark_block(low);
        pthread_t t;
        atomic_store(&arrived, 0);
        assert(!pthread_create(&t, NULL, release_other_half, halves[1]));
        release_when_both(ctx, halves[0]);
        assert(!pthread_join(t, NULL));
        hirsel_core_refunds_drain(ctx);
        assert_room(ctx, 1UL << 16);
        hirsel_core_context_free(ctx);
        assert(!block_held(low));
    }
}
#endif

static uint8_t blocks_in_a_run(Context *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    assert(config && out);
    observed = false;
#ifndef NO_EMITTERS
    verify_first_slab_reuse();
#endif
    verify_blocks();
#ifdef __x86_64__
    verify_limits_end_once();
#endif
    hirsel_core_task_bind(ctx);
    Allocation probe = hirsel_core_frame_admit(ctx, (1UL << 20) + 1, false);
    assert(!probe.pointer);
    verify_free_small_miss(ctx, probe.capacity.available, SHORT_PATH);
    verify_isolations(ctx);
#ifdef __x86_64__
    verify_one_block_lists();
    hirsel_core_task_bind(ctx);
#endif
    return 0;
}

static void verify_retained_rows(Context *ctx, size_t count) {
    uint64_t value[160][3] = {0}, rows[160][4] = {0};
    uint64_t room = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
    for (size_t i = 0; i < count; ++i) {
        rows[i][0] = i * sizeof *value;
        rows[i][2] = rows[i][3] = 1;
    }
    value[count - 1][0] = (uintptr_t)allocate(ctx);
    value[count - 1][1] = value[count - 1][2] = SIZE;
    const uint64_t cross[5] = {count * sizeof *value, (uintptr_t)rows, count};
    size_t size = 16 + count * sizeof *rows;
    void *stale = hirsel_core_alloc_dirty(ctx, NULL, size, 8, 1, false, 0).pointer;
    assert(stale);
    memset(stale, 0xa6, size);
    hirsel_core_free(stale, 1);
    uint64_t *node = hirsel_core_shared_new(ctx, value, cross, cross[0]).node;
    assert(node);
    uint64_t *retained = (uint64_t *)node[-1];
    assert(retained[0] == (uintptr_t)(retained + 2) && retained[1] == count);
    assert(!memcmp(retained + 2, rows, count * sizeof *rows));
    memset(rows, 0, sizeof rows);
    memset(value, 0, sizeof value);
    hirsel_core_shared_release(ctx, node);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, room);
}

#ifndef NO_EMITTERS
// The direct shell stores the block address two words before the count. No
// bytes from the previous owner may survive around the header and payload.
static void verify_shared_padding(Context *ctx, const unsigned char *value, size_t n) {
    const uint64_t cross[5] = {n};
    size_t size = n + (n <= 192 ? 32 : 80);
    void *stale = hirsel_core_alloc_dirty(ctx, NULL, size, 8, 1, false, 0).pointer;
    assert(stale);
    memset(stale, 0xa6, size);
    hirsel_core_free(stale, 1);
    uint64_t *node = hirsel_core_shared_new(ctx, value, cross, n + 40).node;
    assert(node && *node == 1 && !memcmp(node + 1, value, n));
    const unsigned char *base = (const unsigned char *)node[-2];
    const unsigned char *end = (const unsigned char *)(node + 1) + n;
    assert(base <= (const unsigned char *)(node - 2) && end <= base + size);
    for (const unsigned char *p = base; p < (const unsigned char *)(node - 2); ++p) assert(!*p);
    for (const unsigned char *p = end; p < base + size; ++p) assert(!*p);
    hirsel_core_shared_release(ctx, node);
}
#endif

// Readers load a Shared node's payload while other cores count its shares, so no line that a
// count is on may hold payload, of its own node or of a neighbour.
static uint8_t counts_leave_payload_lines(Context *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    (void)config, (void)out;
    verify_retained_rows(ctx, 1);
    verify_retained_rows(ctx, 64);
    verify_retained_rows(ctx, 160);
    enum { LINE = 64, EACH = 9 };
    static const uint64_t sizes[] = {8, 16, 24, 64, 72, 80, 88, 192, 193, 200, 480, 488, 3000, 4096, 5000};
    enum { KINDS = sizeof sizes / sizeof *sizes };
    static unsigned char value[5000];
    static uint64_t *nodes[KINDS][EACH];
    for (size_t i = 0; i < sizeof value; ++i) value[i] = (unsigned char)(i * 7 + 1);
    uint64_t room = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
#ifndef NO_EMITTERS
    for (size_t k = 0; k < KINDS; ++k) verify_shared_padding(ctx, value, sizes[k]);
    hirsel_core_refunds_drain(ctx);
    const uint64_t cross[5] = {193};
    HirselCoreSharedNew refused = hirsel_core_shared_new(ctx, NULL, cross, room + 1);
    assert(!refused.node && refused.available == room);
    assert_room(ctx, room);
#endif
    uint64_t charged = 0;
    for (int n = 0; n < EACH; ++n) {
        for (size_t k = 0; k < KINDS; ++k) {
            const uint64_t cross[5] = {sizes[k]};
            nodes[k][n] = hirsel_core_shared_new(ctx, value, cross, sizes[k] + 40).node;
            assert(nodes[k][n]);
            charged += sizes[k] + 40;
        }
    }
    assert(hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available == room - charged);
    for (size_t k = 0; k < KINDS * EACH; ++k) {
        uint64_t *node = nodes[k / EACH][k % EACH];
        assert(*node == 1 && hirsel_core_shared_share(node) == node && *node == 2);
        uintptr_t line = (uintptr_t)node / LINE;
        for (size_t j = 0; j < KINDS * EACH; ++j) {
            uintptr_t payload = (uintptr_t)(nodes[j / EACH][j % EACH] + 1);
            assert(line < payload / LINE || line > (payload + sizes[j / EACH] - 1) / LINE);
        }
    }
    for (size_t k = 0; k < KINDS * EACH; ++k) {
        uint64_t *node = nodes[k / EACH][k % EACH];
        assert(!memcmp(node + 1, value, sizes[k / EACH]));
        hirsel_core_shared_release(ctx, node);
        assert(*node == 1);
        hirsel_core_shared_release(ctx, node);
    }
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available == room);
    return 0;
}

// A Latest root counts its reads in the word of its node and moves half of them to the node at
// every 32768th. Whatever their number, the version must live until its last share goes, both
// when a publish replaces it and when the root ends.
typedef struct { uint64_t refs, stamp, check; } Version;
enum { CARRY = 32768, READERS = 4, SWAPS = 48 };
static uint64_t versions_freed, reads_made, readers_stop;
static HirselCoreLatest *latest;

static Version *version_new(Context *ctx, uint64_t stamp) {
    Version *v = hirsel_core_alloc(ctx, NULL, sizeof *v, 8, sizeof *v, false, 0).pointer;
    assert(v);
    *v = (Version){1, stamp, ~stamp};
    return v;
}

static void version_free(Version *v) {
    v->check = v->stamp;
    __atomic_fetch_add(&versions_freed, 1, __ATOMIC_RELAXED);
    hirsel_core_free(v, sizeof *v);
}

static bool version_clean(Context *ctx, void *slot, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx, (void)cursor, (void)work;
    Version *v = *(Version **)slot;
    if (hirsel_core_arc_decrement_for_replay(v)) version_free(v);
    return true;
}

static bool root_clean(Context *ctx, void *slot, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx;
    if ((*cursor)++) return true;
    return !hirsel_core_latest_release(*(HirselCoreLatest **)slot, work, 0);
}

static void *read_versions(void *unused) {
    while (!__atomic_load_n(&readers_stop, __ATOMIC_RELAXED)) {
        Version *v = hirsel_core_latest_read(latest);
        assert(v->stamp == ~v->check);
        __atomic_fetch_add(&reads_made, 1, __ATOMIC_RELAXED);
        if (hirsel_core_arc_decrement_for_replay(v)) version_free(v);
    }
    return unused;
}

static uint8_t latest_versions_outlive_their_reads(Context *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    (void)config, (void)out;
    static const uint64_t counts[] = {0, 1, CARRY, CARRY + 1, 2 * CARRY, 2 * CARRY + 1, 4 * CARRY + 1};
    enum { KINDS = sizeof counts / sizeof *counts };
    uint64_t room = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
    for (size_t k = 0; k < 3 * KINDS; ++k) {
        uint64_t reads = counts[k / 3], freed = versions_freed;
        Version *v = version_new(ctx, k);
        latest = hirsel_core_latest_new(ctx, v, version_clean).latest;
        for (uint64_t i = 0; i < reads; ++i) assert(hirsel_core_latest_read(latest) == v);
        if (k % 3 == 0) hirsel_core_latest_publish(ctx, latest, version_new(ctx, ~k));
        if (k % 3 != 2) {
            hirsel_core_latest_drop(ctx, latest);
        } else {
            const HirselCoreFixedDescriptor desc = {root_clean, 16, 0};
            HirselCoreLatest **holder = hirsel_core_alloc(ctx, NULL, 16, 8, 16, false, 0).pointer;
            *holder = latest;
            assert(!hirsel_core_release(ctx, holder, &desc, 0));
        }
        assert(versions_freed == freed + (k % 3 == 0) + !reads);
        for (uint64_t i = 1; i <= reads; ++i) assert(hirsel_core_arc_decrement_for_replay(v) == (i == reads));
        if (reads) version_free(v);
        hirsel_core_refunds_drain(ctx);
        assert(hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available == room);
    }

    // Publishes land around the read that carries. Every other one puts the same version back.
    pthread_t readers[READERS];
    versions_freed = 0;
    latest = hirsel_core_latest_new(ctx, version_new(ctx, 0), version_clean).latest;
    for (int i = 0; i < READERS; ++i) assert(!pthread_create(&readers[i], NULL, read_versions, NULL));
    for (uint64_t i = 1; i <= SWAPS; ++i) {
        uint64_t next = __atomic_load_n(&reads_made, __ATOMIC_RELAXED) + CARRY - 4 + i % 8;
        while (__atomic_load_n(&reads_made, __ATOMIC_RELAXED) < next) {}
        for (int n = 0; n < 64; ++n)
            hirsel_core_latest_publish(ctx, latest, n % 2 ? hirsel_core_latest_read(latest) : (void *)version_new(ctx, i));
    }
    __atomic_store_n(&readers_stop, 1, __ATOMIC_RELAXED);
    for (int i = 0; i < READERS; ++i) assert(!pthread_join(readers[i], NULL));
    hirsel_core_latest_drop(ctx, latest);
    assert(versions_freed == 1 + SWAPS * 32);
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available == room);
    return 0;
}

// Counts below come from single steps, which ThreadSanitizer's own handling would add to.
#if defined __x86_64__ && !defined NO_EMITTERS && !defined __SANITIZE_THREAD__
#define COUNTS_ATOMICS
static volatile size_t atomics;

// An int3 turns the trap flag over. While it is up, this runs before each instruction and
// counts those that take a line from the other cores: a lock prefix or an exchange with memory.
static void step(int signal, siginfo_t *info, void *context) {
    (void)signal;
    greg_t *regs = ((ucontext_t *)context)->uc_mcontext.gregs;
    if (info->si_code != TRAP_TRACE) { regs[REG_EFL] ^= 0x100; return; }
    const unsigned char *at = (const unsigned char *)regs[REG_RIP];
    bool lock = false;
    for (; *at == 0xf0 || *at == 0x66 || (*at & 0xfe) == 0x64 || (*at & 0xfe) == 0xf2; ++at) lock |= *at == 0xf0;
    if (*at >> 4 == 4) ++at;
    if (lock || ((*at & 0xfe) == 0x86 && at[1] < 0xc0)) ++atomics;
}

// Blocks of SIZE bytes in batches that span full slabs, whose returns are the dearest.
enum { TOGETHER = 160, UNPAID = 3 * TOGETHER };
struct Release { uint64_t *node; size_t atomics; };

static void *release_node(void *arg) {
    struct Release *r = arg;
    Context *ctx = block_context(65536);
    hirsel_core_task_bind(ctx);
    hirsel_core_free(allocate(ctx), SIZE);
    atomics = 0;
    __asm__ volatile("int3");
    hirsel_core_shared_release(ctx, r->node);
    __asm__ volatile("int3");
    r->atomics = atomics;
    hirsel_core_context_free(ctx);
    return NULL;
}

static void *batch_ends[2];

// Blocks that go back together share their atomic instructions, whether another unit drops the
// value that owns them or their own unit drops blocks that nobody pays for. Each payer still
// gets exactly what its blocks cost.
static uint8_t batches_share_their_atomics(Context *ctx, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    (void)config, (void)out;
    enum { LIMIT = 1UL << 16 };
    struct sigaction count = {.sa_sigaction = step, .sa_flags = SA_SIGINFO}, before;
    assert(!sigaction(SIGTRAP, &count, &before));
    uint64_t room = hirsel_core_frame_admit(ctx, UINT64_MAX, false).capacity.available;
    static uint64_t value[TOGETHER][3], rows[TOGETHER][4];
    for (size_t i = 0; i < TOGETHER; ++i) {
        if (i == TOGETHER / 2) assert(hirsel_core_limit_enter(ctx, LIMIT).pointer);
        value[i][0] = (uintptr_t)allocate(ctx);
        value[i][1] = value[i][2] = SIZE;
        rows[i][0] = i * sizeof *value;
        rows[i][3] = 1;
    }
    batch_ends[0] = (void *)value[0][0];
    batch_ends[1] = (void *)value[TOGETHER - 1][0];
    mark_block(batch_ends[0]);
    mark_block(batch_ends[1]);
    const uint64_t cross[5] = {sizeof value, (uintptr_t)rows, TOGETHER};
    struct Release r = {hirsel_core_shared_new(ctx, value, cross, sizeof value).node, 0};
    assert(r.node);
    pthread_t thread;
    assert(!pthread_create(&thread, NULL, release_node, &r));
    assert(!pthread_join(thread, NULL));
    if (r.atomics * 2 >= TOGETHER)
        fprintf(stderr, "%zu atomics return %d blocks to another unit\n", r.atomics, TOGETHER);
    assert(r.atomics && r.atomics * 2 < TOGETHER);
    hirsel_core_refunds_drain(ctx);
    assert_room(ctx, LIMIT);
    hirsel_core_limit_exit(ctx);
    assert_room(ctx, room);

    static void *unpaid[UNPAID];
    for (size_t i = 0; i < UNPAID; ++i) assert((unpaid[i] = hirsel_core_alloc_admitted(ctx, NULL, SIZE, 8, 0)));
    atomics = 0;
    __asm__ volatile("int3");
    for (size_t i = 0; i < TOGETHER; ++i)
        if (!hirsel_core_free_small(ctx, unpaid[i], 0)) hirsel_core_free_miss(ctx, unpaid[i], 0);
    __asm__ volatile("int3");
    if (atomics * 2 >= TOGETHER)
        fprintf(stderr, "%zu atomics return %d unpaid blocks to their unit\n", atomics, TOGETHER);
    assert(atomics * 2 < TOGETHER);
    for (size_t i = TOGETHER; i < UNPAID; ++i) hirsel_core_free(unpaid[i], 0);
    assert_room(ctx, room);
    assert(!sigaction(SIGTRAP, &before, NULL));
    return 0;
}
#endif

int main(int argc, char **argv) {
#if defined __x86_64__ && !defined NO_EMITTERS
    if (argc == 2 && !strcmp(argv[1], "--growth")) {
        link_list_routines();
        verify_task_list_growth_copies();
        verify_growth_zeroes_unwritten_tail();
        verify_large_growth();
        puts("list growth, remap, fallback, clearing and refusal passed");
        return 0;
    }
#endif
    bool memory = argc == 2 && !strcmp(argv[1], "--memory");
    if (argc == 2 && !memory) {
        uint64_t count = UINT64_MAX;
        hirsel_core_share(&count, !strcmp(argv[1], "atomic"));
        return 1;
    }
    verify_alloc_observer(memory);
    verify_grant_refunds();
    verify_drain_reentrant_and_failure();
    verify_blocks();
    verify_dirty_list_storage();
    verify_growth_zeroes_unwritten_tail();
#ifdef __x86_64__
    link_list_routines();
    verify_one_block_lists();
    verify_task_list_growth_copies();
#ifndef NO_EMITTERS
    verify_large_growth();
#endif
#endif
    for (int atomic = 0; atomic <= 1; ++atomic) {
        uint64_t count = 0;
        hirsel_core_counted_init(&count, atomic);
        assert(count == 1 && hirsel_core_try_unwrap(&count, atomic));
        hirsel_core_share(&count, atomic);
        assert(count == 2 && !hirsel_core_try_unwrap(&count, atomic));
    }
    HirselCoreOsConfig input = {.root_limit = 1UL << 20};
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, exercise));
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, blocks_in_a_run));
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, counts_leave_payload_lines));
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, latest_versions_outlive_their_reads));
#ifdef COUNTS_ATOMICS
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, batches_share_their_atomics));
    assert(!block_held(batch_ends[0]) && !block_held(batch_ends[1]));
#endif
    Context *ctx = hirsel_core_context_new(4096);
    hirsel_core_task_bind(ctx);
    verify_isolations(ctx);
    void *last = allocate(ctx);
#ifdef __x86_64__
    mark_block(last);
#endif
    hirsel_core_context_free(ctx);
    assert(*(unsigned char *)last == 0x55);
    hirsel_core_free(last, SIZE);
#ifdef __x86_64__
    assert(!block_held(last));
#endif
    puts("counts, exhaustion, remote refunds and slab retirement passed");
}

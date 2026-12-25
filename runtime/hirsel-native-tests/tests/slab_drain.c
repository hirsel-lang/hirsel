#define _GNU_SOURCE
#include "../../include/hirsel_core_rt.h"
#include "../../hirsel-direct-shells/tests/held.c"
#include <pthread.h>
#include <stdlib.h>

typedef HirselCoreContext Context;
typedef struct Node {
    struct Node *child;
    size_t depth;
} Node;

enum { ROOM = 1 << 22, DEEP = 4097, INLINE_FRAMES = 8 };
static uintptr_t stack_low, stack_high, first_cursor;
static size_t entered, remaining;
static void *held[2 * DEEP];
static size_t held_count;

static void remember(void *p) {
    if (held_count && held_page(held[held_count - 1]) == held_page(p)) return;
    assert(held_count < 2 * DEEP);
    held[held_count++] = p;
    mark_held(p);
}

static bool clean(Context *ctx, void *data, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx;
    Node *node = data;
    uintptr_t at = (uintptr_t)cursor;
    bool on_stack = stack_low <= at && at < stack_high;
    assert(on_stack == (node->depth <= INLINE_FRAMES));
    if (!*cursor) {
        assert(node->depth == ++entered);
        if (entered == 1) first_cursor = at;
        if (on_stack) assert(at == first_cursor + (entered - 1) * 48);
        else remember(cursor);
        *cursor = entered;
        if (node->child) {
            if (entered % 2 == 0) {
                static const HirselCoreFixedDescriptor desc = {clean, sizeof(Node), 0};
                hirsel_core_release_buffer_enqueue(work, node->child, 0, NULL, NULL, 0);
                ((uintptr_t *)work)[2] = (uintptr_t)&desc;
            } else {
                hirsel_core_release_buffer_enqueue(work, node->child, sizeof(Node), node->child, clean, 0);
            }
            return false;
        }
    }
    assert(*cursor == node->depth && node->depth == remaining);
    --remaining;
    return true;
}

static void chain(size_t depth) {
    Context *ctx = hirsel_core_context_new(ROOM);
    hirsel_core_task_bind(ctx);
    Node *head = NULL;
    for (size_t i = depth; i; --i) {
        Node *node = hirsel_core_alloc(ctx, NULL, sizeof(Node), 8, sizeof(Node), false, 0).pointer;
        assert(node);
        remember(node);
        *node = (Node){head, i};
        head = node;
    }
    entered = 0;
    remaining = depth;
    assert(!hirsel_core_release_buffer(ctx, head, sizeof(Node), head, clean, 0));
    assert(entered == depth && remaining == 0);
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, ROOM, false).pointer);
    hirsel_core_frame_refund(ctx, ROOM);
    hirsel_core_context_free(ctx);
    while (held_count) assert(!still_held(held[--held_count]));
}

#ifndef NO_EMITTERS
enum { OBSERVER = 152, FULL = 63, SIZE = 224, ROUNDS = 12 };
enum { HEADER_WORDS = 4, OWNER = 5, INBOX = 12 };

static Context *bind_child(Context *parent) {
    Context *ctx = hirsel_core_context_new(ROOM);
    memcpy((char *)ctx + OBSERVER, (char *)parent + OBSERVER, sizeof(uintptr_t));
    hirsel_core_task_bind(ctx);
    return ctx;
}

static void *remote(void *data) {
    void **slots = data;
    for (size_t i = 1; i < FULL; ++i) hirsel_core_free(slots[i], 0);
    hirsel_core_free(slots[FULL + 1], 0);
    return NULL;
}

static uint8_t reuse(Context *root, const HirselCoreProcessConfig *config, HirselCoreMainResult *out) {
    assert(config && out);
    unsigned hits = 0;
    for (unsigned round = 0; round < ROUNDS; ++round) {
        Context *old = bind_child(root);
        uintptr_t address = (uintptr_t)old;
        void *slots[FULL + 2];
        for (size_t i = 0; i < FULL + 2; ++i) {
            slots[i] = hirsel_core_alloc(old, NULL, SIZE, 8, 0, false, 0).pointer;
            assert(slots[i]);
            memset(slots[i], 0x55, SIZE);
        }
        mark_held(slots[0]);
        mark_held(slots[FULL]);
        pthread_t thread;
        unsigned timing = round % 3;
        if (timing != 2) assert(!pthread_create(&thread, NULL, remote, slots));
        if (timing == 0) assert(!pthread_join(thread, NULL));
        hirsel_core_context_free(old);
        Context *next = bind_child(root);
        hits += (uintptr_t)next == address;
        if (timing == 2) assert(!pthread_create(&thread, NULL, remote, slots));
        if (timing != 0) assert(!pthread_join(thread, NULL));
        void *warm = hirsel_core_alloc(next, NULL, SIZE, 8, 0, false, 0).pointer;
        assert(warm);
        bool fast = hirsel_core_free_small(next, warm, 0);
        assert(fast == !*(uintptr_t *)((char *)root + OBSERVER));
        if (!fast) hirsel_core_free_miss(next, warm, 0);
        for (size_t i = 0; i <= FULL; i += FULL) {
            void *p = slots[i];
            uint64_t *slab = ((uint64_t **)p)[-HEADER_WORDS];
            assert(__atomic_load_n(&slab[OWNER], __ATOMIC_ACQUIRE) == 0);
            assert(__atomic_load_n(&slab[INBOX], __ATOMIC_ACQUIRE) == 1);
            assert(!hirsel_core_free_small(next, p, 0));
            if (round % 2) hirsel_core_free_miss(next, p, 0);
            else hirsel_core_free(p, 0);
        }
        hirsel_core_context_free(next);
        assert(!still_held(slots[0]) && !still_held(slots[FULL]));
    }
    assert(hits);
    hirsel_core_task_bind(root);
    return 0;
}

static size_t counter(const char *report, size_t len, const char *name) {
    const char *key = memmem(report, len, name, strlen(name));
    assert(key);
    const char *p = key + strlen(name);
    assert(p < report + len && *p >= '0' && *p <= '9');
    return strtoull(p, NULL, 10);
}

static void retirement(bool observed) {
    HirselCoreOsConfig input = {.root_limit = ROOM, .grant_mask = (uint64_t)observed << 63};
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, reuse));
    size_t len;
    const char *report = (const char *)hirsel_core_memory_report(&len);
    assert(report && len);
    size_t opened = counter(report, len, "\"slab_opens\":");
    assert(opened == counter(report, len, "\"slab_closes\":"));
    if (observed) assert(opened >= 3 * ROUNDS);
    else assert(opened == 0);
}
#endif

int main(void) {
    pthread_attr_t attr;
    void *base;
    size_t size;
    assert(!pthread_getattr_np(pthread_self(), &attr));
    assert(!pthread_attr_getstack(&attr, &base, &size));
    assert(!pthread_attr_destroy(&attr));
    stack_low = (uintptr_t)base;
    stack_high = stack_low + size;
    for (size_t i = 1; i <= INLINE_FRAMES + 2; ++i) chain(i);
    chain(DEEP);
#ifndef NO_EMITTERS
    retirement(false);
    retirement(true);
#endif
    puts("inline and spilled drop order, refunds and mapping retirement passed");
}

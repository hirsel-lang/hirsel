#include <assert.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

#ifdef NDEBUG
#error assertions required
#endif

struct context {
    uint64_t current, events;
    unsigned char reserved[144];
    const void *run;
    uint64_t floor;
    atomic_uchar requested;
    unsigned char padding[7];
    uint64_t shield, finalizing;
};

_Static_assert(offsetof(struct context, events) == 8 && offsetof(struct context, run) == 160 &&
               offsetof(struct context, requested) == 176 && offsetof(struct context, shield) == 184 &&
               offsetof(struct context, finalizing) == 192 && sizeof(struct context) == 200, "context prefix");

extern uintptr_t hirsel_kernel_sched_events(const struct context *);
extern const void *hirsel_kernel_sched_run(const struct context *);
extern unsigned char hirsel_kernel_sched_requested(const struct context *);
extern uint64_t hirsel_kernel_sched_shield(const struct context *);
extern uint64_t hirsel_kernel_sched_finalizing(const struct context *);

typedef uint64_t advance(_Atomic uint64_t *);
extern advance hirsel_kernel_sched_next_token, hirsel_kernel_sched_next_identity;

enum { THREADS = 4, ALLOWED = 4096 };
static atomic_uchar seen[ALLOWED];
static _Atomic uint64_t counter;
static uint64_t first;
static advance *issue;

static void *race(void *unused) {
    (void)unused;
    for (;;) {
        uint64_t value = issue(&counter);
        if (!value) return NULL;
        assert(value >= first && value - first < ALLOWED);
        assert(!atomic_exchange(&seen[value - first], 1));
    }
}

static void exhaust(advance *next, uint64_t limit) {
    issue = next;
    counter = 0;
    assert(!issue(&counter) && !counter);
    counter = 1;
    assert(issue(&counter) == 1 && counter == 2);
    counter = UINT64_MAX;
    assert(!issue(&counter) && counter == UINT64_MAX);
    first = limit - ALLOWED;
    counter = first;
    pthread_t workers[THREADS];
    for (int i = 0; i < THREADS; ++i) assert(!pthread_create(&workers[i], NULL, race, NULL));
    for (int i = 0; i < THREADS; ++i) assert(!pthread_join(workers[i], NULL));
    assert(counter == limit && !issue(&counter) && counter == limit);
    for (int i = 0; i < ALLOWED; ++i) assert(atomic_exchange(&seen[i], 0) == 1);
}

int main(void) {
    _Alignas(64) struct context ctx;
    memset(&ctx, 0xa5, sizeof ctx);
    ctx.events = 0;
    ctx.run = NULL;
    atomic_init(&ctx.requested, 0);
    ctx.shield = 0x1234567887654321;
    ctx.finalizing = 0xabcdef0123456789;
    assert(!hirsel_kernel_sched_events(&ctx) && !hirsel_kernel_sched_run(&ctx));
    assert(!hirsel_kernel_sched_requested(&ctx));
    ctx.events = (uintptr_t)&ctx;
    ctx.run = &ctx.floor;
    atomic_store_explicit(&ctx.requested, 1, memory_order_release);
    assert(hirsel_kernel_sched_events(&ctx) == (uintptr_t)&ctx);
    assert(hirsel_kernel_sched_run(&ctx) == &ctx.floor);
    assert(hirsel_kernel_sched_requested(&ctx) == 1);
    assert(hirsel_kernel_sched_shield(&ctx) == ctx.shield);
    assert(hirsel_kernel_sched_finalizing(&ctx) == ctx.finalizing);
    exhaust(hirsel_kernel_sched_next_token, UINT64_C(1) << 43);
    exhaust(hirsel_kernel_sched_next_identity, UINT64_MAX);
}

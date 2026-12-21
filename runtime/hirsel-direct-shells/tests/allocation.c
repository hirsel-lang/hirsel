#define _GNU_SOURCE
#include "../../include/hirsel_core_rt.h"
#include <assert.h>
#include <errno.h>
#include <pthread.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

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
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2) {
        uint64_t count = UINT64_MAX;
        hirsel_core_share(&count, !strcmp(argv[1], "atomic"));
        return 1;
    }
    for (int atomic = 0; atomic <= 1; ++atomic) {
        uint64_t count = 0;
        hirsel_core_counted_init(&count, atomic);
        assert(count == 1 && hirsel_core_try_unwrap(&count, atomic));
        hirsel_core_share(&count, atomic);
        assert(count == 2 && !hirsel_core_try_unwrap(&count, atomic));
    }
    HirselCoreOsConfig input = {.root_limit = 1UL << 20};
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, exercise));
    Context *ctx = hirsel_core_context_new(4096);
    hirsel_core_task_bind(ctx);
    void *last = allocate(ctx);
    hirsel_core_context_free(ctx);
    assert(*(unsigned char *)last == 0x55);
    hirsel_core_free(last, SIZE);
#ifdef __x86_64__
    unsigned char vec;
    void *page = (void *)((uintptr_t)last & ~((uintptr_t)sysconf(_SC_PAGESIZE) - 1));
    assert(mincore(page, 1, &vec) == -1 && errno == ENOMEM);
#endif
    puts("counts, exhaustion, remote refunds and slab retirement passed");
}

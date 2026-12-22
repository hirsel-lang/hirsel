#define _GNU_SOURCE
#include "../../include/hirsel_core_rt.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/wait.h>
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

static void verify_alloc_observer(void) {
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
    assert(total > 8 && (total - 8) % 40 == 0);
    size_t count = (size_t)((total - 8) / 40);
    assert(count >= 4);
    assert(lseek(fd, 8, SEEK_SET) == 8);
    uint64_t *live = calloc(count, sizeof(uint64_t));
    assert(live);
    size_t live_n = 0;
    uint64_t prev_ts = 0;
    int saw_arena = 0, saw_heap = 0, saw_free = 0, saw_stack = 0;
    for (size_t i = 0; i < count; ++i) {
        uint64_t rec[5];
        assert(read(fd, rec, sizeof(rec)) == (ssize_t)sizeof(rec));
        uint64_t ts = rec[0], addr = rec[1], size = rec[2], cls = rec[3], pc = rec[4];
        assert(ts >= prev_ts && addr != 0);
        prev_ts = ts;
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
            live[found] = live[--live_n];
            saw_free++;
        } else {
            assert(pc != 0 && (cls == 1 || cls == 255));
            for (size_t j = 0; j < live_n; ++j) assert(live[j] != addr);
            live[live_n++] = addr;
            if (cls == 1 && size == 96) saw_arena++;
            if (cls == 255 && size == 300000) saw_heap++;
        }
    }
    assert(saw_arena >= 1 && saw_heap >= 1 && saw_free >= 2 + BLOCKS);
    (void)saw_stack;
    free(live);
    fclose(tmp);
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

static void verify_extended_bins_and_slabs(void) {
    Context *ctx = hirsel_core_context_new(32UL << 20);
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

    // 1. Slab classes: 96, 224, 574 (1024), 1024, 2048, 4096.
    const size_t slab_sizes[] = {96, 224, 574, 1024, 2048, 4096};
    for (size_t s = 0; s < sizeof(slab_sizes) / sizeof(slab_sizes[0]); ++s) {
        size_t n = slab_sizes[s];
        Allocation a = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(a.pointer && !((uintptr_t)a.pointer & 31));
        memset(a.pointer, 0xa5, n);
        void *first = a.pointer;
        hirsel_core_free(first, n);

        Allocation b = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(b.pointer == first);
        for (size_t k = 0; k < n; ++k) assert(((unsigned char *)b.pointer)[k] == 0);
        memset(b.pointer, 0x3c, n);

        // Remote free returns slot to slab inbox and drains on next alloc.
        struct RemoteFreeJob job = {b.pointer, n};
        pthread_t th;
        assert(!pthread_create(&th, NULL, free_one_remote, &job));
        assert(!pthread_join(th, NULL));
        hirsel_core_refunds_drain(ctx);

        Allocation c = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(c.pointer == first);
        for (size_t k = 0; k < n; ++k) assert(((unsigned char *)c.pointer)[k] == 0);
        hirsel_core_free(c.pointer, n);

        // Secret wipe-on-free on slab class.
        Allocation sec = hirsel_core_alloc_private_bytes(ctx, n, n, false);
        assert(sec.pointer && !((uintptr_t)sec.pointer & 31));
        memset(sec.pointer, 0x77, n);
        hirsel_core_free(sec.pointer, n);
    }
    for (size_t i = 0; i < HELD; ++i) {
        for (size_t k = 0; k < SMALL; ++k) assert(held[i][k] == i + 1);
        hirsel_core_free(held[i], SMALL);
    }

    // 2. Extended PageBin classes: 256 KiB, 512 KiB, 1 MiB, 2 MiB (+1 page slop).
    // Each bin caches at most 4 mappings; the 5th free must unmap immediately.
    const size_t bin_sizes[] = {262144, 524288, 1048576, 2097152};
    for (size_t b = 0; b < sizeof(bin_sizes) / sizeof(bin_sizes[0]); ++b) {
        size_t n = bin_sizes[b];
        void *ptrs[5];
        for (int i = 0; i < 5; ++i) {
            Allocation a = hirsel_core_alloc(ctx, NULL, n, 16, n, false, 0);
            assert(a.pointer && !((uintptr_t)a.pointer & 15));
            ((unsigned char *)a.pointer)[0] = 0x5a;
            ((unsigned char *)a.pointer)[n - 1] = 0x5a;
            ptrs[i] = a.pointer;
        }
        for (int i = 0; i < 5; ++i) hirsel_core_free(ptrs[i], n);
#ifdef __x86_64__
        unsigned char vec;
        void *evicted = (void *)((uintptr_t)ptrs[4] & ~((uintptr_t)sysconf(_SC_PAGESIZE) - 1));
        assert(mincore(evicted, 1, &vec) == -1 && errno == ENOMEM);
#endif
        void *reused[4];
        for (int i = 0; i < 4; ++i) {
            Allocation a = hirsel_core_alloc(ctx, NULL, n, 16, n, false, 0);
            assert(a.pointer);
            int matched = 0;
            for (int j = 0; j < 4; ++j) {
                if (a.pointer == ptrs[j]) { matched = 1; ptrs[j] = NULL; break; }
            }
            assert(matched);
            assert(((unsigned char *)a.pointer)[0] == 0);
            assert(((unsigned char *)a.pointer)[n - 1] == 0);
            reused[i] = a.pointer;
        }
        for (int i = 0; i < 4; ++i) hirsel_core_free(reused[i], n);

        // Private/secret mapping wipe-on-free + reuse.
        Allocation sec = hirsel_core_alloc_private_bytes(ctx, n, n, false);
        assert(sec.pointer);
        ((unsigned char *)sec.pointer)[0] = 0x99;
        ((unsigned char *)sec.pointer)[n - 1] = 0x99;
        hirsel_core_free(sec.pointer, n);
    }

    // Verify full charge refund (exact 32 MiB limit intact).
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, 32UL << 20, false).pointer);
    hirsel_core_frame_refund(ctx, 32UL << 20);
    hirsel_core_context_free(ctx);
}

int main(int argc, char **argv) {
    if (argc == 2) {
        uint64_t count = UINT64_MAX;
        hirsel_core_share(&count, !strcmp(argv[1], "atomic"));
        return 1;
    }
    verify_alloc_observer();
    verify_extended_bins_and_slabs();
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

#define _GNU_SOURCE
#include "../../include/hirsel_core_rt_tasks.h"
#include "../../include/hirsel_core_rt_host.h"
#include "../../include/hirsel_core_rt_direct.h"
#include <assert.h>
#include <errno.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>
#ifdef __linux__
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#endif

typedef HirselCoreContext Context;
typedef HirselCoreChannel Channel;
typedef uintptr_t Word;
extern Word hirsel_core_io_wait(Context *, Word, Word, Word, Word, Word, bool);
extern uint8_t hirsel_core_poll_cancel(Context *, Word);
extern uint8_t hirsel_core_work_steps(Context *, Word, Word, Word, Word);

static Word nanos(clockid_t clock) {
    struct timespec t;
    assert(!clock_gettime(clock, &t));
    return (Word)t.tv_sec * 1000000000 + t.tv_nsec;
}

static HirselCoreTask *spawn_limited(Context *ctx, HirselCoreTaskBody body, Word arg, Word limit) {
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, limit, &arg, body,
                                         (HirselCoreTaskLayout){word, word}, 0);
    assert(s.task && !s.status);
    return s.task;
}

static HirselCoreTask *spawn(Context *ctx, HirselCoreTaskBody body, Word arg) {
    return spawn_limited(ctx, body, arg, 262144);
}

static Word join(Context *ctx, HirselCoreTask *task) {
    Word result = 0;
    HirselCoreJoin j = hirsel_core_join(ctx, task, &result, 0);
    assert(!j.kind && !j.status && !j.causes);
    return result;
}

// One task's 16 MiB, and room above it for the frames of its joiners.
enum { Stack = 17 << 20, Guard = 65536 };

static Word guard_for(Word stack, Word guard) {
    FILE *maps = fopen("/proc/self/maps", "r");
    assert(maps);
    char line[512], mode[5];
    Word start, end, here = (Word)__builtin_frame_address(0);
    while (fgets(line, sizeof line, maps)) {
        if (sscanf(line, "%lx-%lx %4s", &start, &end, mode) != 3) continue;
        if (start <= here && here < end) {
            assert(!strcmp(mode, "rw-p"));
            assert(!fclose(maps));
            Word top = end - (end - here - 1) / (stack + guard) * (stack + guard);
            Word low = top - stack;
            assert(low >= start && low <= here);
            unsigned char byte;
            struct iovec dst = {&byte, 1}, src = {(void *)low, 1};
            assert(process_vm_readv(getpid(), &dst, 1, &src, 1, 0) == 1);
            for (Word p = low - guard; p < low; p += sysconf(_SC_PAGESIZE)) {
                src.iov_base = (void *)p;
                assert(process_vm_readv(getpid(), &dst, 1, &src, 1, 0) == -1 && errno == EFAULT);
            }
            return top;
        }
    }
    assert(0);
}

static Word check_guard(void) { return guard_for(Stack, Guard); }

static Word mapped_pages(void) {
    FILE *f = fopen("/proc/self/statm", "r");
    Word pages;
    assert(f && fscanf(f, "%lu", &pages) == 1 && !fclose(f));
    return pages;
}

#if defined(__linux__) && defined(__x86_64__)
// Same skipped bound and callback descriptor as the compiler. One byte too
// many, and a missing proof, must both leave the full guard below the task.
extern uint8_t bounded_entry(Context *, void *, void *);
extern uint8_t large_entry(Context *, void *, void *);
extern uint8_t unknown_entry(Context *, void *, void *);
extern uint8_t turns_entry(Context *, void *, void *);
extern uint8_t turns_child(Context *, void *, void *);
__asm__(".pushsection .text\n"
        ".long 520128; .byte 0x48, 0xba; .quad 8; bounded_entry: jmp bounded_owner\n"
        ".long 520129; .byte 0x48, 0xba; .quad 8; large_entry: jmp bounded_owner\n"
        ".long 0; .byte 0x48, 0xba; .quad 8; unknown_entry: jmp bounded_owner\n"
        ".long 520128; .byte 0x48, 0xba; .quad 8; turns_entry: jmp turns_owner\n"
        ".long 16384; .byte 0x48, 0xba; .quad 8; turns_child: jmp turns_below\n"
        ".popsection\n");

uint8_t bounded_owner(Context *ctx, void *result, void *input) {
    Word id = *(Word *)input;
    Word top = id % 3 == 0 ? guard_for(508 << 10, 4096) : check_guard();
    volatile Word *deep = (void *)(top - (448 << 10));
    *deep = id;
    assert(hirsel_core_direct_yield(ctx));
    assert(*deep == id);
    *(Word *)result = id + 1;
    return 0;
}

static void bounded_stacks(Context *ctx) {
    HirselCoreTaskBody entries[] = {bounded_entry, large_entry, unknown_entry};
    HirselCoreValueLayout in = {8, 8, 8, (HirselCoreDropRecipe)2}, out = {8, 8, 8, NULL};
    enum { Count = 3 * 129 };
    HirselCoreTask *tasks[Count];
    for (Word pass = 0; pass < 3; ++pass) {
        for (Word i = 0; i < Count; ++i) {
            Word id = pass * Count + i;
            HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 1024, &id, entries[i % 3],
                                                   (HirselCoreTaskLayout){in, out}, 0);
            assert(s.task && !s.status);
            tasks[i] = s.task;
        }
        for (Word i = 0; i < Count; ++i) assert(join(ctx, tasks[i]) == pass * Count + i + 1);
    }
}

// More parked tasks than get a stack each. Every one finds its frame, and pointers into it, as it
// left them, whatever order they wake in, and always runs above a guard. Most first join a child
// that parks below them on the same stack.
enum { Turns = 1511, Doors = 37 }; // Primes, so the strides below reach every task.
static HirselCoreChannelNew door[2 * Doors];
static Word turn_tops[Turns];
static unsigned turns_parked, turns_nested;

uint8_t turns_below(Context *ctx, void *result, void *input) {
    Word id = *(Word *)input;
    volatile Word mark = id ^ 0x5a5a, *volatile self = &mark;
    turns_nested += (Word)__builtin_frame_address(0) >> 19 == turn_tops[id];
    bool received = hirsel_core_receive(ctx, door[id % Doors].receiver, result, 0).transferred;
    assert(self == &mark && mark == (id ^ 0x5a5a));
    return !received;
}

uint8_t turns_owner(Context *ctx, void *result, void *input) {
    Word id = *(Word *)input, n = id % 7 == 0 ? 900 : 4 + id % 60, got = 0;
    volatile Word words[n + 1];
    volatile Word *volatile self = words;
    for (Word i = 0; i < n; ++i) words[i] = i % 3 ? id * 1000 + i : 0;
    turn_tops[id] = (Word)__builtin_frame_address(0) >> 19;
    ++turns_parked;
    for (Word round = 0; round < 3; ++round) {
        if (round == 1) assert(hirsel_core_direct_yield(ctx));
        else if (round == 0 && id % 3) {
            HirselCoreValueLayout in = {8, 8, 8, (HirselCoreDropRecipe)2}, word = {8, 8, 8, NULL};
            HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 1024, &id, turns_child,
                                                   (HirselCoreTaskLayout){in, word}, 0);
            assert(s.task && !s.status);
            HirselCoreJoin j = hirsel_core_join(ctx, s.task, &got, 0);
            assert(!j.causes);
            if (j.status) {
                assert(!hirsel_core_task_drop(ctx, s.task));
                return 1;
            }
        } else if (!hirsel_core_receive(ctx, door[id % Doors + (round ? Doors : 0)].receiver, &got, 0).transferred) return 1;
        assert(self == words && (Word)__builtin_frame_address(0) >> 19 == turn_tops[id]);
        for (Word i = 0; i < n; ++i) assert(words[i] == (i % 3 ? id * 1000 + i : 0));
        if (round != 1) assert(got == id % Doors + round);
        if (id % 97 == round) {
            *(volatile Word *)(guard_for(508 << 10, 4096) - (448 << 10)) = id;
        }
    }
    *(Word *)result = id + 1;
    return 0;
}

static int by_value(const void *a, const void *b) {
    return (*(const Word *)a > *(const Word *)b) - (*(const Word *)a < *(const Word *)b);
}

static void stack_turns(Context *ctx) {
    HirselCoreValueLayout in = {8, 8, 8, (HirselCoreDropRecipe)2}, word = {8, 8, 8, NULL};
    static HirselCoreTask *tasks[Turns];
    for (Word i = 0; i < 2 * Doors; ++i) {
        door[i] = hirsel_core_channel_new(ctx, Turns, word, 0);
        assert(door[i].sender && !door[i].status);
    }
    Word pages = 0;
    for (Word pass = 0; pass < 6; ++pass) {
        turns_parked = 0;
        for (Word id = 0; id < Turns; ++id) {
            HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 8192, &id, turns_entry,
                                                   (HirselCoreTaskLayout){in, word}, 0);
            assert(s.task && !s.status);
            tasks[id] = s.task;
        }
        while (turns_parked < Turns) assert(hirsel_core_direct_yield(ctx));
        for (Word id = 5; id < Turns; id += 11) hirsel_core_cancel(ctx, tasks[id]);
        for (Word round = 0; round < 3; round += 2) {
            for (Word i = 0; i < Turns; ++i) {
                Word id = i * (pass * 2 + 7) % Turns, value = id % Doors + round;
                if (id % 11 == 5) continue;
                assert(!hirsel_core_send(ctx, door[id % Doors + (round ? Doors : 0)].sender, &value, 0).status);
                if (i % 50 == 0) assert(hirsel_core_direct_yield(ctx));
            }
        }
        for (Word id = 0; id < Turns; ++id) {
            if (id % 11 != 5) {
                assert(join(ctx, tasks[id]) == id + 1);
                continue;
            }
            Word result = 0;
            HirselCoreJoin j = hirsel_core_join(ctx, tasks[id], &result, 0);
            assert(j.kind || j.status);
            if (j.causes) hirsel_core_causes_drop(j.causes);
        }
        qsort(turn_tops, Turns, sizeof *turn_tops, by_value);
        Word stacks = 1;
        for (Word i = 1; i < Turns; ++i) stacks += turn_tops[i] != turn_tops[i - 1];
        assert(stacks < Turns / 2);
        if (pass == 1) pages = mapped_pages();
    }
    assert(mapped_pages() < pages + 200 && turns_nested > Turns);
    for (Word i = 0; i < 2 * Doors; ++i) {
        hirsel_core_sender_drop(door[i].sender);
        assert(!hirsel_core_receiver_drop(ctx, door[i].receiver));
    }
}
#endif

enum { Live = 1152 };
static Word tops[Live];
static unsigned arrived;

static uint8_t parked(Context *ctx, void *result, void *input) {
    volatile Word id = *(Word *)input;
    tops[id] = check_guard();
    volatile unsigned char *deep = (void *)(tops[id] - (4UL << 20));
    *deep = 0xa5;
    ++arrived;
    assert(hirsel_core_direct_yield(ctx));
    assert(arrived == Live && *deep == 0xa5);
    *(Word *)result = id + 1;
    return 0;
}

// Inlined, its frame would move the probe's buffer away from the stack's top.
static __attribute__((noinline)) Word deep_call(Word *args) {
    volatile unsigned char frame[1 << 20];
    for (size_t i = 0; i < sizeof frame; i += 4096) frame[i] = (unsigned char)args[0];
    return args[0] + frame[0];
}

// A library's handler may run on the stack it interrupts.
static void deep_signal(int number) {
    (void)number;
    Word args[] = {21};
    assert(deep_call(args) == 42);
}

// How a task uses its stack before it ends.
enum { Dense, Sparse, Foreign, Signal, Cancelled, Uses };
enum { Wave = 40 };
static Word wave_tops[Wave];
static unsigned wave_arrived;

static void wave_gather(Context *ctx) {
    ++wave_arrived;
    while (wave_arrived < Wave) assert(hirsel_core_direct_yield(ctx));
}

static uint8_t first_owner(Context *ctx, void *result, void *input) {
    Word id = *(Word *)input, use = id % Uses;
    volatile unsigned char buf[96 << 10];
    wave_tops[id] = check_guard();
    wave_gather(ctx);
    for (size_t i = 0; i < (use == Dense ? sizeof buf : 1); ++i) buf[i] = 0x5a;
    if (use == Foreign) {
        Word descriptor[6] = {(Word)deep_call}, args[] = {21}, answer = 0;
        assert(!hirsel_core_foreign_call(ctx, descriptor, args, &answer, 0) && answer == 42);
    }
    if (use == Signal) assert(!raise(SIGUSR2));
    if (use == Cancelled) {
        deep_signal(0);
        while (!hirsel_core_poll_cancel(ctx, 0)) hirsel_core_direct_yield(ctx);
        return 1;
    }
    *(Word *)result = id + 1;
    return 0;
}

static uint8_t next_owner(Context *ctx, void *result, void *input) {
    Word top = check_guard(), reused = 0;
    (void)input;
    for (Word i = 0; i < Wave; ++i) reused |= wave_tops[i] == top;
    wave_gather(ctx);
    *(Word *)result = reused;
    return 0;
}

static uint8_t exhaust(Context *ctx, void *result, void *input) {
    volatile unsigned char buf[8 << 20];
    buf[0] = 1;
    assert(hirsel_core_stack_out(ctx, 0) == 1);
    HirselCoreCauseCell *causes = hirsel_core_causes_take(ctx);
    assert(causes);
    hirsel_core_causes_drop(causes);
    *(Word *)result = *(Word *)input + buf[0];
    return 0;
}

static void stack_owners(Context *ctx) {
    struct sigaction inplace = {.sa_handler = deep_signal}, prior;
    assert(!sigaction(SIGUSR2, &inplace, &prior));
    HirselCoreTask *tasks[Wave];
    wave_arrived = 0;
    for (Word i = 0; i < Wave; ++i) tasks[i] = spawn_limited(ctx, first_owner, i, 4096);
    while (wave_arrived < Wave) assert(hirsel_core_direct_yield(ctx));
    for (Word i = 0; i < Wave; ++i) {
        if (i % Uses == Cancelled) {
            hirsel_core_cancel(ctx, tasks[i]);
            Word out = 0;
            HirselCoreJoin j = hirsel_core_join(ctx, tasks[i], &out, 0);
            assert(j.kind || j.status);
            if (j.causes) hirsel_core_causes_drop(j.causes);
        } else {
            assert(join(ctx, tasks[i]) == i + 1);
        }
    }
    wave_arrived = 0;
    for (Word i = 0; i < Wave; ++i) tasks[i] = spawn_limited(ctx, next_owner, i, 4096);
    for (Word i = 0; i < Wave; ++i) assert(join(ctx, tasks[i]) == 1);
    assert(!sigaction(SIGUSR2, &prior, NULL));
}

enum { FillFrame, StepPages, TouchWord };

static __attribute__((noinline)) void write_deep(Word pattern) {
    volatile unsigned char frame[1 << 20];
    size_t step = pattern == FillFrame ? 1 : 4096;
    size_t first = pattern < TouchWord ? 0
        : (-(Word)frame & 4095) + (pattern - TouchWord) * sizeof(Word);
    for (size_t i = first; i < sizeof frame; i += step) frame[i] = 0x5a;
}

static uint8_t deep_owner(Context *ctx, void *result, void *input) {
    wave_gather(ctx);
    write_deep(*(Word *)input);
    *(Word *)result = 1;
    return 0;
}

static uint8_t shallow(Context *ctx, void *result, void *input) {
    (void)ctx;
    *(Word *)result = *(Word *)input;
    return 0;
}

// Tasks that go deep once must not hold that memory: what they wrote over goes back as they
// end, and what one large frame stepped past goes back within 256 further tasks.
static void deep_once(Context *ctx) {
    enum { Deep = 2 << 20, Kept = 128 << 10 };
    static unsigned char pages[(Deep - Kept) / 4096];
    stack_owners(ctx);
    for (Word pattern = FillFrame; pattern <= TouchWord; ++pattern) {
        HirselCoreTask *tasks[Wave];
        wave_arrived = 0;
        for (Word i = 0; i < Wave; ++i) {
            Word write = pattern == TouchWord ? pattern + i % 32 : pattern;
            tasks[i] = spawn_limited(ctx, deep_owner, write, 4096);
        }
        for (Word i = 0; i < Wave; ++i) assert(join(ctx, tasks[i]) == 1);
        for (Word i = 0; pattern == StepPages && i < 256; ++i) assert(join(ctx, spawn(ctx, shallow, i)) == i);
        for (Word i = 0; i < Wave; ++i) {
            assert(!mincore((void *)(wave_tops[i] - Deep), Deep - Kept, pages));
            for (size_t k = 0; k < sizeof pages; ++k) assert(!(pages[k] & 1));
        }
    }
}

#ifdef __linux__
static uint8_t refused_discards(Context *ctx, const HirselCoreProcessConfig *cfg,
                                HirselCoreMainResult *out) {
    assert(cfg && out);
    stack_owners(ctx);
    return 0;
}
#endif

static uint8_t park_deep(Context *ctx, void *result, void *input) {
    volatile unsigned char buf[65536];
    (void)input;
    for (size_t i = 0; i < sizeof buf; ++i) buf[i] = 0x5a;
    assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = check_guard();
    return 0;
}

// Another mapping may lie right below a stack's guard.
static uint8_t overstep(Context *ctx, void *result, void *input) {
    (void)ctx;
    Word low = check_guard() - Stack;
    for (Word at = low - 65536; at < low; at += 4096)
        mmap((void *)at, 4096, PROT_READ | PROT_WRITE,
             MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED_NOREPLACE, -1, 0);
    *(volatile unsigned char *)(low - 24576) = 1;
    *(Word *)result = *(Word *)input;
    return 0;
}

static uint8_t overstep_new(Context *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    (void)cfg; (void)out;
    join(ctx, spawn(ctx, overstep, 0));
    return 0;
}

static uint8_t overstep_cached(Context *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    join(ctx, spawn(ctx, park_deep, 0));
    return overstep_new(ctx, cfg, out);
}

static Word resident(Word end) {
    unsigned char pages[32];
    Word n = 0;
    assert(!mincore((void *)(end - sizeof pages * 4096), sizeof pages * 4096, pages));
    for (size_t i = 0; i < sizeof pages; ++i) n += pages[i] & 1;
    return n;
}

static int silent[2];
static Word silent_end, ahead;
static _Thread_local struct {
    Context *ctx;
    Word reads;
    void *later;
} release_clock;

// A link that wraps the runtime's clock can move it forward.
extern Word __real_hirsel_core_host_clock_gettime(Word, struct timespec *) __attribute__((weak));
Word __wrap_hirsel_core_host_clock_gettime(Word which, struct timespec *ts);
Word __wrap_hirsel_core_host_clock_gettime(Word which, struct timespec *ts) {
    Word rc = __real_hirsel_core_host_clock_gettime(which, ts);
    if (!rc) ts->tv_sec += (time_t)ahead;
    if (!rc && which == CLOCK_MONOTONIC && release_clock.ctx) {
        ++release_clock.reads;
        if (release_clock.later) {
            // Finish another release after the first sample, before it is published.
            void *node = release_clock.later;
            release_clock.later = NULL;
            ahead += 15;
            hirsel_core_shared_release(release_clock.ctx, node);
        }
    }
    return rc;
}

static __attribute__((noinline)) void touch_deep(void) {
    volatile unsigned char buf[65536];
    for (size_t i = 0; i < sizeof buf; ++i) buf[i] = 0x5a;
}

static uint8_t read_silent(Context *ctx, void *result, void *input) {
    volatile unsigned char live[4096];
    for (size_t i = 0; i < sizeof live; ++i) live[i] = (unsigned char)i;
    silent_end = check_guard();
    touch_deep();
    hirsel_core_io_wait(ctx, silent[0], 1, 0, UINT64_MAX, 0, false);
    for (size_t i = 0; i < sizeof live; ++i) assert(live[i] == (unsigned char)i);
    assert(read(silent[0], input, 1) == 1);
    *(Word *)result = 7;
    return 0;
}

static void *use_block(Context *ctx) {
    enum { Size = 3000000 };
    unsigned char *p = hirsel_core_alloc(ctx, NULL, Size, 16, 0, false, 0).pointer;
    assert(p);
    memset(p, 0x5a, Size);
    hirsel_core_free(p, 0);
    return p - (Word)p % (Word)sysconf(_SC_PAGESIZE);
}

static bool mapped(void *p) {
    unsigned char page;
    return !mincore(p, 1, &page);
}

// A stack parked in a deep call stays warm for the next one, until the
// process has been idle for a second. It stays mapped after that. A task
// that waits on a quiet descriptor does not make the process busy, and keeps
// only the pages of its live frames after 16 seconds. A block over 2 MiB that
// was used twice is kept as long, then unmapped.
static void idle_stack(Context *ctx, bool wired) {
    Word cross[] = {8, 0, 0}, value = 0;
    HirselCoreTask *reader = NULL;
    if (wired) {
        assert(!pipe(silent));
        reader = spawn(ctx, read_silent, 0);
    }
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    // A stack keeps this much only from its second deep use on.
    join(ctx, spawn(ctx, park_deep, 0));
    Word end = join(ctx, spawn(ctx, park_deep, 0));
    assert(resident(end) >= 16 && (!wired || resident(silent_end) >= 16));
    use_block(ctx);
    void *block = use_block(ctx);
    assert(mapped(block));
    if (wired && __real_hirsel_core_host_clock_gettime) ahead = 15;
    Word until = nanos(CLOCK_MONOTONIC) + ahead * 1000000000 + 1500000000;
    assert(hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, until, 0).kind == 3);
    assert(resident(end) <= 4 && (!wired || resident(silent_end) <= (ahead ? 4 : 32)));
    assert(!mapped(block));
    ahead = 0;
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    if (wired) {
        assert(write(silent[1], "x", 1) == 1 && join(ctx, reader) == 7);
        assert(!close(silent[0]) && !close(silent[1]));
    }
}

static void idle_slabs(Context *ctx) {
    enum { CacheCap = 1280, BoundSlabs = 16, RunLen = 75, MaxSlabs = 1600, MaxBlocks = MaxSlabs * 4 };
    Word page = (Word)sysconf(_SC_PAGESIZE);
    void **ptrs = malloc(MaxBlocks * sizeof *ptrs);
    Word *bases = malloc(MaxSlabs * sizeof *bases);
    Word *first = malloc(MaxSlabs * sizeof *first);
    Word *count = malloc(MaxSlabs * sizeof *count);
    assert(ptrs && bases && first && count);
    Word n_blocks = 0, n_slabs = 0, run_start = 0;
    for (;;) {
        assert(n_blocks < MaxBlocks);
        void *p = hirsel_core_alloc(ctx, NULL, 4096, 16, 0, false, 0).pointer;
        assert(p);
        memset(p, 0x5a, 64);
        Word addr = (Word)p;
        if (n_slabs > 0 && addr >= bases[n_slabs - 1] && addr < bases[n_slabs - 1] + 16384) {
            ++count[n_slabs - 1];
        } else {
            assert(n_slabs < MaxSlabs);
            bases[n_slabs] = addr & ~(page - 1);
            first[n_slabs] = n_blocks;
            count[n_slabs] = 1;
            ++n_slabs;
            if (n_slabs >= CacheCap + RunLen + 2) {
                Word cand = n_slabs - 1 - RunLen;
                bool ok = true;
                for (Word s = cand + 1; ok && s < cand + RunLen; ++s) {
                    if (bases[s] != bases[s - 1] + 16384) ok = false;
                }
                if (ok) {
                    run_start = cand;
                    ptrs[n_blocks++] = p;
                    break;
                }
            }
        }
        ptrs[n_blocks++] = p;
    }
    assert(run_start >= CacheCap + 1);
    Word cross[] = {8, 0, 0}, value = 0;
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    Word until = nanos(CLOCK_MONOTONIC) + 1500000000;
    assert(hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, until, 0).kind == 3);
    for (Word s = 0; s < run_start + RunLen; ++s) {
        for (Word k = 0; k < count[s]; ++k) hirsel_core_free(ptrs[first[s] + k], 0);
    }
    Word still_mapped = 0;
    for (Word s = run_start; s < run_start + RunLen; ++s) {
        if (mapped((void *)bases[s])) ++still_mapped;
    }
    assert(still_mapped <= BoundSlabs);
    until = nanos(CLOCK_MONOTONIC) + 1500000000;
    assert(hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, until, 0).kind == 3);
    for (Word s = run_start; s < run_start + RunLen; ++s) {
        assert(!mapped((void *)bases[s]));
    }
    for (Word k = 0; k < count[n_slabs - 1]; ++k) {
        hirsel_core_free(ptrs[first[n_slabs - 1] + k], 0);
    }
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    free(count);
    free(first);
    free(bases);
    free(ptrs);
}

static Word warm_stacks(void) {
    Word warm = 0;
    for (Word i = 0; i < Live; ++i) {
        unsigned char page;
        assert(!mincore((void *)(tops[i] - sysconf(_SC_PAGESIZE)), 1, &page));
        warm += page & 1;
    }
    return warm;
}

static void burst(Context *ctx) {
    arrived = 0;
    HirselCoreTask *tasks[Live];
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    for (Word i = 0; i < Live; ++i) {
        HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 1024, &i, parked,
                                             (HirselCoreTaskLayout){word, word}, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (Word i = 0; i < Live; ++i) assert(join(ctx, tasks[i]) == i + 1);
}

// One burst leaves at most 1,024 warm stacks. A burst that repeats may keep all it uses, and
// what later tasks leave unused goes back while they run.
static void live_stacks(Context *ctx) {
    burst(ctx);
    assert(warm_stacks() <= 1024);
    burst(ctx);
    for (Word i = 0; i < 12 * Live; ++i) assert(join(ctx, spawn(ctx, shallow, i)) == i);
    assert(warm_stacks() <= 1024);
}

static uint8_t request(Context *ctx, void *result, void *input) {
    Word descriptor[6] = {(Word)deep_call}, args[] = {21}, answer = 0;
    assert(!hirsel_core_foreign_call(ctx, descriptor, args, &answer, 0) && answer == 42);
    // Keep more payers live than fit in the root's 16-entry page bin.
    for (Word i = 0; i < 48; ++i) {
        assert(hirsel_core_limit_enter(ctx, 48 - i).pointer);
        assert(hirsel_core_frame_admit(ctx, 1, false).pointer);
    }
    for (Word i = 0; i < 48; ++i) {
        HirselCoreAllocation over = hirsel_core_frame_admit(ctx, i + 1, false);
        assert(!over.pointer && over.capacity.available == i && over.capacity.requested == i + 1);
        hirsel_core_frame_refund(ctx, 1);
        hirsel_core_limit_exit(ctx);
    }
    const Word sizes[] = {64, 256, 512, 513, 4000, 4096, 8192, 16384, 32768, 65536};
    for (size_t i = 0; i < sizeof sizes / sizeof *sizes; ++i) {
        Word n = sizes[i];
        assert(hirsel_core_limit_enter(ctx, n).pointer);
        HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(a.pointer && !((Word)a.pointer & 31));
        for (Word j = 0; j < n; ++j) assert(!((unsigned char *)a.pointer)[j]);
        memset(a.pointer, 0xad, n);
        HirselCoreAllocation over = hirsel_core_frame_admit(ctx, 1, false);
        assert(!over.pointer && !over.capacity.available && over.capacity.requested == 1);
        over = hirsel_core_alloc(ctx, NULL, n, 32, n, false, 0);
        assert(!over.pointer && !over.capacity.available && over.capacity.requested == n);
        hirsel_core_free(a.pointer, n);
        assert(hirsel_core_frame_admit(ctx, n, false).pointer);
        hirsel_core_frame_refund(ctx, n);
        hirsel_core_limit_exit(ctx);
    }
    *(Word *)result = *(Word *)input + 1;
    return 0;
}

static uint8_t receive(Context *ctx, void *result, void *input) {
    Word value = 0;
    HirselCoreConnReceive r = hirsel_core_conn_receive(ctx, (Channel *)*(Word *)input, &value, 0, true);
    if (r.kind == 256) return 1;
    assert(r.kind <= 1);
    *(Word *)result = r.kind ? 0 : value;
    return 0;
}

static uint8_t send_word(Context *ctx, void *result, void *input) {
    Word value = 23;
    HirselCoreConnSend r = hirsel_core_conn_send(ctx, (Channel *)*(Word *)input, &value, 0, true);
    *(Word *)result = r.kind;
    return r.status;
}

static HirselCoreTask *blocked(Context *ctx, HirselCoreTaskBody body, Channel *end) {
    HirselCoreTask *t = spawn(ctx, body, (Word)end);
    assert(hirsel_core_direct_yield(ctx));
    Word out;
    assert(hirsel_core_try_join(ctx, t, &out).kind == 3);
    return t;
}

static void wakeups(Context *ctx, HirselCoreChannelNew c) {
    Word value = 17, out = 0;
    assert(!hirsel_core_task_drop(ctx, blocked(ctx, receive, c.receiver)));
    HirselCoreTask *rx = blocked(ctx, receive, c.receiver);
    assert(!hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind);
    assert(join(ctx, rx) == value);
    assert(!hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind);
    HirselCoreTask *first = blocked(ctx, send_word, c.sender);
    HirselCoreTask *second = blocked(ctx, send_word, c.sender);
    assert(!hirsel_core_task_drop(ctx, first));
    assert(!hirsel_core_conn_receive(ctx, c.receiver, &out, 0, false).kind && out == value);
    assert(!join(ctx, second));
    assert(!hirsel_core_conn_receive(ctx, c.receiver, &out, 0, false).kind && out == 23);
    rx = blocked(ctx, receive, c.receiver);
    hirsel_core_client_drop(ctx, c.sender);
    assert(!join(ctx, rx));
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));

    Word cross[] = {8, 0, 0};
    c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    assert(!hirsel_core_conn_send(ctx, c.sender, &value, 0, false).kind);
    first = blocked(ctx, send_word, c.sender);
    second = blocked(ctx, send_word, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    assert(join(ctx, first) == 1 && join(ctx, second) == 1);
    hirsel_core_client_drop(ctx, c.sender);
}

static uint8_t send_tagged(Context *ctx, void *result, void *input) {
    Word *pair = (Word *)input;
    Channel *ch = (Channel *)pair[0];
    Word tag = pair[1];
    HirselCoreTransfer r = hirsel_core_send(ctx, ch, &tag, 0);
    hirsel_core_sender_drop(ch);
    *(Word *)result = tag;
    return r.status;
}

static void waiter_sweep(Context *ctx) {
    enum { N = 128 };
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreChannelNew ch = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(ch.sender && !ch.status);
    Word seed = 999;
    assert(hirsel_core_try_send(ch.sender, &seed) == 0);

    HirselCoreTask *tasks[N];
    HirselCoreValueLayout pair_layout = {16, 8, 16, NULL};
    for (Word i = 0; i < N; ++i) {
        Word args[2] = {(Word)hirsel_core_channel_sender(ch.sender), i + 1};
        HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 4096, args, send_tagged,
                                             (HirselCoreTaskLayout){pair_layout, word}, 0);
        assert(s.task && !s.status);
        tasks[i] = s.task;
    }
    for (Word i = 0; i < N + 4; ++i) assert(hirsel_core_direct_yield(ctx));

    // Cancel head (0), middle (63), and LIFO tail (N-1 .. 64), leaving 1..62.
    assert(!hirsel_core_task_drop(ctx, tasks[0]));
    assert(!hirsel_core_task_drop(ctx, tasks[63]));
    for (Word i = N; i > 64; --i) assert(!hirsel_core_task_drop(ctx, tasks[i - 1]));

    // Receive seed, then verify FIFO delivery of waiter 1 (index 1, tag 2).
    Word got = 0;
    assert(hirsel_core_try_receive(ch.receiver, &got) == 0 && got == 999);
    HirselCoreTransfer rx = hirsel_core_receive(ctx, ch.receiver, &got, 0);
    assert(rx.transferred && rx.status == 0 && got == 2);
    assert(join(ctx, tasks[1]) == 2);

    // Cancel the remaining waiters in LIFO order.
    for (Word i = 63; i > 2; --i) assert(!hirsel_core_task_drop(ctx, tasks[i - 1]));
    hirsel_core_sender_drop(ch.sender);
    assert(!hirsel_core_receiver_drop(ctx, ch.receiver));
}

enum { Volleys = 4096 };
static HirselCoreChannelNew court[2];
static unsigned volleys, seen;

static uint8_t volley(Context *ctx, void *result, void *input) {
    Word side = *(Word *)input, value = 0;
    for (unsigned i = 0; i < Volleys; ++i) {
        if (side) assert(hirsel_core_receive(ctx, court[0].receiver, &value, 0).transferred);
        assert(!hirsel_core_send(ctx, court[side].sender, &value, 0).status);
        if (!side) assert(hirsel_core_receive(ctx, court[1].receiver, &value, 0).transferred);
        volleys += !side;
    }
    *(Word *)result = side;
    return 0;
}

static uint8_t look(Context *ctx, void *result, void *input) {
    (void)ctx;
    seen = volleys;
    *(Word *)result = *(Word *)input;
    return 0;
}

// Two fibers that keep waking each other must not hold off a ready sibling.
static void busy_siblings(Context *ctx) {
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    for (unsigned i = 0; i < 2; ++i) {
        court[i] = hirsel_core_channel_new(ctx, 1, word, 0);
        assert(court[i].sender && !court[i].status);
    }
    HirselCoreTask *far = spawn(ctx, volley, 1), *near = spawn(ctx, volley, 0);
    HirselCoreTask *third = spawn(ctx, look, 7);
    assert(!join(ctx, near) && join(ctx, far) == 1 && join(ctx, third) == 7);
    assert(volleys == Volleys && seen < Volleys);
    for (unsigned i = 0; i < 2; ++i) {
        hirsel_core_sender_drop(court[i].sender);
        assert(!hirsel_core_receiver_drop(ctx, court[i].receiver));
    }
}

enum { Timers = 32 };
static Channel *quiet;
static unsigned expired;

static uint8_t expire(Context *ctx, void *result, void *input) {
    Word at = *(Word *)input, value = 0;
    HirselCoreConnReceive r = hirsel_core_conn_receive_until(ctx, quiet, &value, 1, 0, at, 0);
    if (r.kind == 256) return 1;
    assert(r.kind == 3 && nanos(CLOCK_MONOTONIC) >= at);
    ++expired;
    *(Word *)result = at;
    return 0;
}

static uint8_t spin(Context *ctx, void *result, void *input) {
    while (expired < Timers) assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = *(Word *)input;
    return 0;
}

static HirselCoreTask *spawn_timer(Context *ctx, Word at) {
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 4096, &at, expire,
                                         (HirselCoreTaskLayout){word, word}, 0);
    assert(s.task && !s.status);
    return s.task;
}

// Every deadline among many sleepers ends its own wait, never early, whether
// a ready sibling keeps the queue turning or the whole queue sleeps.
static void staggered_timers(Context *ctx) {
    Word cross[] = {8, 0, 0};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    quiet = c.receiver;
    for (unsigned busy = 0; busy < 2; ++busy) {
        expired = 0;
        HirselCoreTask *forever = spawn_timer(ctx, UINTPTR_MAX), *tasks[Timers];
        Word start = nanos(CLOCK_MONOTONIC) + 1000000;
        for (Word i = 0; i < Timers; ++i) tasks[i] = spawn_timer(ctx, start + (Timers - i) * 200000);
        if (busy) assert(join(ctx, spawn(ctx, spin, 5)) == 5);
        for (Word i = 0; i < Timers; ++i) assert(join(ctx, tasks[i]) == start + (Timers - i) * 200000);
        Word out;
        assert(hirsel_core_try_join(ctx, forever, &out).kind == 3);
        assert(!hirsel_core_task_drop(ctx, forever));
    }
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
}

enum { Bytes = 64 };
static int feed[2];
static unsigned heard, lapsed;

static uint8_t hear(Context *ctx, void *result, void *input) {
    Word want = *(Word *)input;
    char byte;
    for (*(Word *)result = 0; *(Word *)result < want; ++*(Word *)result, ++heard) {
        hirsel_core_io_wait(ctx, feed[0], 1, 0, UINT64_MAX, 0, false);
        if (hirsel_core_poll_cancel(ctx, 0)) return 1;
        assert(read(feed[0], &byte, 1) == 1);
    }
    return 0;
}

static uint8_t lapse(Context *ctx, void *result, void *input) {
    Word at = *(Word *)input;
    hirsel_core_io_wait(ctx, silent[0], 1, 0, at, 0, false);
    assert(nanos(CLOCK_MONOTONIC) >= at);
    lapsed = 1;
    *(Word *)result = 1;
    return 0;
}

static uint8_t compete(Context *ctx, void *result, void *input) {
    while (!lapsed) assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = *(Word *)input;
    return 0;
}

// A descriptor that becomes ready while tasks keep running is heard after a
// bounded number of turns, each time it is watched again. The others are an
// always ready sibling, or a root that alone yields or computes. A deadline
// ends beside the sibling too. A watch cancelled after its byte came leaves
// the byte to the next one.
static void busy_descriptors(Context *ctx) {
    assert(!pipe(feed) && !pipe(silent));
    for (Word alone = 0; alone < 2; ++alone) {
        heard = lapsed = 0;
        HirselCoreTask *reader = spawn(ctx, hear, Bytes);
        HirselCoreTask *timer = spawn(ctx, lapse, nanos(CLOCK_MONOTONIC) + 2000000);
        HirselCoreTask *rival = alone ? NULL : spawn(ctx, compete, 9);
        for (unsigned i = 0; i < Bytes; ++i) {
            for (unsigned j = 0; j < 4; ++j) hirsel_core_direct_yield(ctx);
            assert(heard == i && write(feed[1], "x", 1) == 1);
            for (unsigned turns = 0; heard == i; ++turns) {
                assert(turns < 256);
                if (alone && i % 2) assert(!hirsel_core_work_steps(ctx, 65536, 0, 0, 0));
                else hirsel_core_direct_yield(ctx);
            }
        }
        assert(join(ctx, reader) == Bytes && join(ctx, timer) == 1);
        if (rival) assert(join(ctx, rival) == 9);
    }

    HirselCoreTask *reader = spawn(ctx, hear, 1);
    for (unsigned j = 0; j < 4; ++j) hirsel_core_direct_yield(ctx);
    assert(write(feed[1], "y", 1) == 1);
    hirsel_core_cancel(ctx, reader);
    Word out;
    HirselCoreJoin j = hirsel_core_join(ctx, reader, &out, 0);
    assert(j.kind || j.status);
    if (j.causes) hirsel_core_causes_drop(j.causes);
    assert(heard == Bytes && join(ctx, spawn(ctx, hear, 1)) == 1);
    for (unsigned i = 0; i < 2; ++i) assert(!close(feed[i]) && !close(silent[i]));
}

enum { Bells = 3 };
static HirselCoreChannelNew bell[Bells];
static Word order[Bells + 1];
static unsigned ran;

static uint8_t wait_bell(Context *ctx, void *result, void *input) {
    Word id = *(Word *)input, value = 0;
    if (id < Bells) assert(hirsel_core_receive(ctx, bell[id].receiver, &value, 0).transferred);
    order[ran++] = id;
    *(Word *)result = value;
    return 0;
}

static uint8_t ring(Context *ctx, void *result, void *input) {
    for (Word i = 0; i < Bells; ++i) assert(!hirsel_core_send(ctx, bell[i].sender, &i, 0).status);
    *(Word *)result = *(Word *)input;
    return 0;
}

// Ready fibers run first come, first served: a sibling that was ready before the
// wakes runs before the woken fibers, and those run in the order they woke.
static void wake_order(Context *ctx) {
    ran = 0;
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreTask *waiting[Bells];
    for (unsigned i = 0; i < Bells; ++i) {
        bell[i] = hirsel_core_channel_new(ctx, 1, word, 0);
        assert(bell[i].sender && !bell[i].status);
        waiting[i] = spawn_limited(ctx, wait_bell, i, 4096);
    }
    hirsel_core_yield(ctx);
    HirselCoreTask *ringer = spawn_limited(ctx, ring, 0, 4096);
    HirselCoreTask *sibling = spawn_limited(ctx, wait_bell, Bells, 4096);
    for (unsigned i = 0; ran <= Bells && i < 64; ++i) assert(hirsel_core_direct_yield(ctx));
    assert(ran == Bells + 1 && order[0] == Bells);
    for (unsigned i = 0; i < Bells; ++i) assert(order[i + 1] == i);
    assert(!join(ctx, ringer) && !join(ctx, sibling));
    for (unsigned i = 0; i < Bells; ++i) {
        assert(join(ctx, waiting[i]) == i);
        hirsel_core_sender_drop(bell[i].sender);
        assert(!hirsel_core_receiver_drop(ctx, bell[i].receiver));
    }
}

static unsigned joined_before_peer;

static uint8_t join_peer(Context *ctx, void *result, void *input) {
    assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = *(Word *)input + joined_before_peer;
    return 0;
}

static uint8_t join_leaf(Context *ctx, void *result, void *input) {
    (void)ctx;
    *(Word *)result = *(Word *)input + 1;
    return 0;
}

static uint8_t nested_joins(Context *ctx, void *result, void *input) {
    wake_order(ctx);
    Word seed = *(Word *)input;
    HirselCoreTask *peer = spawn_limited(ctx, join_peer, seed, 4096);
    for (unsigned i = 0; i < 2048; ++i) {
        assert(join(ctx, spawn_limited(ctx, join_leaf, i, 4096)) == i + 1);
        ++joined_before_peer;
    }
    *(Word *)result = join(ctx, peer);
    return 0;
}

enum { Rungs = 40, Wide = 1200000 };
static Word rung_frame[Rungs + 1], rung_stack[Rungs + 1], steps_beside;

static uint8_t climb(Context *ctx, void *result, void *input);

static __attribute__((noinline)) Word climb_wide(Context *ctx, Word n) {
    volatile unsigned char room[Wide];
    room[0] = room[Wide - 1] = (unsigned char)n;
    Word r = join(ctx, spawn_limited(ctx, climb, n - 1, 262144 / Rungs * n));
    assert(room[0] == n && room[Wide - 1] == n);
    return r;
}

static uint8_t climb(Context *ctx, void *result, void *input) {
    volatile Word kept[16];
    Word n = *(Word *)input, value = 0;
    for (unsigned i = 0; i < 16; ++i) kept[i] = n * 16 + i;
    rung_frame[n] = (Word)__builtin_frame_address(0);
    rung_stack[n] = check_guard();
    assert(rung_frame[n] - (rung_stack[n] - Stack) >= (16UL << 20) - 4096);
    if (n == Rungs / 2) value = climb_wide(ctx, n);
    else if (n) value = join(ctx, spawn_limited(ctx, climb, n - 1, 262144 / Rungs * n));
    else assert(hirsel_core_receive(ctx, bell[0].receiver, &value, 0).transferred);
    Word before = steps_beside;
    assert(hirsel_core_direct_yield(ctx));
    assert(steps_beside > before);
    for (unsigned i = 0; i < 16; ++i) assert(kept[i] == n * 16 + i);
    *(Word *)result = value + 1;
    return 0;
}

static uint8_t ring_beside(Context *ctx, void *result, void *input) {
    Word value = *(Word *)input;
    for (; steps_beside < 64; ++steps_beside) assert(hirsel_core_direct_yield(ctx));
    assert(!hirsel_core_send(ctx, bell[0].sender, &value, 0).status);
    for (; steps_beside < 256; ++steps_beside) assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = value;
    return 0;
}

static uint8_t await_bell(Context *ctx, void *result, void *input) {
    Word *wait = (Word *)*(Word *)input;
    assert(check_guard() == wait[0]);
    return !hirsel_core_receive(ctx, (Channel *)wait[1], result, 0).transferred;
}

static uint8_t hold_child(Context *ctx, void *result, void *input) {
    Word value = 0;
    Word wait[] = {check_guard(), *(Word *)input};
    HirselCoreTask *child = spawn_limited(ctx, await_bell, (Word)wait, 4096);
    HirselCoreJoin j = hirsel_core_join(ctx, child, &value, 0);
    assert(j.status == 1 && !j.causes);
    assert(!hirsel_core_task_drop(ctx, child));
    *(Word *)result = 0;
    return 1;
}

static uint8_t cancel_joiner(Context *ctx, void *result, void *input) {
    Word value = 0;
    HirselCoreTask *joiner = spawn_limited(ctx, hold_child, *(Word *)input, 65536);
    for (unsigned i = 0; i < 4; ++i) assert(hirsel_core_direct_yield(ctx));
    hirsel_core_cancel(ctx, joiner);
    HirselCoreJoin j = hirsel_core_join(ctx, joiner, &value, 0);
    assert(j.kind == 2);
    if (j.causes) hirsel_core_causes_drop(j.causes);
    *(Word *)result = 1;
    return 0;
}

// A chain of joins parks on its last task and comes back one task at a time
// beside a running sibling. Each keeps its frames and has a whole stack below
// it, so the child of a wide frame gets another mapping. Cancelling a joiner
// must reach the parked child sharing its stack before the joiner can return.
static void shared_joins(Context *ctx) {
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    bell[0] = hirsel_core_channel_new(ctx, 1, word, 0);
    assert(bell[0].sender && !bell[0].status);
    steps_beside = 0;
    HirselCoreTask *beside = spawn(ctx, ring_beside, 7);
    assert(join(ctx, spawn_limited(ctx, climb, Rungs, 1 << 20)) == 7 + Rungs + 1);
    assert(join(ctx, beside) == 7);
    for (unsigned n = 0; n < Rungs; ++n)
        assert((rung_stack[n] == rung_stack[n + 1]) == (n + 1 != Rungs / 2));
    assert(join(ctx, spawn(ctx, cancel_joiner, (Word)bell[0].receiver)) == 1);
    hirsel_core_sender_drop(bell[0].sender);
    assert(!hirsel_core_receiver_drop(ctx, bell[0].receiver));
}

enum { ChainTurns = 4096, ChainBound = 1024 };
static HirselCoreChannelNew chain[2];
static unsigned chain_turns, chain_heard;

static uint8_t hear_beside(Context *ctx, void *result, void *input) {
    (void)input;
    assert(hirsel_core_receive(ctx, bell[0].receiver, result, 0).transferred);
    chain_heard = chain_turns;
    return 0;
}

static uint8_t chain_end(Context *ctx, void *result, void *input) {
    Word end = *(Word *)input, value = 0;
    for (Word i = 0; i < ChainTurns; ++i) {
        if (end) assert(hirsel_core_receive(ctx, chain[1].receiver, &value, 0).transferred);
        ++chain_turns;
        assert(!hirsel_core_send(ctx, chain[!end].sender, &i, 0).status);
        if (!end && i == 8) {
            chain_turns = 0;
            assert(!hirsel_core_send(ctx, bell[0].sender, &i, 0).status);
        }
        if (!end) assert(hirsel_core_receive(ctx, chain[0].receiver, &value, 0).transferred);
    }
    *(Word *)result = value;
    return 0;
}

// Two fibers that always wake each other cannot keep a third, also woken, waiting.
static void chain_gives_way(Context *ctx) {
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreChannelNew *all[] = {&chain[0], &chain[1], &bell[0]};
    for (unsigned i = 0; i < 3; ++i) *all[i] = hirsel_core_channel_new(ctx, 1, word, 0);
    chain_heard = ChainTurns * 2;
    HirselCoreTask *third = spawn_limited(ctx, hear_beside, 0, 4096);
    HirselCoreTask *ends[] = {spawn_limited(ctx, chain_end, 0, 4096), spawn_limited(ctx, chain_end, 1, 4096)};
    assert(join(ctx, third) == 8);
    for (unsigned i = 0; i < 2; ++i) assert(join(ctx, ends[i]) == ChainTurns - 1);
    if (chain_heard > ChainBound) {
        fprintf(stderr, "chain_gives_way: heard after %u turns (want <= %u)\n", chain_heard, ChainBound);
        abort();
    }
    for (unsigned i = 0; i < 3; ++i) {
        hirsel_core_sender_drop(all[i]->sender);
        assert(!hirsel_core_receiver_drop(ctx, all[i]->receiver));
    }
}

static uint8_t send_buffer(Context *ctx, void *result, void *input) {
    Word buffer[] = {(Word)"data", 4, 0};
    HirselCoreConnSend r = hirsel_core_conn_send(ctx, (Channel *)*(Word *)input, buffer, 0, true);
    *(Word *)result = r.kind;
    return r.status;
}

static void budget_wait(Context *ctx) {
    Word row[] = {0, 0, 1, 1}, cross[] = {24, (Word)row, 1};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 2, 8, cross, 24, 0);
    assert(c.sender && !c.status);
    Word buffer[] = {(Word)"full", 4, 0}, out[3];
    assert(!hirsel_core_conn_send(ctx, c.sender, buffer, 0, false).kind);
    HirselCoreTask *t = blocked(ctx, send_buffer, c.sender);
    for (unsigned i = 0; i < 2; ++i) {
        if (i) assert(!join(ctx, t));
        assert(!hirsel_core_conn_receive(ctx, c.receiver, out, 0, false).kind);
        assert(out[1] == 4 && out[2] == 4 && !memcmp((void *)out[0], i ? "data" : "full", 4));
        hirsel_core_free((void *)out[0], 8);
    }
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
}

static void send_owned(Context *ctx, Channel *to, const char *text) {
    assert(hirsel_core_limit_enter(ctx, 8).pointer);
    HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, 8, 16, 8, false, 0);
    assert(a.pointer);
    memcpy(a.pointer, text, 8);
    Word buffer[] = {(Word)a.pointer, 8, 8};
    assert(!hirsel_core_frame_admit(ctx, 1, false).pointer);
    assert(!hirsel_core_conn_send(ctx, to, buffer, 0, true).kind);
    HirselCoreAllocation over = hirsel_core_frame_admit(ctx, 9, false);
    assert(!over.pointer && over.capacity.available == 8);
    hirsel_core_limit_exit(ctx);
}

static uint8_t send_two(Context *ctx, void *result, void *input) {
    send_owned(ctx, (Channel *)*(Word *)input, "second 8");
    send_owned(ctx, (Channel *)*(Word *)input, "third: 8");
    *(Word *)result = 0;
    return 0;
}

static void owned_wait(Context *ctx) {
    Word row[] = {0, 0, 1, 1}, cross[] = {24, (Word)row, 1};
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 8, cross, 24, 0);
    assert(c.sender && !c.status);
    send_owned(ctx, c.sender, "first: 8");
    HirselCoreTask *t = blocked(ctx, send_two, c.sender);
    const char *want[] = {"first: 8", "second 8", "third: 8"};
    assert(hirsel_core_limit_enter(ctx, 16).pointer);
    for (unsigned i = 0; i < 3; ++i) {
        Word out[3];
        assert(!hirsel_core_conn_receive(ctx, c.receiver, out, 0, true).kind);
        assert(out[1] == 8 && out[2] == 8 && !memcmp((void *)out[0], want[i], 8));
        HirselCoreAllocation over = hirsel_core_frame_admit(ctx, 9, false);
        assert(!over.pointer && over.capacity.available == 8);
        hirsel_core_free((void *)out[0], 8);
        over = hirsel_core_frame_admit(ctx, 17, false);
        assert(!over.pointer && over.capacity.available == 16);
    }
    hirsel_core_limit_exit(ctx);
    assert(!join(ctx, t));
    send_owned(ctx, c.sender, "unread 8");
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
}

static uint8_t supply(Context *ctx, void *result, void *input) {
    HirselCoreHostOutcome port = hirsel_core_provide_net(ctx, *(Word *)input, 0);
    assert(port.value && port.written && !port.status);
    *(Word *)result = port.written;
    return 0;
}

static void port_limits(Context *ctx) {
    const Word room = 131072, cost = room + 672;
    assert(hirsel_core_limit_enter(ctx, 300000).pointer);
    Word stale = 0;
    for (unsigned i = 0; i < 8; ++i) {
        Word handle = join(ctx, spawn(ctx, supply, room));
        assert(handle && handle != stale);
        stale = handle;
        assert(hirsel_core_limit_enter(ctx, cost).pointer);
        HirselCoreHostOutcome live = hirsel_core_provide_net(ctx, room, 0);
        assert(live.written && live.written != stale);
        assert(hirsel_core_port_next(ctx, stale, 19).status == 1);
        HirselCoreCauseCell *causes = hirsel_core_causes_take(ctx);
        assert(causes && hirsel_core_cause_kind(hirsel_core_cause_value(causes)) == 1);
        hirsel_core_causes_drop(causes);
        assert(!hirsel_core_port_next(ctx, live.written, 0).status);
        hirsel_core_hostfile_drop(ctx, live.written);
        assert(!hirsel_core_frame_admit(ctx, room + 1, false).pointer);
        assert(hirsel_core_frame_admit(ctx, room, false).pointer);
        hirsel_core_frame_refund(ctx, room);
        hirsel_core_limit_exit(ctx);
        assert(hirsel_core_frame_admit(ctx, 300000, false).pointer);
        hirsel_core_frame_refund(ctx, 300000);
    }
    hirsel_core_limit_exit(ctx);
}

static uint8_t concurrent_worker(Context *ctx, void *result, void *input) {
    volatile unsigned char frame[4096];
    frame[0] = (unsigned char)(*(Word *)input);
    frame[4095] = frame[0];
    HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, 128, 8, 128, false, 0);
    assert(a.pointer);
    memset(a.pointer, 0x33, 128);
    assert(hirsel_core_direct_yield(ctx));
    hirsel_core_free(a.pointer, 128);
    *(Word *)result = *(Word *)input + frame[4095];
    return 0;
}

enum { MostWords = 8 };
static Word argument_words, result_words, results_dropped;

static void fill_words(Word *p, Word n, Word seed) {
    for (Word i = 0; i < n; ++i) p[i] = seed * 1000 + i + 1;
}

static void check_words(const Word *p, Word n, Word seed) {
    for (Word i = 0; i < n; ++i) assert(p[i] == seed * 1000 + i + 1);
}

static bool drop_argument(Context *ctx, void *value, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx; (void)value; (void)cursor; (void)work;
    return true;
}

static bool drop_words(Context *ctx, void *value, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx; (void)cursor; (void)work;
    check_words(value, result_words, *(Word *)value / 1000);
    ++results_dropped;
    return true;
}

static uint8_t answer_words(Context *ctx, void *result, void *input) {
    Word seed = *(Word *)input / 1000;
    fill_words(result, result_words, seed + 1);
    assert(hirsel_core_direct_yield(ctx));
    check_words(input, argument_words, seed);
    check_words(result, result_words, seed + 1);
    return 0;
}

// Arguments and results of every size on both sides of a task slot's spare room, with
// neighbours live and slots reused, taken by a join or by a drop.
static void value_sizes(Context *ctx) {
    for (argument_words = 1; argument_words <= MostWords; ++argument_words) {
        for (result_words = 1; result_words <= MostWords; ++result_words) {
            HirselCoreTaskLayout layout = {{argument_words * 8, 8, argument_words * 8, drop_argument},
                                           {result_words * 8, 8, result_words * 8, drop_words}};
            HirselCoreTask *tasks[4];
            results_dropped = 0;
            for (Word i = 0; i < 4; ++i) {
                Word argument[MostWords];
                fill_words(argument, argument_words, i + 1);
                HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 65536, argument, answer_words, layout, 0);
                assert(s.task && !s.status);
                tasks[i] = s.task;
            }
            for (unsigned i = 0; i < 3; ++i) assert(hirsel_core_direct_yield(ctx));
            for (Word i = 0; i < 4; ++i) {
                Word answer[MostWords + 1] = {[MostWords] = 7};
                if (i % 2) {
                    assert(!hirsel_core_task_drop(ctx, tasks[i]));
                } else {
                    HirselCoreJoin j = hirsel_core_join(ctx, tasks[i], answer, 0);
                    assert(!j.kind && !j.status && !j.causes && answer[MostWords] == 7);
                    check_words(answer, result_words, i + 2);
                }
            }
            assert(results_dropped == 2);
        }
    }
}

static uint8_t leak_to_parent(Context *ctx, void *result, void *input) {
    Word n = *(Word *)input;
    HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, n, 16, n, false, 0);
    assert(a.pointer);
    memset(a.pointer, 0x77, n);
    *(Word *)result = (Word)a.pointer;
    return 0;
}

enum { Payload = 256 };

static bool drop_payload(Context *ctx, void *value, uint64_t *cursor, HirselCoreWorklist *work) {
    (void)ctx;
    (void)cursor;
    (void)work;
    hirsel_core_free((void *)*(Word *)value, Payload);
    return true;
}

static Word remaining(Context *ctx) {
    HirselCoreAllocation over = hirsel_core_frame_admit(ctx, UINT64_MAX, false);
    assert(!over.pointer);
    return over.capacity.available;
}

static void *shared_lists(Context *ctx, Word n, Word bytes, void **pages) {
    Word lists[16][3], rows[16][4] = {0};
    assert(n <= 16 && bytes % 8 == 0);
    for (Word i = 0; i < n; ++i) {
        Word *p = hirsel_core_alloc_dirty(ctx, NULL, bytes, 16, bytes, false, 0).pointer;
        assert(p);
        p[0] = i;
        p[bytes / 8 - 1] = ~i;
        pages[i] = (void *)((Word)p & -(Word)sysconf(_SC_PAGESIZE));
        lists[i][0] = (Word)p;
        lists[i][1] = lists[i][2] = bytes / 8;
        rows[i][0] = i * sizeof *lists;
        rows[i][2] = rows[i][3] = 8;
    }
    Word cross[5] = {n * sizeof *lists, (Word)rows, n};
    void *node = hirsel_core_shared_new(ctx, lists, cross, cross[0] + 40).node;
    assert(node);
    return node;
}

static void release_measured(Context *ctx, void *node, Word reads) {
    release_clock.ctx = ctx;
    release_clock.reads = 0;
    hirsel_core_shared_release(ctx, node);
    release_clock.ctx = NULL;
    assert(release_clock.reads == reads);
}

static uint8_t release_clock_law(Context *ctx, const HirselCoreProcessConfig *cfg,
                                 HirselCoreMainResult *out) {
    assert(cfg && out && __real_hirsel_core_host_clock_gettime);
    Word cross[] = {8, 0, 0}, value = 0;
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    Word room = remaining(ctx);
    enum { Count = 16, Bytes = 256 << 10 };
    void *pages[Count];
    release_measured(ctx, shared_lists(ctx, Count, 64, pages), 0);
    release_measured(ctx, shared_lists(ctx, Count, Bytes, pages), 0);
    for (Word i = 0; i < Count; ++i) assert(!mapped(pages[i]));
    for (Word n = 1; n <= Count; n *= 2) {
        void *node = shared_lists(ctx, n, Bytes, pages);
        release_measured(ctx, hirsel_core_shared_share(node), 0);
        assert(remaining(ctx) < room);
        release_measured(ctx, node, 1);
        hirsel_core_refunds_drain(ctx);
        assert(remaining(ctx) == room);
        for (Word i = 0; i < n; ++i) assert(mapped(pages[i]));
    }
    Word holders[2][4] = {{0, 3}, {8, 3}};
    Word pair[] = {16, (Word)holders, 2}, single[] = {8, (Word)holders, 1};
    void *children[] = {shared_lists(ctx, Count / 2, Bytes, pages),
                        shared_lists(ctx, Count / 2, Bytes, pages + Count / 2)};
    void *parent = hirsel_core_shared_new(ctx, children, pair, 56).node;
    assert(parent);
    void *root = hirsel_core_shared_new(ctx, &parent, single, 48).node;
    assert(root);
    release_measured(ctx, root, 1);
    hirsel_core_refunds_drain(ctx);
    assert(remaining(ctx) == room);
    void *first = shared_lists(ctx, Count / 2, Bytes, pages);
    release_clock.later = shared_lists(ctx, Count / 2, Bytes, pages + Count / 2);
    release_measured(ctx, first, 2);
    assert(!release_clock.later);
    hirsel_core_refunds_drain(ctx);
    assert(remaining(ctx) == room);
    for (int expired = 0; expired <= 1; ++expired) {
        Word until = nanos(CLOCK_MONOTONIC) + ahead * 1000000000 + 50000000;
        assert(hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, until, 0).kind == 3);
        for (Word i = 0; i < Count; ++i) assert(mapped(pages[i]) == !expired);
        ahead += 2;
    }
    ahead = 0;
    // The headers push sixteen 512 KiB lists over the 8 MiB retention cap.
    Word fit = (8UL << 20) / (2 * Bytes + sysconf(_SC_PAGESIZE));
    release_measured(ctx, shared_lists(ctx, Count, 2 * Bytes, pages), 0);
    release_measured(ctx, shared_lists(ctx, Count, 2 * Bytes, pages), 1);
    for (Word i = 0; i < Count; ++i) assert(mapped(pages[i]) == (i + fit >= Count));
    hirsel_core_refunds_drain(ctx);
    assert(remaining(ctx) == room);
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    return 0;
}

static uint8_t completed_reservations(Context *ctx, const HirselCoreProcessConfig *cfg,
                                      HirselCoreMainResult *out) {
    assert(cfg && out);
    enum { Children = 12, Reservation = 4 << 20, Record = 288 + 8 };
    HirselCoreTask *tasks[Children];
    HirselCoreTaskLayout layout = {{8, 8, 8, NULL}, {8, 8, 8, drop_payload}};
    Word initial = remaining(ctx), n = Payload;
    assert(initial == (32UL << 20) - 288);
    for (Word i = 0; i < Children; ++i) {
        Word before = initial - i * (Record + Payload);
        HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, Reservation, &n, leak_to_parent, layout, 0);
        assert(s.task && !s.status && remaining(ctx) == before - Record - Reservation);
        tasks[i] = s.task;
        assert(hirsel_core_direct_yield(ctx));
        assert(remaining(ctx) == before - Record - Payload);
    }
    for (Word i = 0; i < Children; ++i) {
        Word after = initial - (Children - i - 1) * (Record + Payload);
        if (i % 2) {
            assert(!hirsel_core_task_drop(ctx, tasks[i]));
        } else {
            unsigned char *p = (void *)join(ctx, tasks[i]);
            assert(remaining(ctx) == after - Payload && p[Payload - 1] == 0x77);
            hirsel_core_free(p, Payload);
        }
        assert(remaining(ctx) == after);
    }
    return 0;
}

// A user-mode emulator faults in its own pages while it translates new code.
// Reuse that touches a fresh guest page would fault in every window instead.
static unsigned fault_windows = 1;

static void concurrent_spawn_reuse(Context *ctx) {
    enum { Conc = 32, Rounds = 20 };
    HirselCoreTask *tasks[Conc];
    HirselCoreValueLayout word = {8, 8, 8, NULL};
    HirselCoreTaskLayout layout = {word, word};
    // Warm up the pages these tasks use in cached slabs, and 32 cached stacks. A slab
    // faults in a page at its first use, and may serve several classes before that.
    for (unsigned w = 0; w < 40; ++w) {
        for (Word i = 0; i < Conc; ++i) {
            HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 4096, &i, concurrent_worker, layout, 0);
            assert(s.task && !s.status);
            tasks[i] = s.task;
        }
        for (Word i = 0; i < Conc; ++i) assert(join(ctx, tasks[i]) == 2 * i);
    }

    long faults = 1;
    for (unsigned w = 0; w < fault_windows && faults; ++w) {
        struct rusage ru0, ru1;
        assert(!getrusage(RUSAGE_SELF, &ru0));
        for (unsigned r = 0; r < Rounds; ++r) {
            for (Word i = 0; i < Conc; ++i) {
                HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 4096, &i, concurrent_worker, layout, 0);
                assert(s.task && !s.status);
                tasks[i] = s.task;
            }
            for (Word i = 0; i < Conc; ++i) assert(join(ctx, tasks[i]) == 2 * i);
        }
        assert(!getrusage(RUSAGE_SELF, &ru1));
        faults = ru1.ru_minflt - ru0.ru_minflt;
    }
    assert(faults == 0);

    // Verify a child's slab-backed initial payer safely outlives child context reuse.
    assert(hirsel_core_limit_enter(ctx, 4096).pointer);
    Word ptrs[4];
    for (unsigned i = 0; i < 4; ++i) {
        Word n = 256;
        HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 256, &n, leak_to_parent, layout, 0);
        assert(s.task && !s.status);
        ptrs[i] = join(ctx, s.task);
        assert(ptrs[i]);
    }
    // Spawn and join fresh children while the 4 earlier payers remain pinned.
    for (Word i = 0; i < 8; ++i) {
        HirselCoreSpawn s = hirsel_core_spawn(ctx, 10, 256, &i, concurrent_worker, layout, 0);
        assert(s.task && !s.status);
        assert(join(ctx, s.task) == 2 * i);
    }
    // Budget must still hold the 4 * 256 = 1024 bytes charged to the closed payers.
    assert(!hirsel_core_frame_admit(ctx, 3073, false).pointer);
    for (unsigned i = 0; i < 4; ++i) hirsel_core_free((void *)ptrs[i], 256);
    hirsel_core_refunds_drain(ctx);
    assert(hirsel_core_frame_admit(ctx, 4096, false).pointer);
    hirsel_core_frame_refund(ctx, 4096);
    hirsel_core_limit_exit(ctx);
}

// Exercise nested limit payers and escaping charges once the 96-byte tiny slab is open.
static uint8_t tiny_slab_payers(Context *ctx, void *result, void *input) {
    (void)input;
    void *fill[72];
    for (unsigned i = 0; i < 72; ++i) {
        fill[i] = hirsel_core_alloc(ctx, NULL, 64, 8, 64, false, 0).pointer;
        assert(fill[i]);
    }
    // Now tiny_slab is open; first limit_enter takes from tiny_slab via take_slot fallback,
    // subsequent iterations reuse popped free-list slots in funded_from.
    assert(hirsel_core_limit_enter(ctx, 4096).pointer);
    void *escaped[4];
    for (unsigned i = 0; i < 4; ++i) {
        assert(hirsel_core_limit_enter(ctx, 512).pointer);
        escaped[i] = hirsel_core_alloc(ctx, NULL, 64, 8, 256, false, 0).pointer;
        assert(escaped[i]);
        HirselCoreAllocation over = hirsel_core_frame_admit(ctx, 257, false);
        assert(!over.pointer && over.capacity.available == 256 && over.capacity.requested == 257);
        hirsel_core_limit_exit(ctx);
    }
    // Reuse recycled non-escaping payers while the 4 escaping payers remain pinned.
    for (unsigned i = 0; i < 16; ++i) {
        assert(hirsel_core_limit_enter(ctx, 256).pointer);
        assert(hirsel_core_frame_admit(ctx, 256, false).pointer);
        hirsel_core_frame_refund(ctx, 256);
        hirsel_core_limit_exit(ctx);
    }
    assert(!hirsel_core_frame_admit(ctx, 3073, false).pointer);
    for (unsigned i = 0; i < 4; ++i) hirsel_core_free(escaped[i], 256);
    assert(hirsel_core_frame_admit(ctx, 4096, false).pointer);
    hirsel_core_frame_refund(ctx, 4096);
    hirsel_core_limit_exit(ctx);
    for (unsigned i = 0; i < 72; ++i) hirsel_core_free(fill[i], 64);
    *(Word *)result = 1;
    return 0;
}

enum { Held = 440 };
static Word *held[Held];

static void hold(Context *ctx, Word i, Word n) {
    held[i] = hirsel_core_alloc(ctx, NULL, n, 8, n, false, 0).pointer;
    assert(held[i]);
    for (Word k = 0; k < n / 8; ++k) assert(!held[i][k]);
    held[i][0] = held[i][n / 8 - 1] = i + 1;
}

static void let_go(Word i, Word n) {
    assert(held[i][0] == i + 1 && held[i][n / 8 - 1] == i + 1);
    hirsel_core_free(held[i], n);
    held[i] = NULL;
}

// The blocks fill three slabs and part of a fourth.
static Word blocks_of(Word n) { return n == 64 ? 440 : n == 256 ? 200 : 50; }

static uint8_t hold_many(Context *ctx, void *result, void *input) {
    Word n = *(Word *)input, count = blocks_of(n);
    for (Word i = 0; i < count; ++i) hold(ctx, i, n);
    // Every third one goes back to a slab that mostly has given way.
    for (Word i = 0; i < count; i += 3) let_go(i, n);
    assert(hirsel_core_direct_yield(ctx));
    // The other task returned the next third, so a few slabs are due for reuse.
    for (Word i = 0; i < count; ++i)
        if (!held[i]) hold(ctx, i, n);
    *(Word *)result = count;
    return 0;
}

#if defined(__x86_64__) && !defined(__SANITIZE_ADDRESS__) && !defined(__SANITIZE_THREAD__)
#include "held.c"

// A large list grows by moving its pages, with a recording of the tasks as without.
static void moved_growth(Context *ctx) {
    enum { Size = 4 << 20 };
    unsigned char *old = hirsel_core_alloc(ctx, NULL, Size, 8, Size, false, 0).pointer;
    assert(old);
    memset(old, 0x5a, Size);
    Word carrier[] = {(Word)old, Size, Size}, *block = (Word *)old;
    assert(!madvise((void *)block[-4], block[-3], MADV_DONTDUMP));
    unsigned char *data = hirsel_core_grow_cold(ctx, carrier, 2 * Size, 8, 1, 2 * Size, 2 * Size, Size,
                                                Size, false, 0).pointer;
    assert(data && (Word)data == carrier[0] && carrier[2] == 2 * Size && still_held(data));
    assert(data[0] == 0x5a && data[Size - 1] == 0x5a);
    unsigned char *last = data + 2 * Size - 1;
    mark_held(last);
    hirsel_core_free(data, 2 * Size);
    assert(!still_held(data) && !still_held(last));
}

// Keep a slab and two buffers live while the address space is full. A larger
// request needs the unused tail of the batch back. At idle even an unrelated
// mapping must fit without having to ask the allocator to reclaim it.
static enum { HostPressure, GrantPressure, Idle } batch_release;
static uint8_t batch_room(Context *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    assert(cfg && out);
    Word cross[] = {8, 0, 0}, value = 0;
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    Word room = remaining(ctx);
    hold(ctx, 0, 1024);
    struct rlimit old;
    assert(!getrlimit(RLIMIT_AS, &old));
    struct rlimit full = {mapped_pages() * (Word)sysconf(_SC_PAGESIZE), old.rlim_max};
    assert(!setrlimit(RLIMIT_AS, &full));
    hold(ctx, 1, 12000);
    hold(ctx, 2, 65536);
    // Both buffers must fit in the batch without releasing the rest early.
    int flags = MAP_PRIVATE | MAP_ANONYMOUS;
    assert(mmap(NULL, 524288, PROT_READ | PROT_WRITE, flags, -1, 0) == MAP_FAILED && errno == ENOMEM);
    if (batch_release == HostPressure) {
        hold(ctx, 3, 524288);
        let_go(3, 524288);
    } else {
        if (batch_release == Idle) {
            Word until = nanos(CLOCK_MONOTONIC) + 1500000000;
            assert(hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, until, 0).kind == 3);
        } else {
            Word left = room - 1024 - 12000 - 65536;
            HirselCoreAllocation over = hirsel_core_alloc(ctx, NULL, 524288, 16, left + 1, false, 0);
            assert(!over.pointer && over.capacity.available == left && over.capacity.requested == left + 1);
        }
        void *p = mmap(NULL, 524288, PROT_READ | PROT_WRITE, flags, -1, 0);
        assert(p != MAP_FAILED && !munmap(p, 524288));
    }
    assert(!setrlimit(RLIMIT_AS, &old));
    let_go(2, 65536);
    hold(ctx, 2, 65536);
    let_go(2, 65536);
    let_go(1, 12000);
    let_go(0, 1024);
    assert(remaining(ctx) == room);
    hirsel_core_client_drop(ctx, c.sender);
    assert(!hirsel_core_inbox_drop(ctx, c.receiver));
    // A recording covers the first run of a process, which is this one.
    if (batch_release == HostPressure) moved_growth(ctx);
    return 0;
}
#endif

// A task fills slabs. Another task frees into them while their owner waits, and
// empties them once it has ended. No block is handed out twice, every charge
// comes back and every slab leaves.
static void freed_by_another_task(Context *ctx) {
    enum { Warm = 20, Rounds = 200 };
    const Word sizes[] = {64, 256, 1000};
    Word room = remaining(ctx), pages = 0;
    for (Word round = 0; round < Warm + Rounds; ++round) {
        if (round == Warm) pages = mapped_pages();
        Word n = sizes[round % 3], count = blocks_of(n);
        HirselCoreTask *t = spawn(ctx, hold_many, n);
        assert(hirsel_core_direct_yield(ctx));
        for (Word i = 1; i < count; i += 3) let_go(i, n);
        assert(join(ctx, t) == count);
        for (Word i = 0; i < count; ++i) let_go(i, n);
        hirsel_core_refunds_drain(ctx);
        assert(remaining(ctx) == room);
    }
    // One slab kept in each round would add 800 pages.
    assert(mapped_pages() < pages + 200);
}

static uint8_t tree_node(Context *ctx, void *result, void *input) {
    Word depth = *(Word *)input;
    if (!depth) {
        HirselCoreAllocation a = hirsel_core_alloc(ctx, NULL, 64, 8, 64, false, 0);
        assert(a.pointer);
        *(Word *)a.pointer = 1;
        Word v = *(Word *)a.pointer;
        hirsel_core_free(a.pointer, 64);
        *(Word *)result = v;
        return 0;
    }
    Word next = depth - 1;
    Word sub = (((Word)1 << depth) - 1) * 1024;
    HirselCoreTask *left = spawn_limited(ctx, tree_node, next, sub);
    HirselCoreTask *right = spawn_limited(ctx, tree_node, next, sub);
    *(Word *)result = join(ctx, left) + join(ctx, right);
    return 0;
}

static Word report_field(const char *report, Word len, const char *key) {
    char needle[64];
    int n = snprintf(needle, sizeof needle, "\"%s\":", key);
    assert(n > 0 && (size_t)n < sizeof needle);
    const char *p = strstr(report, needle);
    assert(p && (Word)(p - report) < len);
    char *end = NULL;
    Word value = strtoul(p + n, &end, 10);
    assert(end && end > p + n);
    return value;
}

static uint8_t dirty_leaf(Context *ctx, void *result, void *input) {
    volatile unsigned char buf[16384];
    buf[0] = 0x5a;
    buf[sizeof buf - 1] = 0xa5;
    assert(hirsel_core_direct_yield(ctx));
    *(Word *)result = *(Word *)input + (buf[0] == 0x5a);
    return 0;
}

static uint8_t dirty_teardown_main(Context *ctx, const HirselCoreProcessConfig *cfg,
                                   HirselCoreMainResult *out) {
    assert(cfg && out);
    enum { Pending = 12 };
    HirselCoreTask *tasks[Pending];
    for (Word i = 0; i < Pending; ++i) {
        tasks[i] = spawn_limited(ctx, dirty_leaf, i, 4096);
    }
    for (Word i = 0; i < Pending; ++i) {
        assert(join(ctx, tasks[i]) == i + 1);
    }
    return 0;
}

static uint8_t deep_tree_slab_reuse(Context *ctx, const HirselCoreProcessConfig *cfg,
                                    HirselCoreMainResult *out) {
    assert(cfg && out);
    enum { Depth = 9, Warm = 3, Rounds = 4 };
    Word room = remaining(ctx);
    Word expected = (Word)1 << Depth;
    Word sub = (((Word)1 << (Depth + 1)) - 1) * 1024;
    for (unsigned w = 0; w < Warm; ++w) {
        assert(join(ctx, spawn_limited(ctx, tree_node, Depth, sub)) == expected);
    }
    hirsel_core_refunds_drain(ctx);
    assert(remaining(ctx) == room);
    Word pages = mapped_pages();
    for (unsigned r = 0; r < Rounds; ++r) {
        assert(join(ctx, spawn_limited(ctx, tree_node, Depth, sub)) == expected);
    }
    hirsel_core_refunds_drain(ctx);
    assert(remaining(ctx) == room);
    assert(mapped_pages() < pages + 64);
    return 0;
}

static uint8_t exercise(Context *ctx, const HirselCoreProcessConfig *cfg, HirselCoreMainResult *out) {
    assert(cfg && out);
    assert(join(ctx, spawn(ctx, request, 0)) == 1);
    Word clock = hirsel_core_entry_grant(cfg, 2, 0);
    assert(clock);
    assert(write(2, "clock\n", 6) == 6);
    Word last = nanos(CLOCK_MONOTONIC);
    assert(write(2, "warm\n", 5) == 5);
    for (unsigned i = 0; i < 256; ++i) {
        HirselCoreHostOutcome a = hirsel_core_host_clock(ctx, 11, clock, NULL, 0, 0);
        HirselCoreHostOutcome b = hirsel_core_host_clock(ctx, 11, clock, NULL, 0, 0);
        assert(!a.status && !a.error.tag && !b.status && !b.error.tag);
        assert(last <= a.value && a.value <= b.value);
        last = b.value;
    }
    for (Word i = 1; i <= 100; ++i) assert(join(ctx, spawn(ctx, request, i)) == i + 1);
    assert(write(2, "idle\n", 5) == 5);
    assert(last <= nanos(CLOCK_MONOTONIC));
    Word cross[] = {8, 0, 0}, value = 0;
    HirselCoreChannelNew c = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(c.sender && !c.status);
    HirselCoreChannelNew peers = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    HirselCoreChannelNew full = hirsel_core_conn_new(ctx, 1, 0, cross, 8, 0);
    assert(peers.sender && full.sender);
    HirselCoreTask *rx = blocked(ctx, receive, peers.receiver);
    assert(!hirsel_core_conn_send(ctx, full.sender, &value, 0, false).kind);
    HirselCoreTask *tx = blocked(ctx, send_word, full.sender);
    Word cpu = nanos(CLOCK_THREAD_CPUTIME_ID), start = nanos(CLOCK_MONOTONIC);
    HirselCoreConnReceive r = hirsel_core_conn_receive_until(ctx, c.receiver, &value, 1, 0, start + 100000000, 0);
    Word elapsed = nanos(CLOCK_MONOTONIC) - start;
    cpu = nanos(CLOCK_THREAD_CPUTIME_ID) - cpu;
    assert(r.kind == 3 && elapsed >= 100000000);
    printf("idle wall %lu ns, CPU %lu ns\n", elapsed, cpu);
    assert(write(2, "awake\n", 6) == 6);
    hirsel_core_client_drop(ctx, peers.sender);
    assert(!join(ctx, rx));
    assert(!hirsel_core_inbox_drop(ctx, peers.receiver));
    assert(!hirsel_core_inbox_drop(ctx, full.receiver));
    assert(join(ctx, tx) == 1);
    hirsel_core_client_drop(ctx, full.sender);
    wakeups(ctx, c);
    waiter_sweep(ctx);
    busy_siblings(ctx);
    wake_order(ctx);
    assert(join(ctx, spawn(ctx, nested_joins, 7)) < 7 + ChainBound);
    shared_joins(ctx);
    chain_gives_way(ctx);
    staggered_timers(ctx);
    busy_descriptors(ctx);
    budget_wait(ctx);
    owned_wait(ctx);
    port_limits(ctx);
    idle_stack(ctx, false);
    idle_stack(ctx, true);
    idle_slabs(ctx);
    deep_once(ctx);
    assert(join(ctx, spawn(ctx, exhaust, 1)) == 2);
    concurrent_spawn_reuse(ctx);
    value_sizes(ctx);
    assert(join(ctx, spawn(ctx, tiny_slab_payers, 0)) == 1);
    freed_by_another_task(ctx);
    live_stacks(ctx);
#if defined(__linux__) && defined(__x86_64__)
    bounded_stacks(ctx);
    stack_turns(ctx);
#endif
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "--release-clock")) {
        HirselCoreOsConfig input = {.root_limit = 32UL << 20};
        assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, release_clock_law));
        puts("release clock, refunds and idle expiry passed");
        return 0;
    }
    if (argc == 2 && !strcmp(argv[1], "emulated")) fault_windows = 32;
#ifndef __SANITIZE_ADDRESS__ // Its shadow alone is larger.
    struct rlimit data;
    assert(!getrlimit(RLIMIT_DATA, &data));
    if (data.rlim_cur > (2UL << 30)) data.rlim_cur = 2UL << 30;
    assert(!setrlimit(RLIMIT_DATA, &data));
#endif
    for (int cached = 0; cached < 2; ++cached) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            struct rlimit core = {0, 0};
            assert(!setrlimit(RLIMIT_CORE, &core) && signal(SIGSEGV, SIG_DFL) != SIG_ERR);
            // A recording has room for one run, and that is the parent's.
            assert(!unsetenv("HIRSEL_PROFILE") && !unsetenv("HIRSEL_PROFILE_TASKS"));
            HirselCoreOsConfig alone = {.root_limit = 1UL << 20};
            hirsel_core_os_run_with_sources(&alone, NULL, NULL, cached ? overstep_cached : overstep_new);
            _exit(0);
        }
        int status;
        assert(waitpid(pid, &status, 0) == pid && WIFSIGNALED(status) && WTERMSIG(status) == SIGSEGV);
    }
    HirselCoreEntryRequirement grants[] = {{.kind = 2}, {.kind = 12}};
    HirselCoreOsConfig input = {.root_limit = 32UL << 20, .grant_mask = 1UL << 2 | 1UL << 12,
                                .parameters = grants, .parameters_len = 2};
    if (__real_hirsel_core_host_clock_gettime)
        assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, release_clock_law));
#if defined(__x86_64__) && !defined(__SANITIZE_ADDRESS__) && !defined(__SANITIZE_THREAD__)
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, batch_room));
    batch_release = GrantPressure;
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, batch_room));
    batch_release = Idle;
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, batch_room));
#endif
    assert(!hirsel_core_os_run_with_sources(&input, NULL, NULL, exercise));
    HirselCoreOsConfig parent = {.root_limit = 32UL << 20};
    assert(!hirsel_core_os_run_with_sources(&parent, NULL, NULL, completed_reservations));
    HirselCoreOsConfig observed = {.root_limit = 32UL << 20, .grant_mask = 1UL << 63};
    assert(!hirsel_core_os_run_with_sources(&observed, NULL, NULL, deep_tree_slab_reuse));
    size_t report_len = 0;
    const char *report = (const char *)hirsel_core_memory_report(&report_len);
    assert(report && report_len);
    Word total_tasks = (3 + 4) * (((Word)1 << 10) - 1);
    Word page_size = (Word)sysconf(_SC_PAGESIZE);
    assert(report_field(report, report_len, "task_spawns") == total_tasks);
    assert(report_field(report, report_len, "task_joins") == total_tasks);
    Word stack_maps = report_field(report, report_len, "stack_maps");
    Word stack_reuses = report_field(report, report_len, "stack_reuses");
    assert(stack_maps > 0 && stack_maps <= 512);
    Word stacks = stack_maps + stack_reuses;
    assert(stacks <= total_tasks && report_field(report, report_len, "stack_retires") == stacks);
    Word stack_discards = report_field(report, report_len, "stack_discards");
    assert(stack_discards > 0 && stack_discards <= stacks);
    assert(stack_discards <= total_tasks / 8);
    assert(report_field(report, report_len, "stack_unmaps") == 0);
    assert(report_field(report, report_len, "stack_warm_bytes") >= stacks * page_size);
    Word slab_opens = report_field(report, report_len, "slab_opens");
    assert(slab_opens > 0 && report_field(report, report_len, "slab_closes") == slab_opens);
    assert(report_field(report, report_len, "slab_batch_maps") <= 4);
    assert(report_field(report, report_len, "slab_unmaps") <= 16);
    Word before_teardown = mapped_pages();
    for (unsigned round = 0; round < 4; ++round) {
        HirselCoreOsConfig td = {.root_limit = 4UL << 20};
        assert(!hirsel_core_os_run_with_sources(&td, NULL, NULL, dirty_teardown_main));
    }
    assert(mapped_pages() <= before_teardown + 32);
#ifdef __linux__
    for (int deny_madv = 0; deny_madv < 2; ++deny_madv) {
        pid_t pid = fork();
        assert(pid >= 0);
        if (!pid) {
            assert(!unsetenv("HIRSEL_PROFILE") && !unsetenv("HIRSEL_PROFILE_TASKS"));
            assert(!prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0));
            struct sock_filter filter_pmadv[] = {
                BPF_STMT(BPF_LD | BPF_W | BPF_ABS, (unsigned)offsetof(struct seccomp_data, nr)),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, 440, 0, 1),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOSYS),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_madvise, 0, 3),
                BPF_STMT(BPF_LD | BPF_W | BPF_ABS, (unsigned)offsetof(struct seccomp_data, args[2])),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, 102, 0, 1),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | EINVAL),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
            };
            struct sock_filter filter_both[] = {
                BPF_STMT(BPF_LD | BPF_W | BPF_ABS, (unsigned)offsetof(struct seccomp_data, nr)),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, 440, 0, 1),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOSYS),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, __NR_madvise, 0, 3),
                BPF_STMT(BPF_LD | BPF_W | BPF_ABS, (unsigned)offsetof(struct seccomp_data, args[2])),
                BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, MADV_DONTNEED, 0, 1),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOMEM),
                BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
            };
            struct sock_fprog prog = deny_madv
                ? (struct sock_fprog){.len = sizeof filter_both / sizeof *filter_both, .filter = filter_both}
                : (struct sock_fprog){.len = sizeof filter_pmadv / sizeof *filter_pmadv, .filter = filter_pmadv};
            assert(!prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &prog));
            HirselCoreEntryRequirement fgrants[] = {{.kind = 12}};
            HirselCoreOsConfig cfg = {.root_limit = 16UL << 20,
                                      .grant_mask = (1UL << 12) | (1UL << 63),
                                      .parameters = fgrants,
                                      .parameters_len = 1};
            uint8_t rc = hirsel_core_os_run_with_sources(
                &cfg, NULL, NULL, refused_discards);
            assert(!rc);
            size_t flen = 0;
            const char *frep = (const char *)hirsel_core_memory_report(&flen);
            assert(frep && flen);
            Word maps = report_field(frep, flen, "stack_maps");
            Word reuses = report_field(frep, flen, "stack_reuses");
            Word retires = report_field(frep, flen, "stack_retires");
            Word unmaps = report_field(frep, flen, "stack_unmaps");
            Word discards = report_field(frep, flen, "stack_discards");
            assert(maps + reuses == retires + unmaps);
            assert(reuses == Wave && unmaps == 0 && discards > 0);
            _exit(0);
        }
        int status = 0;
        assert(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    }
#endif
}

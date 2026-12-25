// ThreadSanitizer sees the probe but not the runtime it links, whose own atomics carry
// every handoff between workers. This states the ordering the runtime promises at its
// boundary, one object at a time, so that a handoff it does not promise is still a race.
// A join is the exception: its task names no body here, so it orders after every body
// that has finished.
#include <stddef.h>
#include <stdint.h>

typedef uintptr_t Word;
typedef struct { Word w[2]; } Two;
typedef struct { Word w[3]; } Three;
typedef struct { Word w[4]; } Four;
typedef struct { Word w[7]; } Seven;
typedef struct { Word w[8]; } Layout;

extern void __tsan_acquire(void *);
extern void __tsan_release(void *);

#define BARE __attribute__((no_instrument_function, no_sanitize_thread))
#define ACQUIRE(p) __tsan_acquire((void *)(p))
#define RELEASE(p) __tsan_release((void *)(p))

static char finished;

// The runtime's own calls into libc, on memory whose owner only its atomics decide.
BARE const char *__tsan_default_suppressions(void) {
    return "race:^hirsel_core_host_clock_gettime$\nrace:^finish_helpers$\n";
}

BARE static Word stack_of(void *frame) { return (Word)frame & ~(Word)4095; }

// Linked after the probe and before the runtime, so a higher caller is not the probe.
BARE void __cyg_profile_func_enter(void *body, void *caller) {
    if ((Word)caller < (Word)__cyg_profile_func_enter) return;
    ACQUIRE(body);
    ACQUIRE(stack_of(__builtin_frame_address(0)));
}

BARE void __cyg_profile_func_exit(void *body, void *caller) {
    (void)body;
    if ((Word)caller < (Word)__cyg_profile_func_enter) return;
    RELEASE(&finished);
    RELEASE(stack_of(__builtin_frame_address(0)));
}

// A task that waits may resume on another worker, and is still one sequence of steps.
#define CALL(Ret, name, params, args, before, after) \
    extern Ret __real_hirsel_core_##name params; \
    BARE Ret __wrap_hirsel_core_##name params { \
        char task; \
        before; \
        RELEASE(&task); \
        Ret r = __real_hirsel_core_##name args; \
        ACQUIRE(&task); \
        after; \
        return r; \
    }
#define P2 (Word a, Word b)
#define A2 (a, b)
#define P3 (Word a, Word b, Word c)
#define A3 (a, b, c)
#define P4 (Word a, Word b, Word c, Word d)
#define A4 (a, b, c, d)
#define P5 (Word a, Word b, Word c, Word d, Word e)
#define A5 (a, b, c, d, e)
#define P6 (Word a, Word b, Word c, Word d, Word e, Word f)
#define A6 (a, b, c, d, e, f)
#define P7 (Word a, Word b, Word c, Word d, Word e, Word f, Word g)
#define A7 (a, b, c, d, e, f, g)
#define P8 (Word a, Word b, Word c, Word d, Word e, Word f, Word g, Word h)
#define A8 (a, b, c, d, e, f, g, h)
#define P10 (Word a, Word b, Word c, Word d, Word e, Word f, Word g, Word h, Word i, Word j)
#define A10 (a, b, c, d, e, f, g, h, i, j)
#define NONE (void)0

CALL(Three, spawn, (Word a, Word b, Word c, Word d, Word body, Layout l, Word site),
    (a, b, c, d, body, l, site), RELEASE(body), NONE)
CALL(Four, spawn_unit, P6, A6, RELEASE(*(Word *)e), NONE)
CALL(Four, spawn_unit_on, P7, A7, RELEASE(*(Word *)f), NONE)
CALL(Three, join, P4, A4, NONE, ACQUIRE(&finished))
CALL(Two, try_join, P3, A3, NONE, ACQUIRE(&finished))
CALL(Two, foreign_call, P5, A5, RELEASE(*(Word *)b), ACQUIRE(&finished))
CALL(Two, send, P4, A4, RELEASE(b), NONE)
CALL(Two, conn_send, P5, A5, RELEASE(b), NONE)
CALL(Two, receive, P4, A4, NONE, ACQUIRE(b))
CALL(Two, receive_until, P7, A7, NONE, ACQUIRE(b))
CALL(Two, conn_receive, P5, A5, NONE, ACQUIRE(b))
CALL(Two, direct_yield, (Word a), (a), NONE, NONE)
CALL(Two, io_wait, P7, A7, NONE, NONE)
CALL(Four, host_io, P6, A6, NONE, NONE)
CALL(Four, host_connect, P10, A10, NONE, NONE)
CALL(Seven, host_accept, P6, A6, NONE, NONE)
CALL(Four, host_recv_bounded, P8, A8, NONE, NONE)
CALL(Four, host_send_pair, P8, A8, NONE, NONE)
CALL(Four, host_udp_recv, P8, A8, NONE, NONE)
CALL(Four, host_wait_until, P4, A4, NONE, NONE)
CALL(Four, host_sleep_until, P4, A4, NONE, NONE)
CALL(Four, clock_idle, P3, A3, NONE, NONE)
CALL(Four, clock_advance_to, P4, A4, NONE, NONE)
CALL(Four, port_next, P3, A3, NONE, NONE)
CALL(Three, alloc, P7, A7, NONE, ACQUIRE(r.w[0]))
CALL(Two, alloc_small, P3, A3, NONE, ACQUIRE(r.w[0]))
CALL(Two, free_small, P3, A3, RELEASE(b), NONE)
CALL(Two, free_miss, P3, A3, RELEASE(b), NONE)
CALL(Two, free, P2, A2, RELEASE(a), NONE)
CALL(Two, free_value, P3, A3, RELEASE(b), NONE)

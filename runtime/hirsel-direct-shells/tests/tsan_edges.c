// The runtime built with `--sanitize=thread` reports its own accesses and atomics. These are
// the two things ThreadSanitizer cannot see from them: which stack a worker runs on, and
// mappings made by raw system calls.
#define _GNU_SOURCE
#include <errno.h>
#include <stdint.h>
#include <stdlib.h>
#include <sys/mman.h>

typedef uintptr_t Word;

extern void *__tsan_get_current_fiber(void);
extern void *__tsan_create_fiber(unsigned flags);
extern void __tsan_destroy_fiber(void *fiber);
extern void __tsan_switch_to_fiber(void *fiber, unsigned flags);
extern void __tsan_write8(void *);

#define BARE __attribute__((no_sanitize_thread))

// A thread's own stack has no origin, and a running stack is not suspended.
struct Stack {
    void *fiber;
    Word origin, suspended;
};
static struct Stack stacks[8192];
static size_t used;
static char busy;

BARE static struct Stack *vacant(void) {
    for (size_t i = 0; i < used; i++)
        if (!stacks[i].fiber) return &stacks[i];
    if (used == sizeof stacks / sizeof *stacks) abort();
    return &stacks[used++];
}

// Called on the old stack, just before the switch saves `sp` at `save` and resumes `next`.
// The lock is not instrumented: an edge through it would hide races between workers.
BARE void hirsel_tsan_switch(Word save, Word next, Word sp) {
    __tsan_write8((void *)save);
    void *current = __tsan_get_current_fiber();
    while (__atomic_test_and_set(&busy, __ATOMIC_ACQUIRE)) __builtin_ia32_pause();
    struct Stack *old = NULL, *to = NULL;
    for (size_t i = 0; i < used; i++) {
        struct Stack *s = &stacks[i];
        if (!s->fiber) continue;
        if (s->fiber == current) {
            old = s;
        } else if (s->origin == next || (s->suspended == next && !to)) {
            to = s;
        } else if (s->suspended == sp) {
            // Left by a stack that was abandoned here and since reused.
            if (s->origin) __tsan_destroy_fiber(s->fiber);
            *s = (struct Stack){0};
        }
    }
    if (!old) {
        old = vacant();
        *old = (struct Stack){current, 0, 0};
    }
    old->suspended = sp;
    if (to && to->origin == next) {
        __tsan_destroy_fiber(to->fiber);
        to->fiber = NULL;
    }
    if (!to || !to->fiber) {
        if (!to) to = vacant();
        *to = (struct Stack){__tsan_create_fiber(0), next, 0};
    }
    to->suspended = 0;
    void *fiber = to->fiber;
    __atomic_clear(&busy, __ATOMIC_RELEASE);
    __tsan_switch_to_fiber(fiber, 0);
}

// libc's calls are intercepted, so a reused address starts with no history.
BARE Word hirsel_tsan_mmap(Word at, Word size, Word prot, Word flags, Word fd, Word offset) {
    void *p = mmap((void *)at, size, (int)prot, (int)flags, (int)fd, (off_t)offset);
    return p == MAP_FAILED ? (Word)-errno : (Word)p;
}

// A stack ends with its mapping. ThreadSanitizer would count one left over as a thread, and
// refuse to start others in a forked child.
BARE Word hirsel_tsan_munmap(Word at, Word size) {
    while (__atomic_test_and_set(&busy, __ATOMIC_ACQUIRE)) __builtin_ia32_pause();
    for (size_t i = 0; i < used; i++) {
        struct Stack *s = &stacks[i];
        if (!s->fiber || s->origin <= at || s->origin > at + size) continue;
        __tsan_destroy_fiber(s->fiber);
        *s = (struct Stack){0};
    }
    __atomic_clear(&busy, __ATOMIC_RELEASE);
    return munmap((void *)at, size) ? (Word)-errno : 0;
}

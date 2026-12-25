#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/time.h>

typedef uintptr_t Word;
extern Word hirsel_core_reactor_init(Word, Word, Word, Word);
extern Word hirsel_core_reactor_now(Word);
extern Word hirsel_core_reactor_deadline(Word, Word, Word);
extern Word hirsel_core_reactor_turn(Word, Word, Word, Word);
extern Word hirsel_core_reactor_pending(Word);
extern Word hirsel_core_reactor_stop(Word);
extern Word hirsel_core_reactor_destroy(Word);
extern Word __real_hirsel_core_host_read(Word, Word, Word);

static volatile sig_atomic_t alarms;
static unsigned interrupts;
static void alarmed(int signal) {
    (void)signal;
    ++alarms;
}

// A signal lands inside the timer descriptor's read, which then transfers nothing.
Word __wrap_hirsel_core_host_read(Word fd, Word data, Word n) {
    if (interrupts) {
        --interrupts;
        assert(!raise(SIGALRM));
        return (Word)-EINTR;
    }
    return __real_hirsel_core_host_read(fd, data, n);
}

static Word done[16 * 5];
static void fires(Word r, Word token) {
    Word n;
    while (!(n = hirsel_core_reactor_turn(r, (Word)done, 16, 1))) {}
    if (n != 1) fprintf(stderr, "deadline %zu turned %zd\n", token, (ssize_t)n);
    assert(n == 1 && done[0] == token && !done[1]);
}

int main(void) {
    struct sigaction action = {.sa_handler = alarmed};
    assert(!sigaction(SIGALRM, &action, NULL));
    for (Word mode = 1; mode <= 2; ++mode) {
        Word r = (Word)aligned_alloc(4096, 65536);
        assert(r && !hirsel_core_reactor_init(r, 32, mode, 16));
        alarms = 0;
        interrupts = 3;
        assert(!hirsel_core_reactor_deadline(r, 7, hirsel_core_reactor_now(r) + 2000000));
        fires(r, 7);
        assert(alarms == 3 && !interrupts);

        struct itimerval once = {.it_value = {.tv_usec = 5000}};
        assert(!setitimer(ITIMER_REAL, &once, NULL));
        assert(!hirsel_core_reactor_deadline(r, 8, hirsel_core_reactor_now(r) + 40000000));
        fires(r, 8);
        assert(alarms == 4);

        assert(!hirsel_core_reactor_stop(r));
        while (hirsel_core_reactor_pending(r)) assert(!hirsel_core_reactor_turn(r, (Word)done, 16, 1));
        assert(!hirsel_core_reactor_destroy(r));
        free((void *)r);
    }
    puts("Reactor deadlines fire through interrupted timer reads and waits on both backends");
}

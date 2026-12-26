#define _GNU_SOURCE
#include <assert.h>
#include <errno.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <ucontext.h>
#include <unistd.h>

typedef uintptr_t Word;
extern Word hirsel_core_reactor_init(Word, Word, Word, Word);
extern Word hirsel_core_reactor_submit(Word, Word, Word, Word, Word, Word, Word);
extern Word hirsel_core_reactor_cancel(Word, Word);
extern Word hirsel_core_reactor_turn(Word, Word, Word, Word);
extern Word hirsel_core_reactor_wake(Word, Word);
extern Word hirsel_core_reactor_interrupt(Word, _Bool);
extern Word hirsel_core_reactor_events(Word, Word, Word);
extern Word hirsel_core_reactor_pending(Word);
extern Word hirsel_core_reactor_stop(Word);
extern Word hirsel_core_reactor_destroy(Word);

enum { SLOTS = 4, WRITABLE = 2, RECEIVE = 5, READ = 9 };
enum { CANCELLED = 1, SURVIVOR, WOKEN, WRITER };
enum { SEND = 1, WAKE = 2, POLL = 4 };
enum { URING = 1, EPOLL, SHARED_URING };

// What happens before the stepped call, and what happens at the chosen instruction in it.
static const struct {
    int cancels, before, during;
} steps[] = {
    {1, 0, SEND | WAKE},
    {0, WAKE, SEND},
    {0, SEND, WAKE},
    {1, SEND | WAKE, POLL},
};

static Word r, mode, step;
static int sockets[2], event, selector;
static struct epoll_event rows[SLOTS];
static int found;
static volatile sig_atomic_t now, at, late;

static void peer(int acts) {
    Word scratch;
    if (acts & SEND) assert(write(sockets[1], "x", 1) == 1);
    if (acts & WAKE) assert(!hirsel_core_reactor_wake((Word)event, (Word)&scratch));
    // A poll thread waits on the selector without the lock that covers the cancellation.
    if (acts & POLL) assert((found = epoll_wait(selector, rows, SLOTS, 0)) >= 0);
}

static void stepped(int signal, siginfo_t *info, void *context) {
    (void)signal;
    (void)info;
    if (++now == at) {
        peer(late);
        late = 0;
        ((ucontext_t *)context)->uc_mcontext.gregs[REG_EFL] &= ~0x100L;
    }
}

static void lost(int signal) {
    (void)signal;
    fprintf(stderr, "a waiter never woke: backend %zu, step %zu, instruction %d\n", mode, step, (int)at);
    _exit(1);
}

static struct {
    char byte;
    uint64_t wakes;
    Word result;
    int submitted, completed;
} waits[SLOTS + 1];

static void submit(Word token, Word action, int fd, void *data, Word len) {
    assert(!hirsel_core_reactor_submit(r, token, action, (Word)fd, (Word)data, len, 0));
    ++waits[token].submitted;
}

static Word done[SLOTS][5];
static void record(Word n) {
    assert(n <= SLOTS);
    for (Word i = 0; i < n; ++i) {
        Word token = done[i][0];
        assert(token && token <= SLOTS && ++waits[token].completed == waits[token].submitted);
        waits[token].result = done[i][1];
    }
}

static void finish(Word token) {
    while (waits[token].completed != waits[token].submitted)
        record(hirsel_core_reactor_turn(r, (Word)done, SLOTS, 1));
}

// Every slot is free again and each one only once.
static void refill(void) {
    for (Word token = 1; token <= SLOTS; ++token)
        submit(token, RECEIVE, sockets[0], &waits[token].byte, 1);
    assert(hirsel_core_reactor_submit(r, SLOTS + 1, RECEIVE, (Word)sockets[0], (Word)done, 1, 0) == (Word)-EAGAIN);
    for (Word token = 1; token <= SLOTS; ++token) assert(!hirsel_core_reactor_cancel(r, token));
    for (Word token = 1; token <= SLOTS; ++token) {
        finish(token);
        assert(waits[token].result == (Word)-ECANCELED);
    }
}

// Two receives and a blocked writer share a socket. The receive that armed it last is
// cancelled around the arrival of a byte and a wake. Returns whether the stepped call was still running at the chosen instruction.
static int handoff(void) {
    static char block[4096];
    while (write(sockets[0], block, sizeof block) > 0) {}
    assert(errno == EAGAIN);
    submit(WRITER, WRITABLE, sockets[0], NULL, 0);
    submit(SURVIVOR, RECEIVE, sockets[0], &waits[SURVIVOR].byte, 1);
    submit(CANCELLED, RECEIVE, sockets[0], &waits[CANCELLED].byte, 1);
    submit(WOKEN, READ, event, &waits[WOKEN].wakes, 8);
    assert(!hirsel_core_reactor_turn(r, (Word)done, SLOTS, 0));

    Word n = 0, cancelled = 0;
    peer(steps[step].before);
    late = steps[step].during;
    now = found = 0;
    __asm__ volatile("pushfq; orq $0x100, (%%rsp); popfq" ::: "cc", "memory");
    if (steps[step].cancels) cancelled = hirsel_core_reactor_cancel(r, CANCELLED);
    else n = hirsel_core_reactor_turn(r, (Word)done, SLOTS, 1);
    __asm__ volatile("pushfq; andq $~0x100, (%%rsp); popfq" ::: "cc", "memory");
    int inside = !late;
    peer(late);
    record(n);
    if (found) assert(!hirsel_core_reactor_events(r, (Word)rows, (Word)found));
    if (!steps[step].cancels) cancelled = hirsel_core_reactor_cancel(r, CANCELLED);

    finish(CANCELLED);
    if (cancelled) {
        assert(cancelled == (Word)-ENOENT && waits[CANCELLED].result == 1);
        assert(waits[SURVIVOR].completed != waits[SURVIVOR].submitted);
        peer(SEND);
    } else {
        assert(waits[CANCELLED].result == (Word)-ECANCELED);
    }
    finish(SURVIVOR);
    finish(WOKEN);
    assert(waits[SURVIVOR].result == 1 && waits[WOKEN].result == 8 && waits[WOKEN].wakes == 1);
    assert(waits[WRITER].completed != waits[WRITER].submitted);
    while (read(sockets[1], block, sizeof block) > 0) {}
    finish(WRITER);
    assert(waits[WRITER].result == WRITABLE);
    refill();
    return inside;
}

static int epoll_descriptor(void) {
    for (int fd = 0; fd < 64; ++fd) {
        char path[32], name[32] = {0};
        snprintf(path, sizeof path, "/proc/self/fd/%d", fd);
        if (readlink(path, name, sizeof name - 1) > 0 && !strcmp(name, "anon_inode:[eventpoll]")) return fd;
    }
    return -1;
}

static void backend(void) {
    r = (Word)aligned_alloc(4096, 65536);
    assert(r && !hirsel_core_reactor_init(r, SLOTS, mode == EPOLL ? 2 : 1, 16));
    Word interrupt = mode == SHARED_URING ? hirsel_core_reactor_interrupt(r, 0) : 0;
    assert(interrupt < 64);
    selector = epoll_descriptor();
    assert((selector < 0) == (mode == URING));
    assert(!socketpair(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK, 0, sockets));
    int small = 1;
    assert(!setsockopt(sockets[0], SOL_SOCKET, SO_SNDBUF, &small, sizeof small));
    assert((event = eventfd(0, EFD_NONBLOCK)) >= 0);
    for (step = 0; step < sizeof steps / sizeof *steps; ++step) {
        if (steps[step].during == POLL && selector < 0) continue;
        at = 0;
        do {
            ++at;
            alarm(10);
        } while (handoff());
        assert(at > 100);
    }
    assert(!hirsel_core_reactor_stop(r));
    while (hirsel_core_reactor_pending(r)) assert(!hirsel_core_reactor_turn(r, (Word)done, SLOTS, 1));
    assert(!hirsel_core_reactor_destroy(r));
    free((void *)r);
}

int main(void) {
    struct sigaction trap = {.sa_sigaction = stepped, .sa_flags = SA_SIGINFO};
    struct sigaction stuck = {.sa_handler = lost};
    assert(!sigaction(SIGTRAP, &trap, NULL) && !sigaction(SIGALRM, &stuck, NULL));
    for (mode = URING; mode <= SHARED_URING; ++mode) {
        pid_t child = fork();
        assert(child >= 0);
        if (!child) {
            backend();
            _exit(0);
        }
    }
    int status, bad = 0;
    while (wait(&status) > 0) bad |= status;
    assert(!bad);
    puts("A cancelled receive leaves its byte and a wake to the other waiters at every instruction");
}

#define _GNU_SOURCE
#include "net_linux.h"
#include "sched_linux.h"
#undef NDEBUG
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <pthread.h>
#include <stdalign.h>
#include <stddef.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

_Static_assert(sizeof(struct epoll_event) == 12 && alignof(struct epoll_event) == 1 &&
                   offsetof(struct epoll_event, data) == 4,
               "unexpected x86-64 epoll_event layout");

struct unpark_arg {
    uint32_t *state;
    int wake_fd;
    int64_t result;
};

static void *delayed_unpark(void *raw) {
    struct unpark_arg *arg = (struct unpark_arg *)raw;
    struct timespec pause = {.tv_sec = 0, .tv_nsec = 3000000};
    nanosleep(&pause, NULL);
    arg->result = hs_sched_unpark(arg->state, arg->wake_fd);
    return NULL;
}

static void check_park_word_refusals(int wake_fd) {
    uint32_t word = HS_PARK_EMPTY;
    assert(hs_sched_park_enter(NULL) == -EINVAL);
    assert(hs_sched_park_leave(NULL) == -EINVAL);
    assert(hs_sched_unpark(NULL, wake_fd) == -EINVAL);
    assert(hs_sched_unpark(&word, -1) == -EINVAL);

    // Pre-existing unpark consumes Notified without sleeping or waking eventfd.
    assert(hs_sched_unpark(&word, wake_fd) == 0);
    assert(word == HS_PARK_NOTIFIED);
    assert(hs_sched_wake_drain(wake_fd) == 0);
    assert(hs_sched_park_enter(&word) == 0);
    assert(word == HS_PARK_EMPTY);

    // Entering Parked once succeeds; a repeated enter is refused and never wraps to 0xfffffffe.
    assert(hs_sched_park_enter(&word) == 1);
    assert(word == HS_PARK_PARKED);
    assert(hs_sched_park_enter(&word) == -EBUSY);
    assert(word == HS_PARK_PARKED);

    // Corrupt state is refused cleanly.
    uint32_t corrupt = UINT32_C(0xfffffffe);
    assert(hs_sched_park_enter(&corrupt) == -EINVAL);

    // Leaving clears Parked -> Empty.
    assert(hs_sched_park_leave(&word) == 0);
    assert(word == HS_PARK_EMPTY);
}

static void check_repeated_wakes_and_cross_thread_unpark(int ep, int wake_fd) {
    alignas(4) struct epoll_event events[4];
    // hs_sched_watch_in registers EPOLLET|EPOLLIN only, so no spurious EPOLLOUT occurs.
    assert(hs_net_poll(ep, events, 4, 0) == 0);

    // Five consecutive wake -> poll(-1) -> drain -> poll(0)==0 cycles.
    for (int cycle = 0; cycle < 5; cycle++) {
        assert(hs_sched_wake(wake_fd) == 0);
        assert(hs_net_poll(ep, events, 4, -1) == 1);
        assert(events[0].data.u64 == HS_SCHED_WAKE_TAG);
        assert((events[0].events & EPOLLIN) != 0);
        assert((events[0].events & EPOLLOUT) == 0);
        assert(hs_sched_wake_drain(wake_fd) == 1);
        assert(hs_sched_wake_drain(wake_fd) == 0);
        assert(hs_net_poll(ep, events, 4, 0) == 0);
    }

    // Coalesced double wake drains count 2 cleanly.
    assert(hs_sched_wake(wake_fd) == 0);
    assert(hs_sched_wake(wake_fd) == 0);
    assert(hs_net_poll(ep, events, 4, -1) == 1);
    assert(events[0].data.u64 == HS_SCHED_WAKE_TAG);
    assert(hs_sched_wake_drain(wake_fd) == 2);
    assert(hs_net_poll(ep, events, 4, 0) == 0);

    // Two consecutive cross-thread unparks while genuinely blocked in hs_net_poll(..., -1).
    uint32_t word = HS_PARK_EMPTY;
    for (int round = 0; round < 2; round++) {
        assert(hs_sched_park_enter(&word) == 1);
        struct unpark_arg arg = {.state = &word, .wake_fd = wake_fd, .result = -1};
        pthread_t th;
        assert(pthread_create(&th, NULL, delayed_unpark, &arg) == 0);
        assert(hs_net_poll(ep, events, 4, -1) == 1);
        assert(events[0].data.u64 == HS_SCHED_WAKE_TAG);
        assert(hs_sched_wake_drain(wake_fd) >= 1);
        assert(hs_sched_park_leave(&word) == 0);
        assert(pthread_join(th, NULL) == 0);
        assert(arg.result == 1);
        assert(hs_net_poll(ep, events, 4, 0) == 0);
    }
}

static void check_timerfd_and_loopback_single_poller(int ep, int timer_fd) {
    alignas(4) struct epoll_event events[4];
    int64_t t0 = hs_sched_mono_ns();
    assert(t0 > 0);
    assert(hs_sched_timer_arm(timer_fd, UINT64_MAX) == -EINVAL);

    // Arm absolute monotonic deadline ~5 ms ahead; single blocking poll wakes on TIMER_TAG.
    uint64_t target = (uint64_t)t0 + UINT64_C(5000000);
    assert(hs_sched_timer_arm(timer_fd, target) == 0);
    assert(hs_net_poll(ep, events, 4, -1) == 1);
    assert(events[0].data.u64 == HS_SCHED_TIMER_TAG);
    assert((events[0].events & EPOLLIN) != 0);
    assert(hs_sched_timer_drain(timer_fd) >= 1);
    assert(hs_sched_timer_drain(timer_fd) == 0);
    assert((uint64_t)hs_sched_mono_ns() >= target);
    assert(hs_sched_timer_arm(timer_fd, 0) == 0);
    assert(hs_net_poll(ep, events, 4, 0) == 0);

    // Loopback TCP client socket shares the exact same poller with wake_fd and timer_fd.
    int listener = socket(AF_INET, SOCK_STREAM | SOCK_CLOEXEC, IPPROTO_TCP);
    assert(listener >= 0);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(INADDR_LOOPBACK)};
    socklen_t len = sizeof addr;
    assert(bind(listener, (struct sockaddr *)&addr, len) == 0 && listen(listener, 1) == 0);
    assert(getsockname(listener, (struct sockaddr *)&addr, &len) == 0);
    uint16_t port = ntohs(addr.sin_port);

    int sock = (int)hs_net_tcp4();
    assert(sock >= 0);
    uint64_t sock_tag = UINT64_C(0x0000010001000001);
    assert(hs_sched_watch_in(ep, sock, sock_tag) == -EINVAL);
    int64_t rc = hs_net_connect4(sock, 0x7f000001u, port);
    assert(rc == 0 || rc == -EINPROGRESS);
    assert(hs_net_watch(ep, sock, sock_tag) == 0);

    int connected = 0;
    while (!connected) {
        int64_t n = hs_net_poll(ep, events, 4, -1);
        assert(n >= 1);
        for (int64_t i = 0; i < n; i++) {
            if (events[i].data.u64 == sock_tag && (events[i].events & EPOLLOUT)) {
                connected = 1;
            }
        }
    }
    assert(hs_net_pending_error(sock) == 0 && hs_net_peer(sock) == 0);
    int peer = accept(listener, NULL, NULL);
    assert(peer >= 0);
    assert(send(peer, "hi", 2, 0) == 2);
    assert(shutdown(peer, SHUT_WR) == 0);

    int got_eof = 0;
    while (!got_eof) {
        int64_t n = hs_net_poll(ep, events, 4, -1);
        assert(n >= 1);
        for (int64_t i = 0; i < n; i++) {
            if (events[i].data.u64 == sock_tag && (events[i].events & EPOLLRDHUP)) {
                got_eof = 1;
            }
        }
    }
    char buf[4] = {0};
    assert(hs_net_recv(sock, buf, 4) == 2 && memcmp(buf, "hi", 2) == 0);
    assert(hs_net_recv(sock, buf, 4) == 0);
    assert(hs_net_forget(ep, sock) == 0);
    assert(hs_net_poll(ep, events, 4, 0) == 0);

    close(peer);
    close(sock);
    close(listener);
}

int main(void) {
    alarm(10);
    int ep = (int)hs_net_poller();
    assert(ep >= 0 && fcntl(ep, F_GETFD) == FD_CLOEXEC);
    int wake_fd = (int)hs_sched_eventfd();
    assert(wake_fd >= 0 && fcntl(wake_fd, F_GETFD) == FD_CLOEXEC);
    assert((fcntl(wake_fd, F_GETFL) & O_NONBLOCK) != 0);
    int timer_fd = (int)hs_sched_timerfd();
    assert(timer_fd >= 0 && fcntl(timer_fd, F_GETFD) == FD_CLOEXEC);
    assert((fcntl(timer_fd, F_GETFL) & O_NONBLOCK) != 0);

    assert(hs_sched_watch_in(ep, wake_fd, UINT64_C(0x0000010001000001)) == -EINVAL);
    assert(hs_sched_watch_in(ep, wake_fd, HS_SCHED_WAKE_TAG) == 0);
    assert(hs_sched_watch_in(ep, timer_fd, HS_SCHED_TIMER_TAG) == 0);

    check_park_word_refusals(wake_fd);
    check_repeated_wakes_and_cross_thread_unpark(ep, wake_fd);
    check_timerfd_and_loopback_single_poller(ep, timer_fd);

    assert(hs_net_forget(ep, timer_fd) == 0);
    assert(hs_net_forget(ep, wake_fd) == 0);
    close(timer_fd);
    close(wake_fd);
    close(ep);
    return 0;
}

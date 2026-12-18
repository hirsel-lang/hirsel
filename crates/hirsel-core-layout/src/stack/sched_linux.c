#define _GNU_SOURCE
#include "sched_linux.h"
#include <errno.h>
#include <limits.h>
#include <stdalign.h>
#include <stdbool.h>
#include <stddef.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/timerfd.h>
#include <time.h>
#include <unistd.h>

_Static_assert(sizeof(struct epoll_event) == 12 && alignof(struct epoll_event) == 1 &&
                   offsetof(struct epoll_event, data) == 4,
               "unexpected epoll event layout");
_Static_assert(sizeof(uint32_t) == 4 && alignof(uint32_t) == 4, "unexpected park word layout");

static int64_t result(int64_t rc) {
    return rc < 0 ? -errno : rc;
}

static int64_t drain_counter(int fd) {
    uint64_t count = 0;
    ssize_t rc = read(fd, &count, sizeof count);
    if (rc == (ssize_t)sizeof count) {
        return count > (uint64_t)INT64_MAX ? INT64_MAX : (int64_t)count;
    }
    if (rc < 0) {
        return errno == EAGAIN ? 0 : -errno;
    }
    return -EIO;
}

int64_t hs_sched_eventfd(void) {
    return result(eventfd(0, EFD_NONBLOCK | EFD_CLOEXEC));
}

int64_t hs_sched_watch_in(int ep, int fd, uint64_t tag) {
    if ((tag >> 40) != HS_SCHED_RESERVED_UNIT) {
        return -EINVAL;
    }
    struct epoll_event event = {
        .events = EPOLLET | EPOLLIN,
        .data.u64 = tag,
    };
    return result(epoll_ctl(ep, EPOLL_CTL_ADD, fd, &event));
}

int64_t hs_sched_wake(int wake_fd) {
    uint64_t one = 1;
    ssize_t rc = write(wake_fd, &one, sizeof one);
    if (rc == (ssize_t)sizeof one) {
        return 0;
    }
    if (rc < 0) {
        return errno == EAGAIN ? 0 : -errno;
    }
    return -EIO;
}

int64_t hs_sched_wake_drain(int wake_fd) {
    return drain_counter(wake_fd);
}

int64_t hs_sched_timerfd(void) {
    return result(timerfd_create(CLOCK_MONOTONIC, TFD_NONBLOCK | TFD_CLOEXEC));
}

int64_t hs_sched_timer_arm(int timer_fd, uint64_t abs_mono_ns) {
    if (abs_mono_ns > (uint64_t)INT64_MAX) {
        return -EINVAL;
    }
    struct itimerspec spec = {0};
    int flags = 0;
    if (abs_mono_ns != 0) {
        spec.it_value.tv_sec = (time_t)(abs_mono_ns / UINT64_C(1000000000));
        spec.it_value.tv_nsec = (long)(abs_mono_ns % UINT64_C(1000000000));
        flags = TFD_TIMER_ABSTIME;
    }
    return result(timerfd_settime(timer_fd, flags, &spec, NULL));
}

int64_t hs_sched_timer_drain(int timer_fd) {
    return drain_counter(timer_fd);
}

int64_t hs_sched_mono_ns(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) < 0) {
        return -errno;
    }
    if (ts.tv_sec < 0 || ts.tv_nsec < 0 || ts.tv_nsec >= 1000000000L) {
        return -EOVERFLOW;
    }
    if ((uint64_t)ts.tv_sec > (uint64_t)INT64_MAX / UINT64_C(1000000000)) {
        return -EOVERFLOW;
    }
    uint64_t ns = (uint64_t)ts.tv_sec * UINT64_C(1000000000) + (uint64_t)ts.tv_nsec;
    if (ns > (uint64_t)INT64_MAX) {
        return -EOVERFLOW;
    }
    return (int64_t)ns;
}

// Atomic state machine for the single-owner park word. Never uses unchecked
// fetch_sub, so repeated entry while already Parked is refused with -EBUSY
// instead of decrementing 0xffffffff to 0xfffffffe.
int64_t hs_sched_park_enter(uint32_t *state) {
    if (state == NULL) {
        return -EINVAL;
    }
    uint32_t cur = __atomic_load_n(state, __ATOMIC_RELAXED);
    for (int attempt = 0; attempt < 2; attempt++) {
        if (cur == HS_PARK_PARKED) {
            return -EBUSY;
        }
        if (cur == HS_PARK_NOTIFIED) {
            if (__atomic_compare_exchange_n(state, &cur, HS_PARK_EMPTY, false, __ATOMIC_ACQUIRE,
                                            __ATOMIC_RELAXED)) {
                return 0;
            }
            continue;
        }
        if (cur == HS_PARK_EMPTY) {
            if (__atomic_compare_exchange_n(state, &cur, HS_PARK_PARKED, false, __ATOMIC_ACQUIRE,
                                            __ATOMIC_RELAXED)) {
                return 1;
            }
            continue;
        }
        return -EINVAL;
    }
    return -EBUSY;
}

int64_t hs_sched_park_leave(uint32_t *state) {
    if (state == NULL) {
        return -EINVAL;
    }
    __atomic_exchange_n(state, HS_PARK_EMPTY, __ATOMIC_ACQUIRE);
    return 0;
}

int64_t hs_sched_unpark(uint32_t *state, int wake_fd) {
    if (state == NULL || wake_fd < 0) {
        return -EINVAL;
    }
    uint32_t prev = __atomic_exchange_n(state, HS_PARK_NOTIFIED, __ATOMIC_RELEASE);
    if (prev == HS_PARK_PARKED) {
        int64_t rc = hs_sched_wake(wake_fd);
        return rc < 0 ? rc : 1;
    }
    return 0;
}

#ifndef HIRSEL_SCHED_LINUX_H
#define HIRSEL_SCHED_LINUX_H

#if !defined(__linux__) || !defined(__x86_64__) || !defined(__LP64__)
#error unsupported scheduler target
#endif

#include <stdint.h>

#define HS_SCHED_RESERVED_UNIT UINT64_C(0xffffff)
#define HS_SCHED_WAKE_TAG UINT64_C(0xffffff0000000001)
#define HS_SCHED_TIMER_TAG UINT64_C(0xffffff0000000002)

#define HS_PARK_EMPTY UINT32_C(0)
#define HS_PARK_NOTIFIED UINT32_C(1)
#define HS_PARK_PARKED UINT32_C(0xffffffff)

// Only constructors transfer descriptor ownership. All other descriptors and
// state pointers are borrowed for one call. Negative results are -errno.
#pragma GCC visibility push(hidden)
int64_t hs_sched_eventfd(void);
int64_t hs_sched_watch_in(int ep, int fd, uint64_t tag);
int64_t hs_sched_wake(int wake_fd);
int64_t hs_sched_wake_drain(int wake_fd);
int64_t hs_sched_timerfd(void);
int64_t hs_sched_timer_arm(int timer_fd, uint64_t abs_mono_ns);
int64_t hs_sched_timer_drain(int timer_fd);
int64_t hs_sched_mono_ns(void);
int64_t hs_sched_park_enter(uint32_t *state);
int64_t hs_sched_park_leave(uint32_t *state);
int64_t hs_sched_unpark(uint32_t *state, int wake_fd);
#pragma GCC visibility pop
#endif

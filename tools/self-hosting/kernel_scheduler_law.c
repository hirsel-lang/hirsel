#include <assert.h>
#include <errno.h>
#include <limits.h>
#include <stddef.h>
#include <stdint.h>
#include <sys/epoll.h>

#ifdef NDEBUG
#error assertions required
#endif

extern int64_t hirsel_kernel_sched_poll(int, struct epoll_event *, int, int);
extern int64_t hirsel_kernel_sched_event(const struct epoll_event *, int64_t, uint64_t, uint64_t *);

_Static_assert(sizeof(struct epoll_event) == 12 && _Alignof(struct epoll_event) == 1 &&
               offsetof(struct epoll_event, data) == 4, "packed epoll events");

int main(void) {
    _Alignas(4) struct epoll_event slots[64];
    for (unsigned i = 0; i < 64; ++i) {
        slots[i].events = UINT32_MAX - i;
        slots[i].data.u64 = UINT64_MAX - ((uint64_t)i << 37) - i;
    }
    for (int n = 0; n <= 64; ++n) {
        for (int i = 0; i < n; ++i) {
            uint64_t tag = 0;
            assert(hirsel_kernel_sched_event(slots, n, i, &tag) == slots[i].events);
            assert(tag == slots[i].data.u64);
        }
        uint64_t tag = 17;
        assert(hirsel_kernel_sched_event(NULL, n, n, &tag) == -EINVAL);
        assert(hirsel_kernel_sched_event(NULL, n, UINT64_MAX, &tag) == -EINVAL);
        assert(tag == 17);
    }
    for (int64_t n = -4095; n < 0; ++n)
        assert(hirsel_kernel_sched_event(NULL, n, 0, NULL) == -EINVAL);
    assert(hirsel_kernel_sched_event(NULL, 65, 0, NULL) == -EINVAL);
    assert(hirsel_kernel_sched_event(NULL, INT64_MAX, 0, NULL) == -EINVAL);
    int bad[] = {INT_MIN, -1, 0, 65, INT_MAX};
    for (size_t i = 0; i < sizeof bad / sizeof *bad; ++i)
        assert(hirsel_kernel_sched_poll(-1, slots, bad[i], 0) == -EINVAL);
    assert(hirsel_kernel_sched_poll(-1, slots, 64, 0) == -EBADF);
    assert(hirsel_kernel_sched_poll(-1, slots, 1, 1) == -EINVAL);
}

#if defined(__linux__) && (defined(__x86_64__) || defined(__aarch64__))
#include <errno.h>
#include <fcntl.h>
#include <unistd.h>
#include "resolver_stream.h"

#pragma GCC visibility push(hidden)
// Single-threaded startup. An already claimed slot is not ours to close.
int hs_resolver_take(int *owned) {
    int flags = fcntl(4, F_GETFD);
    if (flags < 0 || (flags & FD_CLOEXEC)) return EBADF;
    if (fcntl(4, F_SETFD, flags | FD_CLOEXEC) < 0) {
        close(4);
        return EBADF;
    }
    int error = hs_resolver_validate(4);
    if (error) {
        close(4);
        return error;
    }
    *owned = 4;
    return 0;
}
#pragma GCC visibility pop
#endif

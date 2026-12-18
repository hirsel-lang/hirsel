#define __APPLE_USE_RFC_3542
#include "net_darwin.h"
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

extern int pthread_fchdir_np(int);

static int configure(int fd) {
    if (fd < 0) return -1;
    int on = 1;
    if (fcntl(fd, F_SETFD, FD_CLOEXEC) == 0 && fcntl(fd, F_SETFL, O_NONBLOCK) == 0 &&
        setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on) == 0) return fd;
    int code = errno;
    close(fd);
    errno = code;
    return -1;
}

static int open_socket(int family, int kind, int protocol) {
    return configure(socket(family, kind, protocol));
}

static int accept_child(int fd, struct sockaddr *addr, socklen_t *len) {
    return configure(accept(fd, addr, len));
}

static uint64_t network_word(uint64_t word) {
    return __builtin_bswap64(word);
}

static int open_parent(int dir, const char *path) {
    int fd = openat(dir, path, O_SEARCH | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW_ANY | O_RESOLVE_BENEATH);
    if (fd >= 0) return fd;
    return errno == ELOOP || errno == ENOTDIR || errno == EXDEV || errno == ENOTCAPABLE
               ? -EACCES : -errno;
}

#include "net_posix.inc"

_Static_assert(sizeof(struct sockaddr_un) == 106, "unexpected Unix address");

int64_t hs_net_unix_pin(int parent, const void *leaf, uint64_t len, struct hs_net_target *out) {
    if (!leaf_ok(leaf, len)) return -EACCES;
    struct hs_net_target target = {0};
    memcpy(target.name, leaf, len);
    struct stat st;
    if (fstatat(parent, target.name, &st, AT_SYMLINK_NOFOLLOW)) return -errno;
    if (!S_ISSOCK(st.st_mode)) return -EACCES;
    target.dev = st.st_dev;
    target.ino = st.st_ino;
    *out = target;
    return 0;
}

static int private_name(char *name, const char *prefix) {
    uint8_t random[16];
    if (getentropy(random, sizeof random)) return -errno;
    static const char digits[] = "0123456789abcdef";
    size_t i = strlen(prefix);
    memcpy(name, prefix, i);
    for (size_t j = 0; j < sizeof random; ++j) {
        name[i++] = digits[random[j] >> 4];
        name[i++] = digits[random[j] & 15];
    }
    name[i] = 0;
    return 0;
}

static socklen_t address_un(struct sockaddr_un *addr, const char *name) {
    size_t n = strlen(name) + 1;
    addr->sun_len = offsetof(struct sockaddr_un, sun_path) + n;
    addr->sun_family = AF_UNIX;
    memcpy(addr->sun_path, name, n);
    return addr->sun_len;
}

static void restore_directory(void) {
    if (pthread_fchdir_np(-1)) abort();
}

int64_t hs_net_unix_bind(int fd, int parent, const void *leaf, uint64_t len) {
    if (!leaf_ok(leaf, len)) return -EACCES;
    char name[104] = {0}, temp[64];
    memcpy(name, leaf, len);
    int rc = private_name(temp, ".hirsel-bind-");
    if (rc < 0) return rc;
    struct sockaddr_un addr;
    socklen_t size = address_un(&addr, temp);
    if (pthread_fchdir_np(parent)) return -errno;
    do {
        rc = result(bind(fd, (const struct sockaddr *)&addr, size));
    } while (rc == -EINTR);
    restore_directory();
    if (rc < 0) return rc;
    if (!renameatx_np(parent, temp, parent, name, RENAME_EXCL)) return 0;
    rc = errno == EEXIST ? -EADDRINUSE : -errno;
    unlinkat(parent, temp, 0);
    return rc;
}

// Darwin follows a final symlink. Name only a verified hard link inside a
// private, search-only directory, and keep that directory pinned through I/O.
static int64_t reach(int fd, int parent, const struct hs_net_target *target,
                     const void *data, uint64_t len, int sending) {
    char dir[64];
    int64_t rc = private_name(dir, ".hirsel-connect-");
    if (rc < 0) return rc;
    if (mkdirat(parent, dir, 0700)) return -errno;
    int held = openat(parent, dir, O_RDONLY | O_DIRECTORY | O_CLOEXEC | O_NOFOLLOW);
    if (held < 0) {
        rc = -errno;
    } else {
        struct stat st;
        if (linkat(parent, target->name, held, "s", 0)) {
            rc = -errno;
        } else {
            if (fchmod(held, 0100) || fstatat(held, "s", &st, AT_SYMLINK_NOFOLLOW) ||
                !S_ISSOCK(st.st_mode) || (uint64_t)st.st_dev != target->dev ||
                st.st_ino != target->ino || pthread_fchdir_np(held)) {
                rc = -EACCES;
            } else {
                struct sockaddr_un addr;
                socklen_t size = address_un(&addr, "s");
                const struct sockaddr *sa = (const struct sockaddr *)&addr;
                rc = sending ? result(sendto(fd, data, len, MSG_DONTWAIT | MSG_NOSIGNAL, sa, size))
                             : result(connect(fd, sa, size));
                restore_directory();
            }
            fchmod(held, 0700);
            unlinkat(held, "s", 0);
        }
        close(held);
    }
    unlinkat(parent, dir, AT_REMOVEDIR);
    return rc;
}

int64_t hs_net_unix_connect(int fd, int parent, const struct hs_net_target *target) {
    return reach(fd, parent, target, NULL, 0, 0);
}

int64_t hs_net_unix_send_to(int fd, int parent, const struct hs_net_target *target,
                            const void *data, uint64_t len) {
    if (len > SSIZE_MAX) return -EINVAL;
    return reach(fd, parent, target, data, len, 1);
}

int64_t hs_net_unix_recv(int fd, void *out, uint64_t room) {
    if (room > SSIZE_MAX) return -EINVAL;
    int whole;
    socklen_t len = sizeof whole;
    if (getsockopt(fd, SOL_SOCKET, SO_NREAD, &whole, &len)) return -errno;
    if (!whole) {
        if (recv(fd, NULL, 0, MSG_PEEK | MSG_DONTWAIT) < 0) return -errno;
        if (getsockopt(fd, SOL_SOCKET, SO_NREAD, &whole, &len)) return -errno;
    }
    ssize_t n = recv(fd, out, room, MSG_DONTWAIT);
    if (n < 0) return -errno;
    return n > whole ? n : whole;
}

_Static_assert(sizeof(struct kevent) == 32 && offsetof(struct kevent, filter) == 8 &&
                   offsetof(struct kevent, udata) == 24,
               "unexpected kqueue event layout");

int64_t hs_net_poller(void) {
    int ep = kqueue();
    if (ep < 0) return -errno;
    if (!fcntl(ep, F_SETFD, FD_CLOEXEC)) return ep;
    int code = errno;
    close(ep);
    return -code;
}

static int filters(int ep, int fd, uint64_t tag, unsigned flags) {
    struct kevent changes[2], replies[2];
    EV_SET(&changes[0], fd, EVFILT_READ, flags | EV_RECEIPT, 0, 0, (void *)(uintptr_t)tag);
    EV_SET(&changes[1], fd, EVFILT_WRITE, flags | EV_RECEIPT, 0, 0, (void *)(uintptr_t)tag);
    int count = kevent(ep, changes, 2, replies, 2, NULL);
    if (count < 0) return -errno;
    if (count != 2) return -EIO;
    for (int i = 0; i < count; ++i) {
        if (!(replies[i].flags & EV_ERROR)) return -EIO;
        if (replies[i].data) return -replies[i].data;
    }
    return 0;
}

int64_t hs_net_forget(int ep, int fd) {
    return filters(ep, fd, 0, EV_DELETE);
}

int64_t hs_net_watch(int ep, int fd, uint64_t tag) {
    int rc = filters(ep, fd, tag, EV_ADD | EV_CLEAR);
    if (rc) hs_net_forget(ep, fd);
    return rc;
}

int64_t hs_net_poll(int ep, struct kevent *out, int capacity, int timeout_ms) {
    if (capacity <= 0 || (timeout_ms != -1 && timeout_ms != 0)) return -EINVAL;
    const struct timespec now = {0};
    return result(kevent(ep, NULL, 0, out, capacity, timeout_ms ? NULL : &now));
}

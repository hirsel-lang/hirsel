#define _GNU_SOURCE
#include "net_linux.h"
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <linux/openat2.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <sched.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/un.h>
#include <linux/errqueue.h>
#include <linux/net_tstamp.h>
#include <unistd.h>

_Static_assert(sizeof(struct epoll_event) == 12 && offsetof(struct epoll_event, data) == 4,
               "unexpected epoll event layout");

static int64_t result(int64_t rc) {
    return rc < 0 ? -errno : rc;
}

int64_t hs_net_tcp4(void) {
    return result(socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_TCP));
}

int64_t hs_net_tcp6(void) {
    return result(socket(AF_INET6, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_TCP));
}

int64_t hs_net_nodelay(int fd) {
    int on = 1;
    return result(setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &on, sizeof on));
}

int64_t hs_net_v6only(int fd) {
    int on = 1;
    return result(setsockopt(fd, IPPROTO_IPV6, IPV6_V6ONLY, &on, sizeof on));
}

static struct sockaddr_in address4(uint32_t ip, uint16_t port) {
    return (struct sockaddr_in){
        .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(ip),
    };
}

static struct sockaddr_in6 address6(uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = {.sin6_family = AF_INET6, .sin6_port = htons(port)};
    uint64_t words[] = {htobe64(hi), htobe64(lo)};
    memcpy(&addr.sin6_addr, words, sizeof words);
    return addr;
}

int64_t hs_net_connect4(int fd, uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = address4(ip, port);
    return result(connect(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_connect6(int fd, uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = address6(hi, lo, port);
    return result(connect(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_pending_error(int fd) {
    int code;
    socklen_t len = sizeof code;
    if (getsockopt(fd, SOL_SOCKET, SO_ERROR, &code, &len)) return -errno;
    return len == sizeof code ? code : -EIO;
}

int64_t hs_net_peer(int fd) {
    struct sockaddr_storage addr;
    socklen_t len = sizeof addr;
    return result(getpeername(fd, (struct sockaddr *)&addr, &len));
}

int64_t hs_net_send_pair(int fd, const void *a, uint64_t an, const void *b, uint64_t bn) {
    if (an > SSIZE_MAX || bn > SSIZE_MAX - an) return -EINVAL;
    struct iovec spans[] = {{(void *)a, an}, {(void *)b, bn}};
    struct msghdr msg = {.msg_iov = spans, .msg_iovlen = 2};
    return result(sendmsg(fd, &msg, MSG_DONTWAIT | MSG_NOSIGNAL));
}

int64_t hs_net_recv(int fd, void *out, uint64_t room) {
    if (room > SSIZE_MAX) return -EINVAL;
    return result(recv(fd, out, room, MSG_DONTWAIT));
}

int64_t hs_net_shutdown_write(int fd) {
    return result(shutdown(fd, SHUT_WR));
}

_Static_assert(sizeof(struct hs_net_address) == 24 && offsetof(struct hs_net_address, port) == 16 &&
                   offsetof(struct hs_net_address, family) == 18,
               "unexpected address layout");

int64_t hs_net_udp4(void) {
    return result(socket(AF_INET, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_UDP));
}

int64_t hs_net_udp6(void) {
    return result(socket(AF_INET6, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, IPPROTO_UDP));
}

int64_t hs_net_reuse_address(int fd) {
    int on = 1;
    return result(setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &on, sizeof on));
}

int64_t hs_net_bind4(int fd, uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = address4(ip, port);
    return result(bind(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_bind6(int fd, uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = address6(hi, lo, port);
    return result(bind(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_listen(int fd, uint16_t backlog) {
    return result(listen(fd, backlog));
}

union endpoint {
    struct sockaddr any;
    struct sockaddr_in v4;
    struct sockaddr_in6 v6;
};

static int decode(const union endpoint *addr, socklen_t len, struct hs_net_address *out) {
    if (len == sizeof addr->v4 && addr->any.sa_family == AF_INET) {
        *out = (struct hs_net_address){.lo = ntohl(addr->v4.sin_addr.s_addr),
                                       .port = ntohs(addr->v4.sin_port)};
    } else if (len == sizeof addr->v6 && addr->any.sa_family == AF_INET6) {
        uint64_t words[2];
        memcpy(words, &addr->v6.sin6_addr, sizeof words);
        *out = (struct hs_net_address){.hi = be64toh(words[0]),
                                       .lo = be64toh(words[1]),
                                       .port = ntohs(addr->v6.sin6_port),
                                       .family = 1};
    } else {
        return -EAFNOSUPPORT;
    }
    return 0;
}

int64_t hs_net_accept(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    int child = accept4(fd, &addr.any, &len, SOCK_NONBLOCK | SOCK_CLOEXEC);
    if (child < 0) return -errno;
    int rc = decode(&addr, len, out);
    if (rc < 0) {
        close(child);
        return rc;
    }
    return child;
}

int64_t hs_net_local_address(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    if (getsockname(fd, &addr.any, &len)) return -errno;
    return decode(&addr, len, out);
}

int64_t hs_net_peer_address(int fd, struct hs_net_address *out) {
    union endpoint addr;
    socklen_t len = sizeof addr;
    if (getpeername(fd, &addr.any, &len)) return -errno;
    return decode(&addr, len, out);
}

_Static_assert(sizeof(struct hs_net_stamp) == 40 && offsetof(struct hs_net_stamp, seq) == 32,
               "unexpected timestamp layout");

int64_t hs_net_stamp_mode(int fd, uint32_t flags) {
    const uint32_t valid = SOF_TIMESTAMPING_SOFTWARE | SOF_TIMESTAMPING_RAW_HARDWARE |
                           SOF_TIMESTAMPING_RX_SOFTWARE | SOF_TIMESTAMPING_RX_HARDWARE |
                           SOF_TIMESTAMPING_OPT_ID | SOF_TIMESTAMPING_OPT_TSONLY;
    if (flags & ~valid) return -EINVAL;
    return result(setsockopt(fd, SOL_SOCKET, SO_TIMESTAMPING, &flags, sizeof flags));
}

int64_t hs_net_send_stamped(int fd, const void *a, uint64_t an, const void *b, uint64_t bn,
                            uint32_t flags) {
    const uint32_t valid = SOF_TIMESTAMPING_TX_SCHED | SOF_TIMESTAMPING_TX_ACK |
                           SOF_TIMESTAMPING_TX_SOFTWARE | SOF_TIMESTAMPING_TX_HARDWARE;
    if (!flags || flags & ~valid || an > SSIZE_MAX || bn > SSIZE_MAX - an) return -EINVAL;
    struct iovec spans[] = {{(void *)a, an}, {(void *)b, bn}};
    _Alignas(struct cmsghdr) unsigned char control[CMSG_SPACE(sizeof flags)] = {0};
    struct msghdr msg = {.msg_iov = spans, .msg_iovlen = 2,
                         .msg_control = control, .msg_controllen = sizeof control};
    struct cmsghdr *c = CMSG_FIRSTHDR(&msg);
    c->cmsg_level = SOL_SOCKET;
    c->cmsg_type = SO_TIMESTAMPING;
    c->cmsg_len = CMSG_LEN(sizeof flags);
    memcpy(CMSG_DATA(c), &flags, sizeof flags);
    return result(sendmsg(fd, &msg, MSG_DONTWAIT | MSG_NOSIGNAL));
}

static int64_t recv_time(int fd, void *out, size_t room, int queue, struct hs_net_stamp *stamp) {
    struct iovec span = {out, room};
    _Alignas(struct cmsghdr) unsigned char control[512];
    struct msghdr msg = {.msg_iov = &span, .msg_iovlen = queue ? 0 : 1,
                         .msg_control = control, .msg_controllen = sizeof control};
    ssize_t n = recvmsg(fd, &msg, MSG_DONTWAIT | (queue ? MSG_ERRQUEUE : 0));
    if (n < 0) return -errno;
    struct hs_net_stamp event = {.stage = UINT32_MAX};
    if (!(msg.msg_flags & MSG_CTRUNC)) {
        for (struct cmsghdr *c = CMSG_FIRSTHDR(&msg); c; c = CMSG_NXTHDR(&msg, c)) {
            if (c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_TIMESTAMPING &&
                c->cmsg_len >= CMSG_LEN(sizeof(struct scm_timestamping))) {
                struct scm_timestamping times;
                memcpy(&times, CMSG_DATA(c), sizeof times);
                event.sw_sec = times.ts[0].tv_sec;
                event.sw_nsec = times.ts[0].tv_nsec;
                event.hw_sec = times.ts[2].tv_sec;
                event.hw_nsec = times.ts[2].tv_nsec;
            }
            if (queue && ((c->cmsg_level == IPPROTO_IP && c->cmsg_type == IP_RECVERR) ||
                          (c->cmsg_level == IPPROTO_IPV6 && c->cmsg_type == IPV6_RECVERR)) &&
                c->cmsg_len >= CMSG_LEN(sizeof(struct sock_extended_err))) {
                struct sock_extended_err err;
                memcpy(&err, CMSG_DATA(c), sizeof err);
                if (err.ee_origin == SO_EE_ORIGIN_TIMESTAMPING) {
                    event.seq = err.ee_data;
                    event.stage = err.ee_info;
                }
            }
        }
    }
    *stamp = event;
    return n;
}

int64_t hs_net_recv_stamped(int fd, void *out, uint64_t room, struct hs_net_stamp *stamp) {
    if (!room || room > SSIZE_MAX) return -EINVAL;
    return recv_time(fd, out, room, 0, stamp);
}

int64_t hs_net_tx_event(int fd, struct hs_net_stamp *stamp) {
    return recv_time(fd, NULL, 0, 1, stamp);
}

int64_t hs_net_unix_stream(void) {
    return result(socket(AF_UNIX, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0));
}

int64_t hs_net_unix_datagram(void) {
    return result(socket(AF_UNIX, SOCK_DGRAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0));
}

static int leaf_ok(const char *name, size_t n) {
    return n && n < sizeof(((struct sockaddr_un *)0)->sun_path) &&
           !(n == 1 && name[0] == '.') && !(n == 2 && !memcmp(name, "..", 2)) &&
           !memchr(name, '/', n) && !memchr(name, 0, n);
}

static int confined(int dir, const char *path, int directory) {
    const struct open_how how = {
        .flags = O_PATH | O_CLOEXEC | (directory ? O_DIRECTORY : 0),
        .resolve = RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS,
    };
    int pin = syscall(SYS_openat2, dir, path, &how, sizeof how);
    if (pin >= 0) return pin;
    return errno == ELOOP || errno == ENOTDIR || errno == EXDEV ? -EACCES : -errno;
}

int64_t hs_net_unix_parent(int root, const void *path, uint64_t len) {
    char name[sizeof(((struct sockaddr_un *)0)->sun_path)];
    if (!len || len >= sizeof name) return -EACCES;
    memcpy(name, path, len);
    size_t start = 0;
    for (size_t i = 0; i <= len; ++i) {
        if (i == len || name[i] == '/') {
            if (!leaf_ok(name + start, i - start)) return -EACCES;
            if (i == len) break;
            start = i + 1;
        }
    }
    if (!start) return confined(root, ".", 1);
    name[start - 1] = 0;
    return confined(root, name, 1);
}

int64_t hs_net_unix_pin(int parent, const void *leaf, uint64_t len) {
    char name[sizeof(((struct sockaddr_un *)0)->sun_path)];
    if (!leaf_ok(leaf, len)) return -EACCES;
    memcpy(name, leaf, len);
    name[len] = 0;
    int pin = confined(parent, name, 0);
    if (pin < 0) return pin;
    struct stat st;
    int rc = fstat(pin, &st) ? -errno : S_ISSOCK(st.st_mode) ? 0 : -EACCES;
    if (!rc) return pin;
    close(pin);
    return rc;
}

struct bind_call {
    int fd, parent, status;
    socklen_t len;
    struct sockaddr_un addr;
};

static int bind_relative(void *ptr) {
    struct bind_call *call = ptr;
    int rc = fchdir(call->parent);
    if (!rc) {
        do {
            rc = bind(call->fd, (struct sockaddr *)&call->addr, call->len);
        } while (rc < 0 && errno == EINTR);
    }
    call->status = rc < 0 ? -errno : 0;
    return 0;
}

int64_t hs_net_unix_bind(int fd, int parent, const void *leaf, uint64_t len) {
    if (!leaf_ok(leaf, len)) return -EACCES;
    struct bind_call call = {
        .fd = fd, .parent = parent, .status = -EIO, .addr.sun_family = AF_UNIX,
        .len = offsetof(struct sockaddr_un, sun_path) + len + 1,
    };
    memcpy(call.addr.sun_path, leaf, len);
    // CLONE_VFORK suspends this thread until the helper exits. Its private cwd
    // permits every legal leaf length, including names too long for a proc prefix.
    const size_t size = 65536;
    void *stack = mmap(NULL, size, PROT_READ | PROT_WRITE,
                       MAP_PRIVATE | MAP_ANONYMOUS | MAP_STACK, -1, 0);
    if (stack == MAP_FAILED) return -errno;
    uint64_t saved, all = UINT64_MAX;
    int rc = syscall(SYS_rt_sigprocmask, SIG_SETMASK, &all, &saved, sizeof saved);
    if (!rc) {
        int flags = CLONE_VM | CLONE_VFORK | CLONE_SIGHAND | CLONE_FILES | CLONE_THREAD;
        int tid = clone(bind_relative, (char *)stack + size, flags, &call);
        rc = tid < 0 ? -errno : call.status;
        syscall(SYS_rt_sigprocmask, SIG_SETMASK, &saved, NULL, sizeof saved);
    } else {
        rc = -errno;
    }
    munmap(stack, size);
    return rc;
}

static socklen_t pinned_name(int target, struct sockaddr_un *addr) {
    addr->sun_family = AF_UNIX;
    int n = snprintf(addr->sun_path, sizeof addr->sun_path, "/proc/self/fd/%d", target);
    return offsetof(struct sockaddr_un, sun_path) + n + 1;
}

int64_t hs_net_unix_connect(int fd, int target) {
    struct sockaddr_un addr;
    socklen_t len = pinned_name(target, &addr);
    return result(connect(fd, (const struct sockaddr *)&addr, len));
}

int64_t hs_net_unix_accept(int fd) {
    return result(accept4(fd, NULL, NULL, SOCK_NONBLOCK | SOCK_CLOEXEC));
}

int64_t hs_net_unix_send_to(int fd, int target, const void *data, uint64_t len) {
    if (len > SSIZE_MAX) return -EINVAL;
    struct sockaddr_un addr;
    socklen_t size = pinned_name(target, &addr);
    return result(sendto(fd, data, len, MSG_DONTWAIT | MSG_NOSIGNAL,
                         (const struct sockaddr *)&addr, size));
}

int64_t hs_net_unix_recv(int fd, void *out, uint64_t room) {
    if (room > SSIZE_MAX) return -EINVAL;
    return result(recv(fd, out, room, MSG_DONTWAIT | MSG_TRUNC));
}

int64_t hs_net_poller(void) {
    return result(epoll_create1(EPOLL_CLOEXEC));
}

int64_t hs_net_watch(int ep, int fd, uint64_t tag) {
    struct epoll_event event = {
        .events = EPOLLET | EPOLLIN | EPOLLOUT | EPOLLRDHUP, .data.u64 = tag,
    };
    return result(epoll_ctl(ep, EPOLL_CTL_ADD, fd, &event));
}

int64_t hs_net_forget(int ep, int fd) {
    return result(epoll_ctl(ep, EPOLL_CTL_DEL, fd, NULL));
}

int64_t hs_net_poll(int ep, struct epoll_event *out, int capacity, int timeout_ms) {
    if (timeout_ms != 0 && timeout_ms != -1) return -EINVAL;
    return result(epoll_wait(ep, out, capacity, timeout_ms));
}

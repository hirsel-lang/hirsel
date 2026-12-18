#define _GNU_SOURCE
#include "net_linux.h"
#include <endian.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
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

#if defined(__aarch64__)
_Static_assert(sizeof(struct epoll_event) == 16 && offsetof(struct epoll_event, data) == 8,
               "unexpected epoll event layout");
#else
_Static_assert(sizeof(struct epoll_event) == 12 && offsetof(struct epoll_event, data) == 4,
               "unexpected epoll event layout");
#endif

// The LP64 cross sysroot predates openat2. Both supported Linux ABIs
// use the same fixed-size open_how and operation number.
struct net_open_how { uint64_t flags, mode, resolve; };
enum { NET_OPENAT2 = 437, NET_BENEATH = 0x08, NET_NO_SYMLINKS = 0x04 };

static int confined(int dir, const char *path, int directory) {
    const struct net_open_how how = {
        .flags = O_PATH | O_CLOEXEC | (directory ? O_DIRECTORY : 0),
        .resolve = NET_BENEATH | NET_NO_SYMLINKS,
    };
    int pin = syscall(NET_OPENAT2, dir, path, &how, sizeof how);
    if (pin >= 0) return pin;
    return errno == ELOOP || errno == ENOTDIR || errno == EXDEV ? -EACCES : -errno;
}

static int open_parent(int dir, const char *path) {
    return confined(dir, path, 1);
}

static int open_socket(int family, int kind, int protocol) {
    return socket(family, kind | SOCK_NONBLOCK | SOCK_CLOEXEC, protocol);
}

static int accept_child(int fd, struct sockaddr *addr, socklen_t *len) {
    return accept4(fd, addr, len, SOCK_NONBLOCK | SOCK_CLOEXEC);
}

static uint64_t network_word(uint64_t word) {
    return htobe64(word);
}

static void read_stamp(const struct cmsghdr *c, struct hs_net_stamp *event) {
    if (c->cmsg_level == SOL_SOCKET && c->cmsg_type == SCM_TIMESTAMPING &&
        c->cmsg_len >= CMSG_LEN(sizeof(struct scm_timestamping))) {
        struct scm_timestamping times;
        memcpy(&times, CMSG_DATA(c), sizeof times);
        event->sw_sec = times.ts[0].tv_sec;
        event->sw_nsec = times.ts[0].tv_nsec;
        event->hw_sec = times.ts[2].tv_sec;
        event->hw_nsec = times.ts[2].tv_nsec;
    }
}

#include "net_posix.inc"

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
            read_stamp(c, &event);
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

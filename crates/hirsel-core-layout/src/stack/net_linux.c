#define _GNU_SOURCE
#include "net_linux.h"
#include <endian.h>
#include <errno.h>
#include <limits.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <stddef.h>
#include <string.h>
#include <sys/socket.h>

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

int64_t hs_net_connect4(int fd, uint32_t ip, uint16_t port) {
    struct sockaddr_in addr = {
        .sin_family = AF_INET, .sin_port = htons(port), .sin_addr.s_addr = htonl(ip),
    };
    return result(connect(fd, (const struct sockaddr *)&addr, sizeof addr));
}

int64_t hs_net_connect6(int fd, uint64_t hi, uint64_t lo, uint16_t port) {
    struct sockaddr_in6 addr = {.sin6_family = AF_INET6, .sin6_port = htons(port)};
    uint64_t words[] = {htobe64(hi), htobe64(lo)};
    memcpy(&addr.sin6_addr, words, sizeof words);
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
